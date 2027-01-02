//! What is on an output, from top to bottom, and when it is drawn.
//!
//! An output is drawn only after something asked for it (`queue_redraw`), at
//! most once per refresh. Nothing asks: no frame, no timer, no wakeup.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use aerolith_shell::Surface;
use aerolith_types::{Rect, WindowId};
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::utils::CropRenderElement;
use smithay::backend::renderer::element::{Id, Kind, RenderElementStates};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::desktop::utils::{
    OutputPresentationFeedback, send_dmabuf_feedback_surface_tree, send_frames_surface_tree,
    surface_presentation_feedback_flags_from_states, take_presentation_feedback_surface_tree,
    with_surfaces_surface_tree,
};
use smithay::desktop::{PopupManager, layer_map_for_output};
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{IsAlive, Logical, Physical, Point, Rectangle, Scale};
use smithay::wayland::compositor::{CompositorHandler, with_states};
use smithay::wayland::dmabuf::DmabufFeedback;
use smithay::wayland::fifo::FifoBarrierCachedState;
use smithay::wayland::shell::wlr_layer::Layer;

use crate::backend::{Backend, InFlight, Submitted};
use crate::state::{Aerolith, Mapped, OutputState, Redraw};

smithay::backend::renderer::element::render_elements! {
    pub Element<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Cropped=CropRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
    Memory=MemoryRenderBufferRenderElement<GlesRenderer>,
    Shell=TextureRenderElement<GlesTexture>,
    Solid=SolidColorRenderElement,
}

/// A rectangle of one colour that keeps its identity between frames, so an
/// unchanged one causes no damage.
#[derive(Debug, Clone)]
pub struct Block {
    id: Id,
    commit: CommitCounter,
    color: [f32; 4],
}
impl Default for Block {
    fn default() -> Self {
        Block {
            id: Id::new(),
            commit: CommitCounter::default(),
            color: [0.0; 4],
        }
    }
}
impl Block {
    fn element(&mut self, geometry: Rectangle<i32, Physical>, color: [f32; 4]) -> Element {
        if self.color != color {
            self.color = color;
            self.commit.increment();
        }
        // Colours are given straight, the renderer wants them premultiplied.
        let [r, g, b, a] = color;
        SolidColorRenderElement::new(
            self.id.clone(),
            geometry,
            self.commit,
            [r * a, g * a, b * a, a],
            Kind::Unspecified,
        )
        .into()
    }
}

#[derive(Default)]
pub struct Blocks {
    borders: HashMap<WindowId, [Block; 4]>,
    /// Behind the panel, behind the hatch, and the area being selected.
    dims: HashMap<String, (Block, Block)>,
    region: [Block; 8],
}

/// Who looks at the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Screen,
    /// A screenshot or screen share, with or without the pointer.
    Capture {
        cursor: bool,
    },
}

pub struct Scene {
    pub elements: Vec<Element>,
    pub clear: [f32; 4],
    /// Something moves: draw the next frame too.
    pub animating: bool,
}

/// Logical position relative to the output, in whole pixels.
fn px(at: Point<f64, Logical>, scale: f64) -> Point<i32, Physical> {
    at.to_physical(scale).to_i32_round()
}

fn px_rect(at: Point<f64, Logical>, w: i32, h: i32, scale: f64) -> Rectangle<i32, Physical> {
    let start = px(at, scale);
    let end = px(at + Point::from((w as f64, h as f64)), scale);
    Rectangle::new(start, (end.x - start.x, end.y - start.y).into())
}

struct Painter<'a> {
    renderer: &'a mut GlesRenderer,
    scale: f64,
    out: Vec<Element>,
}

