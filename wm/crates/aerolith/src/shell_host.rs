//! Connects the shell crate and the services to the compositor: asks the
//! painter thread for pictures, keeps them as textures, and turns service
//! events into model changes. The main thread never draws and never waits.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use aerolith_config::{Config, Problem};
use aerolith_shell::{
    Hit, Job, LocalTime, Model, Osd, Outcome, Painted, Painter, Surface, Tile, Ui,
};
use aerolith_types::{
    Action, Notification, OutputInfo, Panel, Rect, ServiceCommand, ServiceEvent, Urgency, Watch,
    WindowInfo, WorkspaceInfo,
};
use smithay::backend::renderer::element::texture::TextureRenderBuffer;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::reexports::calloop::channel::{self, Channel};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use smithay::utils::Transform;
use tracing::{error, warn};

use crate::state::Aerolith;
use crate::texture;

/// Which surfaces no longer match the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dirty(u8);
impl Dirty {
    pub const GROUND: Dirty = Dirty(1);
    pub const BAR: Dirty = Dirty(2);
    pub const PANEL: Dirty = Dirty(4);
    pub const NOTICES: Dirty = Dirty(8);
    pub const OSD: Dirty = Dirty(16);
    pub const LOCK: Dirty = Dirty(32);
    pub const ALL: Dirty = Dirty(63);
    fn of(surface: Surface) -> Dirty {
        match surface {
            Surface::Ground => Dirty::GROUND,
            Surface::Bar => Dirty::BAR,
            Surface::Panel => Dirty::PANEL,
            Surface::Notices => Dirty::NOTICES,
            Surface::Osd => Dirty::OSD,
            Surface::Lock => Dirty::LOCK,
        }
    }
    fn has(self, other: Dirty) -> bool {
        self.0 & other.0 != 0
    }
    fn when(self, yes: bool) -> Dirty {
        if yes { self } else { Dirty(0) }
    }
}
impl std::ops::BitOr for Dirty {
    type Output = Dirty;
    fn bitor(self, o: Dirty) -> Dirty {
        Dirty(self.0 | o.0)
    }
}

const SURFACES: [Surface; 6] = [
    Surface::Lock,
    Surface::Bar,
    Surface::Panel,
    Surface::Notices,
    Surface::Osd,
    Surface::Ground,
];
const MAX_NOTICES: usize = 5;
const MAX_HISTORY: usize = 100;
const OSD_TIME: Duration = Duration::from_millis(1400);
/// Bytes copied to the GPU between two frames, about: that takes well under a
/// millisecond. The desktop of a 4K display goes over in a few parts.
const UPLOAD: usize = 3 << 20;
/// Titles can change many times per second (progress, players).
const TITLE_DELAY: Duration = Duration::from_millis(100);

type Key = (String, Surface);

/// A picture of one shell surface on one output.
#[derive(Default)]
pub struct Slot {
    pub picture: Option<Picture>,
    /// Where the next picture goes; the current one keeps its own place.
    rect: Rect,
    scale: f64,
    dirty: bool,
    /// Until its picture is on the GPU.
    in_flight: bool,
}

pub struct Picture {
    /// The only copy of the pixels.
    pub buffer: TextureRenderBuffer<GlesTexture>,
    /// Logical, relative to the output.
    pub rect: Rect,
    pub hits: Vec<Hit>,
    size: (u32, u32),
    opaque: bool,
}

impl Picture {
    pub fn pixel_size(&self) -> (u32, u32) {
        self.size
    }
}

enum ToPainter {
    Paint(Box<Job>, Rect),
    Forget(Surface, String),
}

struct Done {
    key: Key,
    rect: Rect,
    /// `None` if drawing failed.
    painted: Option<Painted>,
}

/// A new picture on its way to the GPU, in parts. The old one stays in view.
struct Upload {
    key: Key,
    rect: Rect,
    size: (u32, u32),
    opaque: bool,
    hits: Vec<Hit>,
    texture: GlesTexture,
    tiles: std::vec::IntoIter<Tile>,
}

pub struct ShellHost {
    pub ui: Ui,
    /// Output the panel is on.
    pub panel_output: Option<String>,
    slots: HashMap<Key, Slot>,
    painter: mpsc::Sender<ToPainter>,
    uploads: VecDeque<Upload>,
    upload_timer: bool,
    stale: bool,
    osd_timer: Option<RegistrationToken>,
    notice_timers: HashMap<u32, RegistrationToken>,
    clock_timer: Option<RegistrationToken>,
    title_timer: Option<RegistrationToken>,
    error_id: u32,
    /// The next audio or brightness event answers a key press: show it.
    osd_volume: bool,
    osd_mic: bool,
    osd_brightness: bool,
    watch: Watch,
    scanning: bool,
}

