//! Pictures of the screen: screenshots for the user, and
//! ext-image-copy-capture for screen sharing.
//!
//! A shared screen that does not change costs nothing: a frame request waits
//! until there is damage.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use aerolith_shell::Osd;
use aerolith_types::{Rect, WindowId};
use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElement;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::sync::SyncPoint;
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::output::WeakOutput;
use smithay::reexports::calloop::channel;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, Mode, PostAction};
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Size, Transform};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::image_capture_source::{
    ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler,
    OutputCaptureSourceState,
};
use smithay::wayland::image_copy_capture::{
    BufferConstraints, CaptureFailureReason, DmabufConstraints, Frame, FrameRef,
    ImageCopyCaptureHandler, ImageCopyCaptureState, Session, SessionRef,
};
use smithay::wayland::selection::data_device::set_data_device_selection;
use smithay::wayland::shm::with_buffer_contents_mut;
use tracing::{info, warn};

use crate::backend::Backend;
use crate::render::{Element, View};
use crate::shell_host::Dirty;
use crate::state::Aerolith;

pub struct CaptureSession {
    pub output: String,
    session: Session,
    /// Waits for the next change of the output.
    frame: Option<Frame>,
    damage: Option<(Size<i32, Physical>, OutputDamageTracker)>,
    /// Kept between frames for clients that take shared memory.
    texture: Option<(Size<i32, Buffer>, GlesTexture)>,
    sent: bool,
}

/// Dragging out the part of the screen to photograph.
#[derive(Debug, Clone, Default)]
pub struct Region {
    pub start: Option<(f64, f64)>,
    pub now: (f64, f64),
}
impl Region {
    /// Global logical.
    pub fn rect(&self) -> Rect {
        let Some(start) = self.start else {
            return Rect::default();
        };
        let (x0, x1) = (start.0.min(self.now.0), start.0.max(self.now.0));
        let (y0, y1) = (start.1.min(self.now.1), start.1.max(self.now.1));
        let (x, y) = (x0.floor() as i32, y0.floor() as i32);
        Rect::new(x, y, x1.ceil() as i32 - x, y1.ceil() as i32 - y)
    }
}

impl ImageCaptureSourceHandler for Aerolith {
    fn source_destroyed(&mut self, _: ImageCaptureSource) {}
}
impl OutputCaptureSourceHandler for Aerolith {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.proto.output_capture_source
    }
    fn output_source_created(
        &mut self,
        source: ImageCaptureSource,
        output: &smithay::output::Output,
    ) {
        source.user_data().insert_if_missing(|| output.downgrade());
    }
}

impl ImageCopyCaptureHandler for Aerolith {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.proto.image_copy
    }
    fn capture_constraints(&mut self, source: &ImageCaptureSource) -> Option<BufferConstraints> {
        let output = source.user_data().get::<WeakOutput>()?.upgrade()?;
        let i = self.output_index(&output.name())?;
        Some(self.constraints(i))
    }
    fn new_session(&mut self, session: Session) {
        let output = session
            .source()
            .user_data()
            .get::<WeakOutput>()
            .and_then(|o| o.upgrade());
        let Some(output) = output else {
            session.stop();
            return;
        };
        self.captures.push(CaptureSession {
            output: output.name(),
            session,
            frame: None,
            damage: None,
            texture: None,
            sent: false,
        });
        self.sharing_changed();
    }
    fn frame(&mut self, session: &SessionRef, frame: Frame) {
        let Some(c) = self.captures.iter_mut().find(|c| c.session == *session) else {
            frame.fail(CaptureFailureReason::Stopped);
            return;
        };
        c.frame = Some(frame);
        let name = c.output.clone();
        if let Some(i) = self.output_index(&name) {
            self.queue_redraw(i);
        }
    }
    fn frame_aborted(&mut self, frame: FrameRef) {
        for c in &mut self.captures {
            if c.frame.as_ref().is_some_and(|f| *f == frame) {
                c.frame = None;
            }
        }
    }
    fn session_destroyed(&mut self, session: SessionRef) {
        self.captures.retain(|c| c.session != session);
        self.sharing_changed();
    }
}

enum Copied {
    /// Nothing changed since the last frame.
    Unchanged(Frame),
    Finished,
    /// The GPU still writes into the client's buffer.
    When(SyncPoint, Frame, Vec<Rectangle<i32, Buffer>>),
}