impl Painter<'_> {
    fn tree(&mut self, surface: &WlSurface, at: Point<f64, Logical>, alpha: f32, kind: Kind) {
        let loc = px(at, self.scale);
        self.out
            .extend(render_elements_from_surface_tree::<_, Element>(
                self.renderer,
                surface,
                loc,
                Scale::from(self.scale),
                alpha,
                kind,
            ));
    }

    fn cropped(
        &mut self,
        surface: &WlSurface,
        at: Point<f64, Logical>,
        alpha: f32,
        to: Rectangle<i32, Physical>,
    ) {
        let scale = Scale::from(self.scale);
        let whole: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            render_elements_from_surface_tree(
                self.renderer,
                surface,
                px(at, self.scale),
                scale,
                alpha,
                Kind::Unspecified,
            );
        self.out.extend(
            whole
                .into_iter()
                .filter_map(|e| CropRenderElement::from_element(e, scale, to))
                .map(Element::from),
        );
    }

    fn popups(&mut self, root: &WlSurface, at: Point<f64, Logical>) {
        for (popup, offset) in PopupManager::popups_for_surface(root) {
            let loc = at + (offset - popup.geometry().loc).to_f64();
            self.tree(popup.wl_surface(), loc, 1.0, Kind::Unspecified);
        }
    }

    fn shell(&mut self, state: &Aerolith, o: &OutputState, surface: Surface) {
        let Some(p) = state.shell.picture(&o.name, surface) else {
            return;
        };
        let at = px((p.rect.x as f64, p.rect.y as f64).into(), self.scale);
        let (w, h) = p.pixel_size();
        let src = Rectangle::from_size((w as f64, h as f64).into());
        let shown = TextureRenderElement::from_texture_render_buffer(
            at.to_f64(),
            &p.buffer,
            None,
            Some(src),
            Some((p.rect.w, p.rect.h).into()),
            Kind::Unspecified,
        );
        self.out.push(shown.into());
    }

    fn layers(&mut self, o: &OutputState, layers: &[Layer]) {
        let map = layer_map_for_output(&o.output);
        for wanted in layers {
            for layer in map.layers_on(*wanted).rev() {
                let Some(geometry) = map.layer_geometry(layer) else {
                    continue;
                };
                let at = geometry.loc.to_f64();
                self.popups(layer.wl_surface(), at);
                self.tree(layer.wl_surface(), at, 1.0, Kind::Unspecified);
            }
        }
    }

    /// A window with its border. `at`: top left of its geometry on the output.
    fn window(
        &mut self,
        w: &Mapped,
        at: Point<f64, Logical>,
        alpha: f32,
        border: Option<(&mut [Block; 4], i32, [f32; 4])>,
    ) {
        let geometry = w.window.geometry();
        let origin = at - geometry.loc.to_f64();
        let rect = px_rect(at, w.rect.w, w.rect.h, self.scale);
        let floating = w.placed.is_some_and(|p| p.floating);
        let bbox = w.window.bbox();
        // Shadows around floating windows stay; tiled ones keep to their tile.
        let spills = bbox.loc.x < geometry.loc.x
            || bbox.loc.y < geometry.loc.y
            || bbox.size.w > w.rect.w
            || bbox.size.h > w.rect.h;
        if spills && !floating {
            self.cropped(w.surface(), origin, alpha, rect);
        } else {
            self.tree(w.surface(), origin, alpha, Kind::Unspecified);
        }
        if let Some((blocks, width, mut color)) = border
            && width > 0
        {
            color[3] *= alpha;
            let b = ((width as f64 * self.scale).round() as i32).max(1);
            let (x, y, w, h) = (rect.loc.x, rect.loc.y, rect.size.w, rect.size.h);
            let sides = [
                (x - b, y - b, w + 2 * b, b),
                (x - b, y + h, w + 2 * b, b),
                (x - b, y, b, h),
                (x + w, y, b, h),
            ];
            for (block, (x, y, w, h)) in blocks.iter_mut().zip(sides) {
                self.out
                    .push(block.element(Rectangle::new((x, y).into(), (w, h).into()), color));
            }
        }
    }
}

impl Aerolith {
    /// Everything visible on an output, topmost first.
    pub fn scene(
        &mut self,
        i: usize,
        renderer: &mut GlesRenderer,
        now: Instant,
        view: View,
    ) -> Scene {
        let mut blocks = std::mem::take(&mut self.blocks);
        let cursor = (view != View::Capture { cursor: false })
            .then(|| self.cursor_for(i))
            .flatten();
        let scene = self.build_scene(i, renderer, now, &mut blocks, cursor, view);
        self.blocks = blocks;
        scene
    }