pub fn local_time() -> LocalTime {
    // SAFETY: plain libc calls on local values.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        LocalTime {
            year: tm.tm_year + 1900,
            month: tm.tm_mon as u32 + 1,
            day: tm.tm_mday as u32,
            weekday: (tm.tm_wday as u32 + 6) % 7,
            hour: tm.tm_hour as u32,
            minute: tm.tm_min as u32,
            second: tm.tm_sec as u32,
        }
    }
}

pub fn start_services(
    handle: &LoopHandle<'static, Aerolith>,
    config: &Config,
) -> Result<aerolith_services::Services, Box<dyn std::error::Error>> {
    let (tx, rx) = channel::channel();
    handle.insert_source(rx, |event, _, state| {
        if let channel::Event::Msg(event) = event {
            state.on_service(event);
        }
    })?;
    let options = aerolith_services::Options {
        notifications: config.notifications.enabled,
        sysfs: None,
        icon_theme: None,
    };
    Ok(aerolith_services::Services::start(options, move |event| {
        let _ = tx.send(event);
    }))
}

fn painter_thread(jobs: mpsc::Receiver<ToPainter>, done: channel::Sender<Done>) {
    let mut painter: Option<Painter> = None;
    for message in jobs {
        let painter_ref = painter.get_or_insert_with(Painter::new);
        match message {
            ToPainter::Forget(surface, output) => painter_ref.forget(surface, &output),
            ToPainter::Paint(job, rect) => {
                let draw = std::panic::AssertUnwindSafe(|| painter_ref.paint(&job));
                let painted = std::panic::catch_unwind(draw).ok();
                if painted.is_none() {
                    error!(surface = ?job.surface, "drawing panicked");
                    painter = None;
                }
                if done
                    .send(Done {
                        key: (job.output, job.surface),
                        rect,
                        painted,
                    })
                    .is_err()
                {
                    return;
                }
            }
        }
    }
}

impl ShellHost {
    pub fn start(
        handle: &LoopHandle<'static, Aerolith>,
        config: Arc<Config>,
        problems: Vec<Problem>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (painter, jobs) = mpsc::channel();
        let (tx, rx): (_, Channel<Done>) = channel::channel();
        handle.insert_source(rx, |event, _, state| {
            if let channel::Event::Msg(done) = event {
                state.on_painted(done);
            }
        })?;
        std::thread::Builder::new()
            .name("painter".into())
            .spawn(move || painter_thread(jobs, tx))?;
        let state_dir = std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local/state"))
            })
            .map(|d| d.join("aerolith"));
        let model = Model {
            config,
            config_errors: Arc::new(messages(&problems)),
            time: local_time(),
            ..Default::default()
        };
        Ok(ShellHost {
            ui: Ui::new(model, state_dir),
            panel_output: None,
            slots: HashMap::new(),
            painter,
            uploads: VecDeque::new(),
            upload_timer: false,
            stale: true,
            osd_timer: None,
            notice_timers: HashMap::new(),
            clock_timer: None,
            title_timer: None,
            // Far from the ids the notification service hands out.
            error_id: u32::MAX,
            osd_volume: false,
            osd_mic: false,
            osd_brightness: false,
            watch: Watch::Nothing,
            scanning: false,
        })
    }

    pub fn picture(&self, output: &str, surface: Surface) -> Option<&Picture> {
        // A short scan: there are at most six entries per output.
        self.slots
            .iter()
            .find(|((o, s), _)| *s == surface && o == output)
            .and_then(|(_, slot)| slot.picture.as_ref())
    }

    pub fn buffer_bytes(&self) -> u64 {
        self.slots
            .values()
            .filter_map(|s| s.picture.as_ref())
            .map(|p| p.size.0 as u64 * p.size.1 as u64 * 4)
            .sum()
    }

    fn drop_slot(&mut self, key: &Key) -> bool {
        let had = self.slots.remove(key).is_some();
        if had {
            self.uploads.retain(|u| u.key != *key);
            let _ = self.painter.send(ToPainter::Forget(key.1, key.0.clone()));
        }
        had
    }

    pub fn forget_output(&mut self, name: &str) {
        for surface in SURFACES {
            self.drop_slot(&(name.to_string(), surface));
        }
        if self.panel_output.as_deref() == Some(name) {
            self.panel_output = None;
        }
        self.stale = true;
    }

    pub fn outputs_changed(&mut self, outputs: Vec<OutputInfo>) {
        self.ui.model.outputs = Arc::new(outputs);
    }

    pub fn windows_changed(
        &mut self,
        windows: Vec<WindowInfo>,
        workspaces: Vec<WorkspaceInfo>,
        hatch_open: bool,
    ) -> Dirty {
        let m = &mut self.ui.model;
        if *m.windows == windows && *m.workspaces == workspaces && m.hatch_open == hatch_open {
            return Dirty::default();
        }
        // While a window is moved, only the overview has something new to show.
        let only_moved = m.hatch_open == hatch_open
            && *m.workspaces == workspaces
            && m.windows.len() == windows.len()
            && m.windows
                .iter()
                .zip(&windows)
                .all(|(a, b)| same_but_moved(a, b));
        m.windows = Arc::new(windows);
        m.workspaces = Arc::new(workspaces);
        m.hatch_open = hatch_open;
        (Dirty::BAR | Dirty::GROUND).when(!only_moved) | Dirty::PANEL.when(self.ui.model_changed())
    }

    pub fn config_changed(&mut self, config: Arc<Config>, problems: Vec<Problem>) {
        self.ui.model.config = config;
        self.ui.model.config_errors = Arc::new(messages(&problems));
        self.ui.model_changed();
    }

    pub fn set_caps_lock(&mut self, on: bool) {
        self.ui.model.lock.caps_lock = on;
    }
}