impl Aerolith {
    fn constraints(&mut self, i: usize) -> BufferConstraints {
        let node = self.backend.render_node();
        let o = &self.outputs[i];
        let size = o.output.current_mode().map(|m| m.size).unwrap_or_default();
        let size = o.output.current_transform().transform_size(size);
        BufferConstraints {
            size: (size.w, size.h).into(),
            shm: vec![wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888],
            dma: node.and_then(|node| {
                let formats = self
                    .backend
                    .renderer()?
                    .egl_context()
                    .dmabuf_render_formats()
                    .clone();
                let mut by_code: Vec<(Fourcc, Vec<_>)> = Vec::new();
                for f in formats
                    .iter()
                    .filter(|f| matches!(f.code, Fourcc::Xrgb8888 | Fourcc::Argb8888))
                {
                    match by_code.iter_mut().find(|(c, _)| *c == f.code) {
                        Some((_, m)) => m.push(f.modifier),
                        None => by_code.push((f.code, vec![f.modifier])),
                    }
                }
                Some(DmabufConstraints {
                    node,
                    formats: by_code,
                })
            }),
        }
    }

    /// Mode or rotation changed: clients need other buffers.
    pub fn update_capture_constraints(&mut self) {
        for at in 0..self.captures.len() {
            let index = self.output_index(&self.captures[at].output);
            if let Some(i) = index {
                let constraints = self.constraints(i);
                let c = &mut self.captures[at];
                if c.session
                    .current_constraints()
                    .is_none_or(|old| old.size != constraints.size)
                {
                    c.session.update_constraints(constraints);
                }
            }
        }
    }

    fn sharing_changed(&mut self) {
        let shared = !self.captures.is_empty();
        if self.shell.ui.model.screen_shared != shared {
            self.shell.ui.model.screen_shared = shared;
            self.shell_dirty(Dirty::BAR);
        }
    }

    /// Fills waiting frames; called when the output is drawn anyway.
    pub fn serve_captures(&mut self, backend: &mut Backend, i: usize, now: Instant) {
        if !self
            .captures
            .iter()
            .any(|c| c.frame.is_some() && c.output == self.outputs[i].name)
        {
            return;
        }
        let Some(renderer) = backend.renderer() else {
            return;
        };
        let mut captures = std::mem::take(&mut self.captures);
        let name = self.outputs[i].name.clone();
        for c in captures.iter_mut().filter(|c| c.output == name) {
            let Some(frame) = c.frame.take() else {
                continue;
            };
            let scene = self.scene(
                i,
                renderer,
                now,
                View::Capture {
                    cursor: c.session.draw_cursor(),
                },
            );
            let presented = std::time::Duration::from(self.clock.now());
            match c.copy(
                renderer,
                &self.outputs[i].output,
                frame,
                &scene.elements,
                scene.clear,
                presented,
            ) {
                Ok(Copied::Unchanged(frame)) => c.frame = Some(frame),
                Ok(Copied::Finished) => c.sent = true,
                Ok(Copied::When(sync, frame, damage)) => {
                    c.sent = true;
                    self.finish_when(sync, frame, damage, presented);
                }
                Err(err) => {
                    warn!("screen capture: {err}");
                    c.damage = None;
                }
            }
        }
        self.captures = captures;
    }

    /// Reports the frame when the GPU is done, without waiting for it here.
    fn finish_when(
        &mut self,
        sync: SyncPoint,
        frame: Frame,
        damage: Vec<Rectangle<i32, Buffer>>,
        presented: std::time::Duration,
    ) {
        let Some(fd) = sync.export() else {
            let _ = sync.wait();
            frame.success(Transform::Normal, damage, presented);
            return;
        };
        let mut waiting = Some((frame, damage));
        let source = Generic::new(fd, Interest::READ, Mode::OneShot);
        let inserted = self.handle.insert_source(source, move |_, _, _| {
            if let Some((frame, damage)) = waiting.take() {
                frame.success(Transform::Normal, damage, presented);
            }
            Ok(PostAction::Remove)
        });
        if inserted.is_err() {
            let _ = sync.wait();
        }
    }

    // ---- screenshots ----------------------------------------------------------------