    fn cursor_for(&mut self, i: usize) -> Option<(Point<f64, Logical>, CursorShown)> {
        let o = &self.outputs[i];
        let pos = self.pointer_pos;
        let rect = o.rect();
        if !rect.contains(pos.x, pos.y) {
            return None;
        }
        let at = pos - Point::from((rect.x as f64, rect.y as f64));
        let scale = o.scale();
        let shown = match &self.cursor_status {
            CursorImageStatus::Hidden => return None,
            CursorImageStatus::Surface(s) if s.alive() => CursorShown::Client(s.clone()),
            CursorImageStatus::Named(icon) => CursorShown::Theme(self.cursors.get(*icon, scale)),
            _ => CursorShown::Theme(self.cursors.get(Default::default(), scale)),
        };
        Some((at, shown))
    }

    fn build_scene(
        &self,
        i: usize,
        renderer: &mut GlesRenderer,
        now: Instant,
        blocks: &mut Blocks,
        cursor: Option<(Point<f64, Logical>, CursorShown)>,
        view: View,
    ) -> Scene {
        let o = &self.outputs[i];
        let area = o.rect();
        let scale = o.scale();
        let colors = o.colors;
        let whole = px_rect(Point::default(), area.w, area.h, scale);
        let mut p = Painter {
            renderer,
            scale,
            out: Vec::with_capacity(24),
        };
        let mut animating = false;

        // The pointer and what it carries.
        if let Some((at, shown)) = cursor {
            if let Some((icon, offset)) = &self.dnd_icon {
                p.tree(icon, at + offset.to_f64(), 1.0, Kind::Unspecified);
            }
            match shown {
                CursorShown::Client(surface) => {
                    let hotspot = with_states(&surface, |s| {
                        s.data_map
                            .get::<CursorImageSurfaceData>()
                            .map(|d| d.lock().unwrap().hotspot)
                    });
                    p.tree(
                        &surface,
                        at - hotspot.unwrap_or_default().to_f64(),
                        1.0,
                        Kind::Cursor,
                    );
                }
                CursorShown::Theme(image) => {
                    let loc = px(at, scale) - image.hotspot;
                    let logical = (
                        (image.size.0 as f64 / scale).round(),
                        (image.size.1 as f64 / scale).round(),
                    );
                    let made = MemoryRenderBufferRenderElement::from_buffer(
                        p.renderer,
                        loc.to_f64(),
                        &image.buffer,
                        None,
                        Some(Rectangle::from_size(
                            (image.size.0 as f64, image.size.1 as f64).into(),
                        )),
                        Some((logical.0 as i32, logical.1 as i32).into()),
                        Kind::Cursor,
                    );
                    if let Ok(e) = made {
                        p.out.push(e.into());
                    }
                }
            }
        }

        // Locked: the lock and nothing else, whatever happens below.
        if self.lock.is_locked() {
            p.shell(self, o, Surface::Osd);
            if let Some(surface) = &o.lock_surface {
                p.tree(
                    surface.wl_surface(),
                    Point::default(),
                    1.0,
                    Kind::Unspecified,
                );
            } else {
                p.shell(self, o, Surface::Lock);
            }
            return Scene {
                elements: p.out,
                clear: [0.0, 0.0, 0.0, 1.0],
                animating: false,
            };
        }

        if view == View::Screen
            && let Some(region) = &self.region
        {
            region_blocks(
                &mut p,
                &mut blocks.region,
                region.rect(),
                area,
                whole,
                colors.border_focused,
            );
        }

        let (dim_panel, dim_hatch) = blocks.dims.entry(o.name.clone()).or_default();
        p.layers(o, &[Layer::Overlay]);
        p.shell(self, o, Surface::Osd);
        p.shell(self, o, Surface::Notices);
        if self.shell.picture(&o.name, Surface::Panel).is_some() {
            p.shell(self, o, Surface::Panel);
            p.out.push(dim_panel.element(whole, colors.backdrop));
        }

        // Windows, topmost first.
        let origin = Point::<f64, Logical>::from((area.x as f64, area.y as f64));
        let visible: Vec<_> = o
            .windows
            .iter()
            .rev()
            .filter_map(|placed| {
                let w = self.windows.get(&placed.id).filter(|w| w.mapped)?;
                let (offset, moving) = w.offset(now);
                let (alpha, fading) = w.alpha(now);
                animating |= moving || fading;
                let at = Point::from((w.rect.x as f64, w.rect.y as f64)) - origin + offset;
                Some((w, at, alpha, placed.hatch, placed.border))
            })
            .collect();
        let popups = |p: &mut Painter, w: &Mapped, at: Point<f64, Logical>| {
            p.popups(w.surface(), at);
        };
        let border = |w: &Mapped| {
            if w.urgent {
                colors.border_urgent
            } else if self.layout.focused() == Some(w.id) {
                colors.border_focused
            } else {
                colors.border
            }
        };
        let width = self.config.general.border;

        if let Some(full) = o.fullscreen {
            // Nothing below it is visible, so nothing below it is drawn. Alone
            // and opaque, its buffer can go straight to the display.
            for (w, at, ..) in &visible {
                popups(&mut p, w, *at);
            }
            for (w, at, alpha, _, bordered) in &visible {
                if w.id == full {
                    let at = *at - w.window.geometry().loc.to_f64();
                    p.tree(w.surface(), at, *alpha, Kind::ScanoutCandidate);
                    break;
                }
                let sides = blocks.borders.entry(w.id).or_default();
                p.window(
                    w,
                    *at,
                    *alpha,
                    bordered.then_some((sides, width, border(w))),
                );
            }
            return Scene {
                elements: p.out,
                clear: [0.0, 0.0, 0.0, 1.0],
                animating,
            };
        }

        if o.hatch_open {
            for (w, at, ..) in visible.iter().filter(|v| v.3) {
                popups(&mut p, w, *at);
            }
            for (w, at, alpha, _, _) in visible.iter().filter(|v| v.3) {
                let sides = blocks.borders.entry(w.id).or_default();
                p.window(w, *at, *alpha, Some((sides, width, border(w))));
            }
            p.out.push(dim_hatch.element(whole, colors.backdrop));
        }
        p.layers(o, &[Layer::Top]);
        p.shell(self, o, Surface::Bar);
        for (w, at, ..) in visible.iter().filter(|v| !v.3) {
            popups(&mut p, w, *at);
        }
        for (w, at, alpha, _, bordered) in visible.iter().filter(|v| !v.3) {
            let sides = blocks.borders.entry(w.id).or_default();
            p.window(
                w,
                *at,
                *alpha,
                bordered.then_some((sides, width, border(w))),
            );
        }
        p.layers(o, &[Layer::Bottom, Layer::Background]);
        if o.ground_visible || self.config.desktop.wallpaper.is_some() {
            p.shell(self, o, Surface::Ground);
        }
        Scene {
            elements: p.out,
            clear: colors.background,
            animating,
        }
    }