fn same_but_moved(a: &WindowInfo, b: &WindowInfo) -> bool {
    // Spelled out, so that a new field is not forgotten here.
    let WindowInfo {
        id,
        title,
        app_id,
        workspace,
        rect: _,
        focused,
        floating,
        fullscreen,
        pid,
    } = a;
    (id, title, app_id) == (&b.id, &b.title, &b.app_id)
        && (workspace, focused, floating) == (&b.workspace, &b.focused, &b.floating)
        && (fullscreen, pid) == (&b.fullscreen, &b.pid)
}

fn messages(problems: &[Problem]) -> Vec<String> {
    problems
        .iter()
        .map(|p| match p.line {
            Some(line) => format!("Line {line}: {}", p.message),
            None => p.message.clone(),
        })
        .collect()
}

impl Aerolith {
    pub fn shell_dirty(&mut self, mask: Dirty) {
        if mask == Dirty::default() {
            return;
        }
        for ((_, surface), slot) in &mut self.shell.slots {
            slot.dirty |= mask.has(Dirty::of(*surface));
        }
        self.shell.stale = true;
    }

    pub fn shell_dirty_all(&mut self) {
        self.shell_dirty(Dirty::ALL);
    }

    /// Where a shell surface belongs now, `None` if it is not shown.
    fn shell_rect(&self, i: usize, surface: Surface) -> Option<Rect> {
        let o = &self.outputs[i];
        let locked = self.lock.is_locked();
        if locked != (surface == Surface::Lock) && !(locked && surface == Surface::Osd) {
            return None;
        }
        let focused = self.focused_output() == Some(i);
        let shown = match surface {
            Surface::Lock => self.lock.is_builtin(),
            Surface::Bar => o.config.bar && o.fullscreen.is_none(),
            Surface::Ground => {
                o.fullscreen.is_none()
                    && (self.config.desktop.enabled || self.config.desktop.wallpaper.is_some())
            }
            Surface::Panel => self.shell.panel_output.as_deref() == Some(o.name.as_str()),
            Surface::Notices | Surface::Osd => focused,
        };
        if !shown {
            return None;
        }
        let size = o.logical_size();
        self.shell
            .ui
            .placement(surface, (size.w, size.h))
            .filter(|r| r.w > 0 && r.h > 0)
    }