    /// Pixels of a part of an output (logical, global), as RGBA.
    fn picture_of(
        &mut self,
        i: usize,
        part: Option<Rect>,
    ) -> Result<Pixels, Box<dyn std::error::Error>> {
        let mut backend = std::mem::replace(&mut self.backend, Backend::Busy);
        let result = (|| {
            let renderer = backend.renderer().ok_or("no renderer")?;
            let scene = self.scene(i, renderer, Instant::now(), View::Capture { cursor: false });
            let o = &self.outputs[i];
            let (area, scale) = (o.rect(), o.scale());
            let size = o.output.current_mode().map(|m| m.size).unwrap_or_default();
            let size = o.output.current_transform().transform_size(size);
            let whole = Rectangle::<i32, Physical>::from_size(size);
            let crop = part.map_or(whole, |r| {
                let at = |v: i32, zero: i32| ((v - zero) as f64 * scale).round() as i32;
                let start = (at(r.x, area.x), at(r.y, area.y));
                let end = (at(r.right(), area.x), at(r.bottom(), area.y));
                Rectangle::new(start.into(), (end.0 - start.0, end.1 - start.1).into())
            });
            let crop = crop
                .intersection(whole)
                .filter(|c| c.size.w > 0 && c.size.h > 0)
                .ok_or("nothing selected")?;
            draw_pixels(renderer, &scene.elements, scene.clear, size, scale, crop)
        })();
        self.backend = backend;
        result
    }

    pub fn screenshot_output(&mut self) {
        if let Some(i) = self.focused_output() {
            self.take_screenshot(i, None);
        }
    }

    pub fn screenshot_window(&mut self, id: Option<WindowId>) {
        let Some(w) = id.and_then(|id| self.windows.get(&id)) else {
            return;
        };
        let rect = w.rect;
        if let Some(i) = w.output.as_deref().and_then(|n| self.output_index(n)) {
            self.take_screenshot(i, Some(rect));
        }
    }

    pub fn screenshot_region(&mut self, rect: Rect) {
        if rect.w < 2 || rect.h < 2 {
            return;
        }
        if let Some(i) = self.output_at((rect.x as f64, rect.y as f64).into()) {
            self.take_screenshot(i, Some(rect));
        }
    }

    fn take_screenshot(&mut self, i: usize, part: Option<Rect>) {
        if self.lock.is_locked() {
            return;
        }
        let pixels = match self.picture_of(i, part) {
            Ok(p) => p,
            Err(err) => return self.tell_user("Screenshot failed", &err.to_string()),
        };
        let t = crate::shell_host::local_time();
        let name = format!(
            "Screenshot {:04}-{:02}-{:02} {:02}.{:02}.{:02}",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        );
        let dir = self.config.general.screenshot_dir.clone();
        let (tx, rx) = channel::channel::<(Arc<Vec<u8>>, Result<PathBuf, String>)>();
        let _ = self.handle.insert_source(rx, |event, _, state| {
            let channel::Event::Msg((png, saved)) = event else {
                return;
            };
            if !png.is_empty() {
                set_data_device_selection(&state.dh, &state.seat, vec!["image/png".into()], png);
            }
            match saved {
                Ok(path) => {
                    info!(?path, "screenshot");
                    state.show_osd(Osd::Message("Screenshot saved and copied".into()));
                }
                Err(err) => state.tell_user("Screenshot copied but not saved", &err),
            }
        });
        // Compressing 4K takes longer than many frames.
        let _ = std::thread::Builder::new()
            .name("screenshot".into())
            .spawn(move || {
                let png = pixels.png();
                let saved = save(&dir, &name, &png).map_err(|e| format!("{}: {e}", dir.display()));
                let _ = tx.send((Arc::new(png), saved));
            });
    }

    /// For tests and scripts: writes the output as PNG and returns when done.
    pub fn capture_to(
        &mut self,
        output: Option<&str>,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let i = match output {
            Some(name) => self.output_index(name).ok_or("no such output")?,
            None => self.focused_output().ok_or("no output")?,
        };
        let pixels = self.picture_of(i, None).map_err(|e| e.to_string())?;
        std::fs::write(path, pixels.png()).map_err(|e| e.to_string())
    }
}

/// Never overwrites: a second picture in the same second gets a number.
fn save(dir: &std::path::Path, name: &str, png: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    for n in 1..100 {
        let file = if n == 1 {
            format!("{name}.png")
        } else {
            format!("{name} ({n}).png")
        };
        let path = dir.join(file);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(png)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

struct Pixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}
impl Pixels {
    fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let rgb: Vec<u8> = self
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let written = encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&rgb));
        if let Err(err) = written {
            warn!("PNG: {err}");
            out.clear();
        }
        out
    }
}