    // ---- scheduling ----------------------------------------------------------------

    pub fn queue_redraw(&mut self, i: usize) {
        match &mut self.outputs[i].redraw {
            r @ Redraw::Idle => *r = Redraw::Queued,
            Redraw::Queued => {}
            Redraw::WaitingForTimer {
                token,
                pointer: true,
                ..
            } => {
                self.handle.remove(*token);
                self.outputs[i].redraw = Redraw::Queued;
            }
            Redraw::WaitingForVblank { again } | Redraw::WaitingForTimer { again, .. } => {
                *again = true
            }
        }
    }

    /// Only the pointer moved. If it waits for a window to draw, that is enough.
    pub fn queue_pointer(&mut self, i: usize) {
        let waits = matches!(
            self.outputs[i].redraw,
            Redraw::WaitingForTimer { pointer: true, .. }
        );
        if !waits {
            self.queue_redraw(i);
        }
    }

    pub fn queue_redraw_all(&mut self) {
        for i in 0..self.outputs.len() {
            self.queue_redraw(i);
        }
    }

    pub fn queue_redraw_at_pointer(&mut self) {
        if let Some(i) = self.output_at(self.pointer_pos) {
            self.queue_redraw(i);
        }
    }

    /// Redraws the output that shows this window or layer surface.
    pub fn queue_redraw_for(&mut self, root: &WlSurface) {
        let on = match self.window_for(root) {
            Some(id) => self.windows[&id]
                .output
                .clone()
                .and_then(|n| self.output_index(&n)),
            None => self.outputs.iter().position(|o| {
                layer_map_for_output(&o.output)
                    .layer_for_surface(root, smithay::desktop::WindowSurfaceType::TOPLEVEL)
                    .is_some()
            }),
        };
        if let Some(i) = on {
            self.queue_redraw(i);
        }
    }