    /// Sends drawing jobs for everything that is shown and out of date.
    pub fn submit_shell_jobs(&mut self) {
        if !std::mem::take(&mut self.shell.stale) {
            return;
        }
        self.sync_services();
        for i in 0..self.outputs.len() {
            let name = self.outputs[i].name.clone();
            let scale = self.outputs[i].scale();
            let mut gone = false;
            for surface in SURFACES {
                let key = (name.clone(), surface);
                let Some(rect) = self.shell_rect(i, surface) else {
                    gone |= self.shell.drop_slot(&key);
                    continue;
                };
                let hidden = surface == Surface::Ground
                    && !self.outputs[i].ground_visible
                    && self.config.desktop.wallpaper.is_none();
                let slot = self.shell.slots.entry(key).or_insert_with(|| Slot {
                    dirty: true,
                    ..Default::default()
                });
                if slot.rect != rect || slot.scale != scale {
                    slot.rect = rect;
                    slot.scale = scale;
                    slot.dirty = true;
                }
                if !slot.dirty || slot.in_flight || hidden {
                    continue;
                }
                slot.dirty = false;
                slot.in_flight = true;
                let job = Job {
                    surface,
                    output: name.clone(),
                    size: (rect.w, rect.h),
                    scale,
                    oled: self.outputs[i].config.oled,
                    model: self.shell.ui.model.clone(),
                    panel: (surface == Surface::Panel)
                        .then(|| self.shell.ui.view())
                        .flatten(),
                };
                self.stats.shell_paints += 1;
                let _ = self
                    .shell
                    .painter
                    .send(ToPainter::Paint(Box::new(job), rect));
            }
            if gone {
                self.pointer_stale = true;
                self.queue_redraw(i);
            }
        }
        self.arm_clock();
    }

    fn on_painted(&mut self, done: Done) {
        let Some(slot) = self.shell.slots.get_mut(&done.key) else {
            return;
        };
        let Some(painted) = done.painted else {
            slot.in_flight = false;
            self.shell.stale |= slot.dirty;
            return;
        };
        let size = (painted.width, painted.height);
        let bytes: usize = painted.tiles.iter().map(|t| t.pixels.len()).sum();
        let fits = slot
            .picture
            .as_ref()
            .is_some_and(|p| p.size == size && p.opaque == painted.opaque);
        if !fits && !painted.whole {
            // The painter thought we still had the last picture: start over.
            slot.in_flight = false;
            slot.dirty = true;
            self.shell.stale = true;
            let forget = ToPainter::Forget(done.key.1, done.key.0);
            let _ = self.shell.painter.send(forget);
            return;
        }
        let Some(renderer) = self.backend.renderer() else {
            slot.in_flight = false;
            return;
        };
        if fits && (!painted.whole || bytes <= UPLOAD) {
            let Some(p) = &mut slot.picture else { return };
            slot.in_flight = false;
            self.shell.stale |= slot.dirty;
            let moved = p.hits != painted.hits || p.rect != done.rect;
            if !moved && painted.tiles.is_empty() {
                return; // It looks the same: no frame.
            }
            (p.hits, p.rect) = (painted.hits, done.rect);
            let drawn = p.buffer.render().draw(|t| {
                texture::upload(renderer, t, &painted.tiles)?;
                Ok::<_, texture::Error>(painted.tiles.iter().map(texture::area).collect())
            });
            if let Err(err) = drawn {
                warn!("shell picture: {err}");
            }
            self.picture_changed(&done.key.0, moved);
            return;
        }
        match texture::create(renderer, size) {
            Ok(texture) => self.shell.uploads.push_back(Upload {
                key: done.key,
                rect: done.rect,
                size,
                opaque: painted.opaque,
                hits: painted.hits,
                texture,
                tiles: painted.tiles.into_iter(),
            }),
            Err(err) => {
                slot.in_flight = false;
                warn!("shell picture: {err}");
            }
        }
        self.upload_some();
    }