/// Draws into a texture of its own and reads part of it back.
fn draw_pixels<E: RenderElement<GlesRenderer>>(
    renderer: &mut GlesRenderer,
    elements: &[E],
    clear: [f32; 4],
    size: Size<i32, Physical>,
    scale: f64,
    crop: Rectangle<i32, Physical>,
) -> Result<Pixels, Box<dyn std::error::Error>> {
    let buffer_size: Size<i32, Buffer> = (size.w, size.h).into();
    let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?;
    let mut target = renderer.bind(&mut texture)?;
    let mut tracker = OutputDamageTracker::new(size, Scale::from(scale), Transform::Normal);
    let _ = tracker
        .render_output(renderer, &mut target, 0, elements, clear)
        .map_err(|e| e.to_string())?;
    let part = Rectangle::<i32, Buffer>::new(
        (crop.loc.x, crop.loc.y).into(),
        (crop.size.w, crop.size.h).into(),
    );
    let mapping = renderer.copy_framebuffer(&target, part, Fourcc::Abgr8888)?;
    let rgba = renderer.map_texture(&mapping)?.to_vec();
    Ok(Pixels {
        width: crop.size.w as u32,
        height: crop.size.h as u32,
        rgba,
    })
}

impl CaptureSession {
    fn copy(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &smithay::output::Output,
        frame: Frame,
        elements: &[Element],
        clear: [f32; 4],
        presented: std::time::Duration,
    ) -> Result<Copied, Box<dyn std::error::Error>> {
        let mode = output.current_mode().ok_or("output has no mode")?.size;
        let size = output.current_transform().transform_size(mode);
        let buffer_size: Size<i32, Buffer> = (size.w, size.h).into();
        let scale = output.current_scale().fractional_scale();
        if self.damage.as_ref().is_none_or(|(s, _)| *s != size) {
            self.damage = Some((
                size,
                OutputDamageTracker::new(size, Scale::from(scale), Transform::Normal),
            ));
            self.sent = false;
        }
        let tracker = &mut self.damage.as_mut().expect("set above").1;
        // The client's buffer may be any of several, so it is always drawn
        // whole; the tracker only tells whether anything changed at all.
        let changed = match tracker.damage_output(1, elements)? {
            (Some(damage), _) => damage
                .iter()
                .map(|d| Rectangle::new((d.loc.x, d.loc.y).into(), (d.size.w, d.size.h).into()))
                .collect(),
            (None, _) if self.sent => return Ok(Copied::Unchanged(frame)),
            (None, _) => vec![Rectangle::from_size(buffer_size)],
        };
        let mut whole = OutputDamageTracker::new(size, Scale::from(scale), Transform::Normal);

        let buffer = frame.buffer();
        if let Ok(dmabuf) = get_dmabuf(&buffer) {
            let mut dmabuf: Dmabuf = dmabuf.clone();
            let mut target = renderer.bind(&mut dmabuf)?;
            let sync = whole
                .render_output(renderer, &mut target, 0, elements, clear)
                .map_err(|e| e.to_string())?
                .sync;
            return Ok(Copied::When(sync, frame, changed));
        }

        if self.texture.as_ref().is_none_or(|(s, _)| *s != buffer_size) {
            self.texture = Some((
                buffer_size,
                renderer.create_buffer(Fourcc::Argb8888, buffer_size)?,
            ));
        }
        let texture = &mut self.texture.as_mut().expect("set above").1;
        let mut target = renderer.bind(texture)?;
        whole
            .render_output(renderer, &mut target, 0, elements, clear)
            .map_err(|e| e.to_string())?;
        let mapping = renderer.copy_framebuffer(
            &target,
            Rectangle::from_size(buffer_size),
            Fourcc::Argb8888,
        )?;
        let pixels = renderer.map_texture(&mapping)?;
        let written = with_buffer_contents_mut(&buffer, |ptr, len, data| {
            let row = size.w as usize * 4;
            let (stride, offset) = (data.stride as usize, data.offset as usize);
            if data.width != size.w || data.height != size.h || stride < row {
                return false;
            }
            for (y, line) in pixels.chunks_exact(row).enumerate() {
                let start = offset + y * stride;
                if start + row > len {
                    return false;
                }
                // SAFETY: bounds checked above; the pool stays mapped during the call.
                unsafe { std::ptr::copy_nonoverlapping(line.as_ptr(), ptr.add(start), row) };
            }
            true
        });
        if !matches!(written, Ok(true)) {
            frame.fail(CaptureFailureReason::BufferConstraints);
            return Ok(Copied::Finished);
        }
        frame.success(Transform::Normal, changed, presented);
        Ok(Copied::Finished)
    }
}