    pub fn render_if_needed(&mut self) {
        if self.idle.displays_off || !self.backend.is_active() {
            return;
        }
        for i in 0..self.outputs.len() {
            if matches!(self.outputs[i].redraw, Redraw::Queued) {
                let now = self.clock.now().into();
                if let Some(wait) = self.outputs[i].pacer.wait(now) {
                    self.wait(i, wait, true, false);
                }
            }
        }
        if self
            .outputs
            .iter()
            .any(|o| matches!(o.redraw, Redraw::Queued))
        {
            // Pointer events come faster than frames: one resize per frame.
            self.apply_drag();
        }
        for i in 0..self.outputs.len() {
            if matches!(self.outputs[i].redraw, Redraw::Queued) {
                self.render_output(i);
            }
        }
    }

    fn render_output(&mut self, i: usize) {
        let now = Instant::now();
        let start = self.clock.now().into();
        let mut backend = std::mem::replace(&mut self.backend, Backend::Busy);
        let result = self.render_with(&mut backend, i, now);
        self.backend = backend;
        let Some((submitted, states, animating)) = result else {
            // Not possible now (paused, no GPU); whoever changes that redraws.
            self.outputs[i].redraw = Redraw::Idle;
            self.outputs[i].pacer.not_shown();
            return;
        };
        let pacer = &mut self.outputs[i].pacer;
        pacer.drawn(start, self.clock.now().into());
        if !matches!(submitted, Submitted::Queued { .. }) {
            pacer.not_shown();
        }

        let on_screen = match submitted {
            Submitted::Shown | Submitted::Unchanged => true,
            // A display tells when. A window has no such moment.
            Submitted::Queued { .. } => !self.backend.has_vblanks(),
            Submitted::PointerWaits | Submitted::Again | Submitted::Failed => false,
        };
        if on_screen && self.lock.is_locked() {
            self.outputs[i].locked_frame = true;
        }
        match submitted {
            Submitted::Queued { scanned_out } => {
                self.stats.frames_rendered += 1;
                self.stats.frames_scanned_out += scanned_out as u64;
                self.outputs[i].redraw = Redraw::WaitingForVblank { again: animating };
            }
            Submitted::Shown => {
                self.stats.frames_rendered += 1;
                self.wait_one_refresh(i, animating);
            }
            Submitted::Unchanged => {
                self.stats.frames_empty += 1;
                self.wait_one_refresh(i, animating);
            }
            // No frame callbacks: nothing was shown, and they would make a
            // window that draws nothing new ask again and again.
            Submitted::PointerWaits => {
                return self.wait(i, self.outputs[i].refresh_interval(), true, true);
            }
            Submitted::Again => self.wait_one_refresh(i, true),
            Submitted::Failed => self.wait_one_refresh(i, animating),
        }
        self.frame_sent(i, &states);
        self.check_locked_frames();
    }

    /// Without a vblank to wait for, this keeps clients at the refresh rate.
    fn wait_one_refresh(&mut self, i: usize, again: bool) {
        self.wait(i, self.outputs[i].refresh_interval(), again, false);
    }