    /// Puts the next part of a new picture on the GPU, and shows it when it is
    /// complete. Frames and input get their turn between the parts.
    fn upload_some(&mut self) {
        let Some(renderer) = self.backend.renderer() else {
            return;
        };
        let Some(mut upload) = self.shell.uploads.pop_front() else {
            return;
        };
        let mut bytes = 0;
        let mut part = Vec::new();
        while bytes < UPLOAD
            && let Some(tile) = upload.tiles.next()
        {
            bytes += tile.pixels.len();
            part.push(tile);
        }
        if let Err(err) = texture::upload(renderer, &upload.texture, &part) {
            warn!("shell picture: {err}");
        }
        if upload.tiles.len() > 0 {
            self.shell.uploads.push_front(upload);
        } else if let Some(slot) = self.shell.slots.get_mut(&upload.key) {
            slot.in_flight = false;
            self.shell.stale |= slot.dirty;
            slot.picture = Some(Picture {
                buffer: TextureRenderBuffer::from_texture(
                    renderer,
                    upload.texture,
                    1,
                    Transform::Normal,
                    upload.opaque.then(|| vec![texture::whole(upload.size)]),
                ),
                rect: upload.rect,
                hits: upload.hits,
                size: upload.size,
                opaque: upload.opaque,
            });
            self.picture_changed(&upload.key.0, true);
        }
        if !self.shell.uploads.is_empty() && !self.shell.upload_timer {
            let next = self
                .handle
                .insert_source(Timer::immediate(), |_, _, state| {
                    state.shell.upload_timer = false;
                    state.upload_some();
                    TimeoutAction::Drop
                });
            self.shell.upload_timer = next.is_ok();
        }
    }

    fn picture_changed(&mut self, output: &str, moved: bool) {
        self.pointer_stale |= moved;
        if let Some(i) = self.output_index(output) {
            self.queue_redraw(i);
        }
    }

    /// Draws everything again: some drivers lose textures while suspended.
    pub fn repaint_shell(&mut self) {
        let keys: Vec<Key> = self.shell.slots.keys().cloned().collect();
        for key in keys {
            self.shell.drop_slot(&key);
        }
        self.shell.stale = true;
    }

    // ---- time ----------------------------------------------------------------

    /// One timer to the next minute (or second), only while a clock is in view.
    fn arm_clock(&mut self) {
        let visible = !self.idle.displays_off
            && self
                .shell
                .slots
                .keys()
                .any(|(_, s)| matches!(s, Surface::Bar | Surface::Ground | Surface::Lock));
        if !visible {
            if let Some(token) = self.shell.clock_timer.take() {
                self.handle.remove(token);
            }
            return;
        }
        if self.shell.clock_timer.is_some() {
            return;
        }
        let token = self.handle.insert_source(
            Timer::from_duration(self.until_next_tick()),
            |_, _, state| {
                state.shell.clock_timer = None;
                state.clock_tick();
                TimeoutAction::Drop
            },
        );
        self.shell.clock_timer = token.ok();
    }

    fn until_next_tick(&self) -> Duration {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let step = if self.config.bar.seconds {
            1_000
        } else {
            60_000
        };
        let into = now.as_millis() as u64 % step;
        // Slightly late rather than early, or the old time is drawn again.
        Duration::from_millis(step - into + 5)
    }

    /// Also called after resume and when the displays come back.
    pub fn clock_tick(&mut self) {
        let old = self.shell.ui.model.time;
        self.shell.ui.model.time = local_time();
        let minute = |t: LocalTime| (t.day, t.hour, t.minute);
        let new_minute = minute(old) != minute(self.shell.ui.model.time);
        let rest = Dirty::GROUND | Dirty::LOCK;
        self.shell_dirty(Dirty::BAR | rest.when(new_minute));
    }

    /// Titles are only passed on ten times per second at most.
    pub fn titles_changed(&mut self) {
        if self.shell.title_timer.is_none() {
            let timer = Timer::from_duration(TITLE_DELAY);
            let token = self.handle.insert_source(timer, |_, _, state| {
                state.shell.title_timer = None;
                state.windows_changed();
                TimeoutAction::Drop
            });
            self.shell.title_timer = token.ok();
        }
    }

    // ---- panels ----------------------------------------------------------------

    pub fn toggle_panel(&mut self, panel: Panel) {
        if self.shell.ui.panel() == Some(panel) {
            self.close_panel();
        } else {
            self.open_panel(panel);
        }
    }

    pub fn open_panel(&mut self, panel: Panel) {
        if self.lock.is_locked() {
            return;
        }
        let Some(i) = self.focused_output() else {
            return;
        };
        self.shell.ui.model.time = local_time();
        self.shell.ui.open(panel);
        self.shell.panel_output = Some(self.outputs[i].name.clone());
        self.panel_changed();
    }

    pub fn close_panel(&mut self) {
        if self.shell.ui.panel().is_some() {
            self.shell.ui.close();
            self.shell.panel_output = None;
            self.panel_changed();
        }
    }

    fn panel_changed(&mut self) {
        self.shell_dirty(Dirty::PANEL | Dirty::BAR);
        self.update_focus();
        self.pointer_stale = true;
        self.queue_redraw_all();
    }

    /// Runs what a key or click in the shell asked for.
    pub fn ui_outcome(&mut self, outcome: Outcome) {
        if outcome.repaint {
            self.shell_dirty(Dirty::PANEL);
        }
        if self.shell.ui.panel().is_none() && self.shell.panel_output.take().is_some() {
            self.panel_changed(); // It closed itself.
        }
        for action in outcome.actions {
            self.run_action(action);
        }
    }

    /// Sampling and scanning run only while someone looks at the result.
    fn sync_services(&mut self) {
        let panel = self.shell.ui.panel();
        let wanted = self.config.bar.telemetry;
        let watch = if self.idle.displays_off {
            Watch::Nothing
        } else if panel == Some(Panel::System) {
            Watch::Panel
        } else if !wanted {
            Watch::Nothing
        } else {
            let shown = |i: usize| {
                let desktop = self.outputs[i].ground_visible && self.config.desktop.enabled;
                if desktop && self.shell_rect(i, Surface::Ground).is_some() {
                    Watch::Desktop
                } else if self.shell_rect(i, Surface::Bar).is_some() {
                    Watch::Bar
                } else {
                    Watch::Nothing
                }
            };
            (0..self.outputs.len()).map(shown).max().unwrap_or_default()
        };
        if self.shell.watch != watch {
            self.shell.watch = watch;
            self.services.send(ServiceCommand::Telemetry(watch));
        }
        if !wanted && watch == Watch::Nothing {
            self.shell.ui.model.telemetry = None;
        }
        let scanning = panel == Some(Panel::Controls);
        if self.shell.scanning != scanning {
            self.shell.scanning = scanning;
            self.services.send(ServiceCommand::ScanWifi(scanning));
        }
    }

    // ---- feedback ----------------------------------------------------------------

    pub fn show_osd(&mut self, osd: Osd) {
        self.shell.ui.model.osd = Some(osd);
        self.shell_dirty(Dirty::OSD);
        if let Some(token) = self.shell.osd_timer.take() {
            self.handle.remove(token);
        }
        let token = self
            .handle
            .insert_source(Timer::from_duration(OSD_TIME), |_, _, state| {
                state.shell.osd_timer = None;
                state.shell.ui.model.osd = None;
                state.shell_dirty(Dirty::OSD);
                TimeoutAction::Drop
            });
        self.shell.osd_timer = token.ok();
    }

    /// Volume and brightness keys show the value once the change is real.
    pub fn expect_osd(&mut self, action: &Action) {
        match action {
            Action::Volume(_) | Action::ToggleMute => self.shell.osd_volume = true,
            Action::ToggleMicMute => self.shell.osd_mic = true,
            Action::Brightness(_) => self.shell.osd_brightness = true,
            _ => {}
        }
    }

    /// Something went wrong that the user should know about.
    pub fn tell_user(&mut self, summary: &str, body: &str) {
        warn!("{summary}: {body}");
        self.shell.error_id -= 1;
        if self.shell.error_id < u32::MAX - 1000 {
            self.shell.error_id = u32::MAX - 1;
        }
        self.notify(Notification {
            id: self.shell.error_id,
            app: "AEROLITH".into(),
            summary: summary.into(),
            body: body.into(),
            urgency: Urgency::Normal,
            timeout_ms: Some(self.config.notifications.timeout_ms.max(8000)),
            ..Default::default()
        });
    }

    fn notify(&mut self, n: Notification) {
        let quiet_game = self.config.gaming.quiet_fullscreen
            && self.outputs.iter().any(|o| o.fullscreen.is_some());
        let urgent = n.urgency == Urgency::Critical;
        let show = urgent || !(self.shell.ui.model.do_not_disturb || quiet_game);
        let m = &mut self.shell.ui.model;
        if !n.transient {
            let history = Arc::make_mut(&mut m.history);
            history.retain(|h| h.id != n.id);
            history.insert(0, n.clone());
            history.truncate(MAX_HISTORY);
        }
        m.notices.retain(|o| o.id != n.id);
        if let Some(token) = self.shell.notice_timers.remove(&n.id) {
            self.handle.remove(token);
        }
        if show {
            let id = n.id;
            let timeout = n.timeout_ms;
            self.shell.ui.model.notices.insert(0, n);
            while self.shell.ui.model.notices.len() > MAX_NOTICES {
                let old = self
                    .shell
                    .ui
                    .model
                    .notices
                    .last()
                    .map(|n| n.id)
                    .unwrap_or_default();
                self.close_notice(old, true);
            }
            if let Some(ms) = timeout {
                let timer =
                    Timer::from_duration(Duration::from_millis(ms.clamp(1000, 600_000) as u64));
                let token = self.handle.insert_source(timer, move |_, _, state| {
                    state.shell.notice_timers.remove(&id);
                    state.close_notice(id, true);
                    TimeoutAction::Drop
                });
                if let Ok(token) = token {
                    self.shell.notice_timers.insert(id, token);
                }
            }
        }
        self.notices_changed();
    }