    fn wait(&mut self, i: usize, time: Duration, again: bool, pointer: bool) {
        let name = self.outputs[i].name.clone();
        let timer = Timer::from_duration(time);
        let token = self.handle.insert_source(timer, move |_, _, state| {
            if let Some(i) = state.output_index(&name) {
                state.refresh_passed(i);
            }
            TimeoutAction::Drop
        });
        self.outputs[i].redraw = match token {
            Ok(token) => Redraw::WaitingForTimer {
                token,
                again,
                pointer,
            },
            Err(_) => Redraw::Idle,
        };
    }

    /// The last frame is on the screen, or its time is over.
    pub fn refresh_passed(&mut self, i: usize) {
        let again = match self.outputs[i].redraw {
            Redraw::WaitingForVblank { again } | Redraw::WaitingForTimer { again, .. } => again,
            Redraw::Queued => true,
            Redraw::Idle => false,
        };
        self.outputs[i].redraw = if again { Redraw::Queued } else { Redraw::Idle };
    }

    fn render_with(
        &mut self,
        backend: &mut Backend,
        i: usize,
        now: Instant,
    ) -> Option<(Submitted, RenderElementStates, bool)> {
        self.serve_captures(backend, i, now);
        let scene = self.scene(i, backend.renderer()?, now, View::Screen);
        let direct = self.config.gaming.direct_scanout;
        let o = &self.outputs[i];
        let in_flight = |states: &RenderElementStates| InFlight {
            feedback: self.presentation_feedback(i, states),
            locked: self.lock.is_locked(),
        };
        let time = self.clock.now();
        let (submitted, states) =
            backend.submit(o, &scene.elements, scene.clear, direct, time, in_flight)?;
        Some((submitted, states, scene.animating))
    }

    // ---- telling clients ----------------------------------------------------------------

    /// All surface trees drawn on this output.
    fn for_each_root(&self, i: usize, mut f: impl FnMut(&WlSurface)) {
        let o = &self.outputs[i];
        let mut with_popups = |root: &WlSurface| {
            f(root);
            for (popup, _) in PopupManager::popups_for_surface(root) {
                f(popup.wl_surface());
            }
        };
        if self.lock.is_locked() {
            if let Some(s) = &o.lock_surface {
                with_popups(s.wl_surface());
            }
        } else {
            for placed in &o.windows {
                if let Some(w) = self.windows.get(&placed.id) {
                    with_popups(w.surface());
                }
            }
            for layer in layer_map_for_output(&o.output).layers() {
                if o.shows_layer(layer.layer()) {
                    with_popups(layer.wl_surface());
                }
            }
        }
        let pos = self.pointer_pos;
        if o.rect().contains(pos.x, pos.y) {
            if let CursorImageStatus::Surface(s) = &self.cursor_status {
                with_popups(s);
            }
            if let Some((icon, _)) = &self.dnd_icon {
                with_popups(icon);
            }
        }
    }

    fn presentation_feedback(
        &self,
        i: usize,
        states: &RenderElementStates,
    ) -> OutputPresentationFeedback {
        let output = &self.outputs[i].output;
        let mut feedback = OutputPresentationFeedback::new(output);
        self.for_each_root(i, |root| {
            take_presentation_feedback_surface_tree(
                root,
                &mut feedback,
                |_, _| Some(output.clone()),
                |surface, _| surface_presentation_feedback_flags_from_states(surface, None, states),
            );
        });
        feedback
    }

    /// Frame callbacks go out right after drawing, so clients have a whole
    /// refresh to draw the next frame.
    fn frame_sent(&mut self, i: usize, states: &RenderElementStates) {
        let output = self.outputs[i].output.clone();
        let time: Duration = self.clock.now().into();
        let feedback = self.backend.feedback(&self.outputs[i].name);
        let mut waiting = Vec::new();
        self.for_each_root(i, |root| {
            send_frames_surface_tree(root, &output, time, None, |_, _| Some(output.clone()));
            signal_fifo(root, &mut waiting);
            if let Some(Feedback { render, scanout }) = &feedback {
                send_dmabuf_feedback_surface_tree(
                    root,
                    &output,
                    |_, _| Some(output.clone()),
                    |surface, _| {
                        smithay::backend::renderer::element::utils::select_dmabuf_feedback(
                            surface, states, render, scanout,
                        )
                    },
                );
            }
        });
        self.fifo_cleared(waiting);
    }

    fn fifo_cleared(&mut self, waiting: Vec<Client>) {
        let dh = self.dh.clone();
        for client in waiting {
            self.client_compositor_state(&client)
                .blocker_cleared(self, &dh);
        }
    }

    /// The displays show no windows, wherever those are.
    pub fn windows_covered(&self) -> bool {
        self.lock.is_locked() || self.idle.displays_off
    }

    /// Windows out of view get one frame per second, and only if they ask:
    /// enough for a browser or a call not to hang. To call when windows go out
    /// of view, because they may have asked already.
    pub fn arm_hidden_frames(&mut self) {
        if self.hidden_timer {
            return;
        }
        let timer = Timer::from_duration(Duration::from_secs(1));
        let armed = self.handle.insert_source(timer, |_, _, state| {
            state.hidden_timer = false;
            let time: Duration = state.clock.now().into();
            let mut waiting = Vec::new();
            let covered = state.windows_covered();
            let hidden = |w: &&Mapped| covered || w.output.is_none();
            if let Some(output) = state.outputs.first().map(|o| o.output.clone()) {
                for w in state.windows.values().filter(hidden) {
                    send_frames_surface_tree(w.surface(), &output, time, None, |_, _| {
                        Some(output.clone())
                    });
                    signal_fifo(w.surface(), &mut waiting);
                }
            }
            state.fifo_cleared(waiting);
            TimeoutAction::Drop
        });
        self.hidden_timer = armed.is_ok();
    }
}

/// Formats a client should use, depending on how its last buffer was shown.
#[derive(Debug, Clone)]
pub struct Feedback {
    pub render: DmabufFeedback,
    pub scanout: DmabufFeedback,
}

enum CursorShown {
    Client(WlSurface),
    Theme(crate::cursor::CursorImage),
}

fn signal_fifo(root: &WlSurface, waiting: &mut Vec<Client>) {
    with_surfaces_surface_tree(root, |surface, states| {
        let barrier = states
            .cached_state
            .get::<FifoBarrierCachedState>()
            .current()
            .barrier
            .take();
        if let Some(barrier) = barrier {
            barrier.signal();
            if let Some(client) = surface.client()
                && !waiting.contains(&client)
            {
                waiting.push(client);
            }
        }
    });
}

/// Dims everything but the selected area and draws a line around it.
fn region_blocks(
    p: &mut Painter,
    blocks: &mut [Block; 8],
    region: Rect,
    area: Rect,
    whole: Rectangle<i32, Physical>,
    line: [f32; 4],
) {
    let at = Point::from(((region.x - area.x) as f64, (region.y - area.y) as f64));
    let inner = px_rect(at, region.w, region.h, p.scale).intersection(whole);
    let dim = [0.0, 0.0, 0.0, 0.45];
    let Some(r) = inner.filter(|r| r.size.w > 0 && r.size.h > 0) else {
        p.out.push(blocks[0].element(whole, dim));
        return;
    };
    let (x, y, w, h) = (r.loc.x, r.loc.y, r.size.w, r.size.h);
    let (right, bottom) = (whole.size.w, whole.size.h);
    let sides = [
        (x, y, w, 1, line),
        (x, y + h - 1, w, 1, line),
        (x, y, 1, h, line),
        (x + w - 1, y, 1, h, line),
        (0, 0, right, y, dim),
        (0, y + h, right, bottom - y - h, dim),
        (0, y, x, h, dim),
        (x + w, y, right - x - w, h, dim),
    ];
    for (block, (x, y, w, h, color)) in blocks.iter_mut().zip(sides) {
        if w > 0 && h > 0 {
            p.out
                .push(block.element(Rectangle::new((x, y).into(), (w, h).into()), color));
        }
    }
}

impl Blocks {
    pub fn forget_window(&mut self, id: WindowId) {
        self.borders.remove(&id);
    }
    pub fn forget_output(&mut self, name: &str) {
        self.dims.remove(name);
    }
}