    fn notices_changed(&mut self) {
        let panel = self.shell.ui.model_changed();
        self.shell_dirty(Dirty::NOTICES | Dirty::BAR | Dirty::PANEL.when(panel));
    }

    pub fn close_notice(&mut self, id: u32, expired: bool) {
        if let Some(token) = self.shell.notice_timers.remove(&id) {
            self.handle.remove(token);
        }
        let m = &mut self.shell.ui.model;
        let before = m.notices.len();
        m.notices.retain(|n| n.id != id);
        if m.notices.len() != before {
            self.services
                .send(ServiceCommand::NotificationClosed { id, expired });
        }
        if !expired {
            Arc::make_mut(&mut self.shell.ui.model.history).retain(|n| n.id != id);
        }
        self.notices_changed();
    }

    pub fn invoke_notice(&mut self, id: u32, key: String) {
        self.services
            .send(ServiceCommand::NotificationAction { id, key });
        self.close_notice(id, false);
    }

    pub fn dismiss_all_notices(&mut self) {
        let ids: Vec<u32> = self.shell.ui.model.notices.iter().map(|n| n.id).collect();
        for id in ids {
            self.close_notice(id, false);
        }
        self.shell.ui.model.history = Arc::default();
        self.notices_changed();
    }

    // ---- services ----------------------------------------------------------------

    fn on_service(&mut self, event: ServiceEvent) {
        let mut dirty = Dirty::BAR;
        let m = &mut self.shell.ui.model;
        match event {
            ServiceEvent::Audio(audio) => {
                m.audio = audio;
                let now = m.audio.as_ref().map(|a| (a.volume, a.muted, a.mic_muted));
                if let Some((percent, muted, mic)) = now {
                    if std::mem::take(&mut self.shell.osd_volume) {
                        self.show_osd(Osd::Volume { percent, muted });
                    }
                    if std::mem::take(&mut self.shell.osd_mic)
                        && let Some(muted) = mic
                    {
                        self.show_osd(Osd::Microphone { muted });
                    }
                }
            }
            ServiceEvent::Battery(battery) => {
                m.battery = battery;
                dirty = dirty | Dirty::GROUND | Dirty::LOCK;
            }
            ServiceEvent::Network(network) => m.network = network,
            ServiceEvent::Bluetooth(bluetooth) => m.bluetooth = bluetooth,
            ServiceEvent::Media(media) => {
                m.media = media;
                dirty = dirty | Dirty::GROUND;
            }
            ServiceEvent::Brightness(percent) => {
                m.brightness = percent;
                if std::mem::take(&mut self.shell.osd_brightness)
                    && let Some(percent) = percent
                {
                    self.show_osd(Osd::Brightness(percent));
                }
            }
            ServiceEvent::Telemetry(t) => {
                m.telemetry = Some(Arc::new(t));
                dirty = dirty.when(self.config.bar.telemetry);
            }
            ServiceEvent::Apps(apps) => {
                m.apps = apps;
                dirty = Dirty::GROUND | Dirty::BAR;
            }
            ServiceEvent::Notify(n) => return self.notify(n),
            ServiceEvent::NotificationClosed(id) => {
                if let Some(token) = self.shell.notice_timers.remove(&id) {
                    self.handle.remove(token);
                }
                self.shell.ui.model.notices.retain(|n| n.id != id);
                return self.notices_changed();
            }
            ServiceEvent::Sleep(true) => return self.before_sleep(),
            ServiceEvent::Sleep(false) => return self.after_sleep(),
            ServiceEvent::LockSession => return self.lock_session(),
            ServiceEvent::Failed(text) => return self.tell_user("That did not work", &text),
        }
        let panel = self.shell.ui.model_changed();
        self.shell_dirty(dirty | Dirty::PANEL.when(panel));
    }
}
