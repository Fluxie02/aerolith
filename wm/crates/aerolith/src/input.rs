//! Keyboard and pointer: who gets an event, and what the user meant by it.

use std::time::Instant;

use aerolith_config::{Bind, Mods, Trigger};
use aerolith_shell::{Hit, Key, Surface as ShellSurface, Target};
use aerolith_types::{Action, Rect, WindowId};
use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
    GestureEndEvent, GesturePinchUpdateEvent as _, GestureSwipeUpdateEvent as _, InputBackend,
    InputEvent, InputTime, KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
    PointerMotionEvent,
};
use smithay::desktop::{PopupManager, WindowSurfaceType, layer_map_for_output};
use smithay::input::keyboard::{FilterResult, Keycode, Keysym, ModifiersState, keysyms};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, GestureHoldBeginEvent,
    GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
    GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent, MotionEvent,
    RelativeMotionEvent,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::RegionAttributes;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitorSeat;
use smithay::wayland::pointer_constraints::{PointerConstraint, with_pointer_constraint};
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

use crate::state::{Aerolith, OutputState};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
/// One wheel notch in the high-resolution unit.
const NOTCH: f64 = 120.0;

/// A window that follows the pointer.
#[derive(Debug, Clone)]
pub enum Drag {
    Move {
        id: WindowId,
        start: Point<f64, Logical>,
        rect: Rect,
        floating: bool,
        moved: bool,
    },
    Resize {
        id: WindowId,
        /// Pointer position up to which the size was changed.
        done: Point<f64, Logical>,
        left: bool,
        top: bool,
        horizontal: bool,
        vertical: bool,
    },
}
impl Drag {
    pub fn id(&self) -> WindowId {
        match self {
            Drag::Move { id, .. } | Drag::Resize { id, .. } => *id,
        }
    }
}

#[derive(Default)]
pub struct InputState {
    /// Keys whose press the compositor used; their release is not passed on.
    used: Vec<Keycode>,
    held: Option<(Keycode, Action, bool)>,
    /// Modifiers pressed alone so far, for `"Super" = ...`.
    tap: Option<Mods>,
    wheel: f64,
    pub hide_cursor: bool,
    /// A virtual keyboard replaced the keymap.
    pub virtual_keymap: bool,
    pub position_hint: Option<(WlSurface, Point<f64, Logical>)>,
    hovered: Option<u32>,
    /// Slider or row held down with the mouse.
    pressed: Option<u32>,
    /// Buttons whose press the compositor used.
    used_buttons: Vec<u32>,
}
impl InputState {
    pub fn release_binds(&mut self) {
        self.held = None;
        self.tap = None;
        self.pressed = None;
    }
}

/// What is under the pointer.
#[derive(Default)]
pub struct Under {
    /// Client surface and its global position.
    pub surface: Option<(WlSurface, Point<f64, Logical>)>,
    pub window: Option<WindowId>,
    /// Root of a layer surface.
    pub layer: Option<WlSurface>,
    pub shell: Option<ShellHit>,
}
pub struct ShellHit {
    pub surface: ShellSurface,
    /// For clicks.
    pub hit: Option<Hit>,
    /// For the wheel: up and down.
    pub scroll: Option<(Action, Action)>,
    /// Position inside the hit rectangle, 0.0 to 1.0.
    pub at: (f64, f64),
}

enum Used {
    Nothing,
    Run(Action),
    Panel(Key),
    Lock(Key),
    CancelRegion,
}

fn mods_of(m: &ModifiersState) -> Mods {
    Mods {
        logo: m.logo,
        ctrl: m.ctrl,
        alt: m.alt,
        shift: m.shift,
    }
}

fn modifier_key(sym: Keysym) -> Option<Mods> {
    let none = Mods::default();
    Some(match sym {
        Keysym::Super_L | Keysym::Super_R => Mods { logo: true, ..none },
        Keysym::Control_L | Keysym::Control_R => Mods { ctrl: true, ..none },
        Keysym::Alt_L | Keysym::Alt_R => Mods { alt: true, ..none },
        Keysym::Shift_L | Keysym::Shift_R => Mods {
            shift: true,
            ..none
        },
        _ => return None,
    })
}

fn ui_key(sym: Keysym, mods: Mods) -> Option<Key> {
    if mods.logo {
        return None;
    }
    Some(match sym {
        Keysym::Return | Keysym::KP_Enter => Key::Enter,
        Keysym::Escape => Key::Escape,
        Keysym::BackSpace if mods.ctrl => Key::DeleteWord,
        Keysym::BackSpace => Key::Backspace,
        Keysym::Delete => Key::Delete,
        Keysym::ISO_Left_Tab => Key::BackTab,
        Keysym::Tab if mods.shift => Key::BackTab,
        Keysym::Tab => Key::Tab,
        Keysym::Left => Key::Left,
        Keysym::Right => Key::Right,
        Keysym::Up => Key::Up,
        Keysym::Down => Key::Down,
        Keysym::Page_Up => Key::PageUp,
        Keysym::Page_Down => Key::PageDown,
        Keysym::Home => Key::Home,
        Keysym::End => Key::End,
        sym => {
            let c = sym.key_char().filter(|c| !c.is_control())?;
            if mods.ctrl && !mods.alt {
                match c.to_ascii_lowercase() {
                    'w' => Key::DeleteWord,
                    c => Key::Ctrl(c),
                }
            } else {
                Key::Text(c.to_string())
            }
        }
    })
}

impl Aerolith {
    pub fn process_input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        match event {
            InputEvent::Keyboard { event } => self.on_keyboard::<B>(event, false),
            InputEvent::PointerMotion { event } => {
                self.pointer_moves(event.delta(), event.delta_unaccel(), event.time());
            }
            InputEvent::PointerMotionAbsolute { event } => {
                // Nested and virtual pointers: over the whole desktop.
                let Some(first) = self.outputs.first().map(OutputState::rect) else {
                    return;
                };
                let all = self
                    .outputs
                    .iter()
                    .map(OutputState::rect)
                    .fold(first, |a, b| {
                        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                        Rect::new(
                            x,
                            y,
                            a.right().max(b.right()) - x,
                            a.bottom().max(b.bottom()) - y,
                        )
                    });
                let at = event.position_transformed((all.w, all.h).into());
                self.pointer_to(at + Point::from((all.x as f64, all.y as f64)), event.time());
            }
            InputEvent::PointerButton { event } => {
                self.pointer_button(
                    event.button_code(),
                    event.state() == ButtonState::Pressed,
                    event.time(),
                );
            }
            InputEvent::PointerAxis { event } => self.pointer_axis::<B>(event),
            InputEvent::GestureSwipeBegin { event } => {
                self.activity();
                let e = GestureSwipeBeginEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    fingers: event.fingers(),
                };
                self.pointer.clone().gesture_swipe_begin(self, &e);
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let e = GestureSwipeUpdateEvent {
                    time: event.time(),
                    delta: event.delta(),
                };
                self.pointer.clone().gesture_swipe_update(self, &e);
            }
            InputEvent::GestureSwipeEnd { event } => {
                let e = GestureSwipeEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                self.pointer.clone().gesture_swipe_end(self, &e);
            }
            InputEvent::GesturePinchBegin { event } => {
                self.activity();
                let e = GesturePinchBeginEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    fingers: event.fingers(),
                };
                self.pointer.clone().gesture_pinch_begin(self, &e);
            }
            InputEvent::GesturePinchUpdate { event } => {
                let e = GesturePinchUpdateEvent {
                    time: event.time(),
                    delta: event.delta(),
                    scale: event.scale(),
                    rotation: event.rotation(),
                };
                self.pointer.clone().gesture_pinch_update(self, &e);
            }
            InputEvent::GesturePinchEnd { event } => {
                let e = GesturePinchEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                self.pointer.clone().gesture_pinch_end(self, &e);
            }
            InputEvent::GestureHoldBegin { event } => {
                let e = GestureHoldBeginEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    fingers: event.fingers(),
                };
                self.pointer.clone().gesture_hold_begin(self, &e);
            }
            InputEvent::GestureHoldEnd { event } => {
                let e = GestureHoldEndEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                self.pointer.clone().gesture_hold_end(self, &e);
            }
            _ => {}
        }
    }

    // ---- keyboard ----------------------------------------------------------------

    pub fn on_keyboard<B: InputBackend>(
        &mut self,
        event: B::KeyboardKeyEvent,
        virtual_device: bool,
    ) {
        self.key(
            event.key_code(),
            event.state() == KeyState::Pressed,
            event.time(),
            virtual_device,
        );
    }

    pub fn key(&mut self, code: Keycode, pressed: bool, time: InputTime, virtual_device: bool) {
        self.activity();
        let keyboard = self.keyboard.clone();
        if self.input.virtual_keymap && !virtual_device {
            // A real key: back to the user's own layout.
            self.input.virtual_keymap = false;
            let config = self.config.clone();
            let _ = keyboard.set_xkb_config(self, crate::state::xkb_config(&config.input));
        }
        let key_state = if pressed {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        let mut repeat = std::mem::replace(
            &mut self.key_repeat,
            smithay::input::keyboard::repeat::KeyRepeat::new(self.handle.clone()),
        );
        repeat.key_event(
            &keyboard,
            code,
            key_state,
            time,
            |state: &mut Self, code, time| {
                state.key_repeats(code, time);
            },
        );
        self.key_repeat = repeat;
        if !pressed && self.input.held.as_ref().is_some_and(|(c, ..)| *c == code) {
            self.input.held = None;
        }

        let serial = SERIAL_COUNTER.next_serial();
        let used = keyboard.input(
            self,
            code,
            key_state,
            serial,
            time,
            |state, modifiers, handle| {
                let raw = handle
                    .raw_latin_sym_or_raw_current_sym()
                    .unwrap_or(handle.modified_sym());
                let sym = handle.modified_sym();
                let used =
                    state.key_meaning(code, pressed, raw, sym, mods_of(modifiers), virtual_device);
                match used {
                    Some(used) => FilterResult::Intercept(used),
                    None => FilterResult::Forward,
                }
            },
        );
        if let Some(used) = used {
            self.use_key(used);
        }
    }

    /// `None`: the key belongs to the focused window.
    fn key_meaning(
        &mut self,
        code: Keycode,
        pressed: bool,
        raw: Keysym,
        sym: Keysym,
        mods: Mods,
        virtual_device: bool,
    ) -> Option<Used> {
        let modifier = modifier_key(raw);
        if !pressed {
            let tapped = self.input.tap.take();
            let used = self
                .input
                .used
                .iter()
                .position(|c| *c == code)
                .map(|i| self.input.used.swap_remove(i));
            if let Some(alone) = tapped
                && modifier == Some(alone)
                && let Some(bind) =
                    self.find_bind(|b| b.trigger == Trigger::ModsOnly && b.mods == alone)
            {
                // The window saw the modifier go down, so it must see it come up.
                let action = bind.action.clone();
                self.handle
                    .insert_idle(move |state| state.run_action(action));
            }
            return used.map(|_| Used::Nothing);
        }

        let used = self.key_pressed(code, raw, sym, mods, modifier, virtual_device);
        if used.is_some() {
            self.input.used.push(code);
        }
        used
    }

    fn key_pressed(
        &mut self,
        code: Keycode,
        raw: Keysym,
        sym: Keysym,
        mods: Mods,
        modifier: Option<Mods>,
        virtual_device: bool,
    ) -> Option<Used> {
        // Always possible: it is the way out when something hangs.
        if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12).contains(&sym.raw())
            && !virtual_device
        {
            return Some(Used::Run(Action::SwitchVt(
                (sym.raw() - keysyms::KEY_XF86Switch_VT_1 + 1) as i32,
            )));
        }
        if let Some(own) = modifier {
            // Nothing else is held: this may become a tap.
            let others = Mods {
                logo: mods.logo && !own.logo,
                ctrl: mods.ctrl && !own.ctrl,
                alt: mods.alt && !own.alt,
                shift: mods.shift && !own.shift,
            };
            self.input.tap =
                (others == Mods::default() && !self.shortcuts_inhibited()).then_some(own);
            // Panels and the lock have no use for a modifier by itself.
            return self.takes_keys().then_some(Used::Nothing);
        }
        self.input.tap = None;

        if self.region.is_some() {
            return Some(if raw == Keysym::Escape {
                Used::CancelRegion
            } else {
                Used::Nothing
            });
        }
        if !self.shortcuts_inhibited()
            && let Some(bind) =
                self.find_bind(|b| b.mods == mods && b.trigger == Trigger::Key(raw.raw()))
        {
            let (action, repeat) = (bind.action.clone(), bind.repeat);
            // Without this, typing `Escape` or arrows would never reach a panel.
            if !(self.takes_keys() && mods == Mods::default() && ui_key(sym, mods).is_some()) {
                self.input.held = Some((code, action.clone(), repeat));
                return Some(Used::Run(action));
            }
        }
        if self.lock.is_builtin() {
            return Some(ui_key(sym, mods).map_or(Used::Nothing, Used::Lock));
        }
        if self.shell.ui.panel().is_some() {
            return Some(ui_key(sym, mods).map_or(Used::Nothing, Used::Panel));
        }
        None
    }

    fn takes_keys(&self) -> bool {
        self.lock.is_builtin() || self.shell.ui.panel().is_some() || self.region.is_some()
    }

    fn find_bind(&self, matches: impl Fn(&Bind) -> bool) -> Option<&Bind> {
        let locked = self.lock.is_locked();
        self.config
            .binds
            .iter()
            .find(|b| matches(b) && (!locked || b.locked) && b.action != Action::None)
    }

    /// A virtual machine or remote desktop asked for all keys.
    fn shortcuts_inhibited(&self) -> bool {
        !self.takes_keys()
            && self
                .keyboard
                .current_focus()
                .and_then(|s| self.seat.keyboard_shortcuts_inhibitor_for_surface(&s))
                .is_some_and(|i| i.is_active())
    }

    fn use_key(&mut self, used: Used) {
        match used {
            Used::Nothing => {}
            Used::Run(action) => self.run_bound(action),
            Used::Panel(key) => {
                let outcome = self.shell.ui.key(key);
                self.ui_outcome(outcome);
            }
            Used::Lock(key) => self.lock_key(key),
            Used::CancelRegion => {
                self.region = None;
                self.cursor_status = CursorImageStatus::default_named();
                self.queue_redraw_all();
            }
        }
    }

    fn key_repeats(&mut self, code: Keycode, time: InputTime) {
        if let Some((held, action, repeat)) = self.input.held.clone()
            && held == code
        {
            if repeat {
                self.run_action(action);
            }
            return;
        }
        let keyboard = self.keyboard.clone();
        let serial = SERIAL_COUNTER.next_serial();
        let used = keyboard.input_repeat(self, code, serial, time, |state, modifiers, handle| {
            if !state.input.used.contains(&code) {
                return FilterResult::Forward;
            }
            let key = ui_key(handle.modified_sym(), mods_of(modifiers));
            FilterResult::Intercept(match key {
                // Enter and Escape act once per press.
                Some(Key::Enter | Key::Escape) | None => Used::Nothing,
                Some(key) if state.lock.is_builtin() => Used::Lock(key),
                Some(key) if state.shell.ui.panel().is_some() => Used::Panel(key),
                Some(_) => Used::Nothing,
            })
        });
        if let Some(used) = used {
            self.use_key(used);
        }
    }

    // ---- what is where ----------------------------------------------------------------

    /// Follows the order in `render.rs`.
    pub fn under(&self, pos: Point<f64, Logical>) -> Under {
        let mut under = Under::default();
        let Some(i) = self.output_at(pos) else {
            return under;
        };
        let o = &self.outputs[i];
        let area = o.rect();
        let origin = Point::<f64, Logical>::from((area.x as f64, area.y as f64));
        let local = pos - origin;

        if self.lock.is_locked() {
            under.surface = o
                .lock_surface
                .as_ref()
                .map(|s| (s.wl_surface().clone(), origin));
            return under;
        }
        if self.layer_under(o, &[Layer::Overlay], local, origin, &mut under) {
            return under;
        }
        if self.shell_under(o, ShellSurface::Notices, local, false, &mut under) {
            return under;
        }
        if self.shell.ui.panel().is_some() {
            // Outside of it there is only the backdrop: a click closes it.
            self.shell_under(o, ShellSurface::Panel, local, true, &mut under);
            return under;
        }

        let visible = |hatch: bool| {
            o.windows
                .iter()
                .rev()
                .filter(move |p| p.hatch == hatch || o.fullscreen.is_some())
                .filter_map(|p| self.windows.get(&p.id).filter(|w| w.mapped))
        };
        let window_under = |hatch: bool, under: &mut Under| {
            for w in visible(hatch) {
                let at = Point::from((w.rect.x as f64, w.rect.y as f64));
                for (popup, offset) in PopupManager::popups_for_surface(w.surface()) {
                    let loc = at + (offset - popup.geometry().loc).to_f64();
                    if let Some(hit) = tree_under(popup.wl_surface(), pos, loc) {
                        under.surface = Some(hit);
                        under.window = Some(w.id);
                        return true;
                    }
                }
            }
            for w in visible(hatch) {
                let border = if w.placed.is_some_and(|p| p.border) {
                    self.config.general.border
                } else {
                    0
                };
                let outer = Rect::new(
                    w.rect.x - border,
                    w.rect.y - border,
                    w.rect.w + 2 * border,
                    w.rect.h + 2 * border,
                );
                if outer.contains(pos.x, pos.y) {
                    let at = Point::from((w.rect.x as f64, w.rect.y as f64))
                        - w.window.geometry().loc.to_f64();
                    under.window = Some(w.id);
                    if w.rect.contains(pos.x, pos.y) {
                        under.surface = tree_under(w.surface(), pos, at);
                    }
                    return true;
                }
            }
            false
        };

        if o.fullscreen.is_some() {
            window_under(false, &mut under);
            return under;
        }
        if o.hatch_open {
            // The backdrop covers the rest.
            window_under(true, &mut under);
            return under;
        }
        let _ = self.layer_under(o, &[Layer::Top], local, origin, &mut under)
            || self.shell_under(o, ShellSurface::Bar, local, true, &mut under)
            || window_under(false, &mut under)
            || self.layer_under(
                o,
                &[Layer::Bottom, Layer::Background],
                local,
                origin,
                &mut under,
            )
            || (o.ground_visible
                && self.shell_under(o, ShellSurface::Ground, local, true, &mut under));
        under
    }

    fn layer_under(
        &self,
        o: &OutputState,
        layers: &[Layer],
        local: Point<f64, Logical>,
        origin: Point<f64, Logical>,
        under: &mut Under,
    ) -> bool {
        let map = layer_map_for_output(&o.output);
        for wanted in layers {
            for layer in map.layers_on(*wanted).rev() {
                let Some(geometry) = map.layer_geometry(layer) else {
                    continue;
                };
                let at = geometry.loc.to_f64();
                let hit = layer.surface_under(local - at, WindowSurfaceType::ALL);
                if let Some((surface, loc)) = hit {
                    under.surface = Some((surface, loc.to_f64() + at + origin));
                    under.layer = Some(layer.wl_surface().clone());
                    return true;
                }
            }
        }
        false
    }

    /// `solid`: the whole rectangle counts, not only its targets.
    fn shell_under(
        &self,
        o: &OutputState,
        surface: ShellSurface,
        local: Point<f64, Logical>,
        solid: bool,
        under: &mut Under,
    ) -> bool {
        let Some(p) = self.shell.picture(&o.name, surface) else {
            return false;
        };
        if !p.rect.contains(local.x, local.y) {
            return false;
        }
        let (x, y) = (local.x - p.rect.x as f64, local.y - p.rect.y as f64);
        let mut here = p
            .hits
            .iter()
            .rev()
            .filter(|h| h.rect.contains(x, y))
            .peekable();
        if here.peek().is_none() && !solid {
            return false;
        }
        let (mut hit, mut scroll) = (None, None);
        for h in here {
            match &h.target {
                Target::Scroll(up, down) => scroll = scroll.or(Some((up.clone(), down.clone()))),
                Target::Action(_) | Target::Ui(_) => hit = hit.or(Some(h.clone())),
                Target::Block => {}
            }
        }
        let at = hit.as_ref().map_or((0.0, 0.0), |h| {
            (
                (x - h.rect.x as f64) / h.rect.w.max(1) as f64,
                (y - h.rect.y as f64) / h.rect.h.max(1) as f64,
            )
        });
        under.shell = Some(ShellHit {
            surface,
            hit,
            scroll,
            at,
        });
        true
    }

    /// Global position of a window or layer surface.
    pub fn surface_origin(&self, surface: &WlSurface) -> Option<Point<f64, Logical>> {
        if let Some(id) = self.window_for(surface) {
            let w = &self.windows[&id];
            return Some(
                Point::from((w.rect.x as f64, w.rect.y as f64)) - w.window.geometry().loc.to_f64(),
            );
        }
        self.outputs.iter().find_map(|o| {
            let layer = layer_map_for_output(&o.output)
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .cloned();
            crate::handlers::layer_origin(o, &layer?).map(|p| p.to_f64())
        })
    }

    // ---- pointer ----------------------------------------------------------------

    fn pointer_moves(
        &mut self,
        delta: Point<f64, Logical>,
        raw: Point<f64, Logical>,
        time: InputTime,
    ) {
        self.activity();
        let pointer = self.pointer.clone();
        let pos = self.pointer_pos;
        let mut locked = false;
        let mut confined: Option<(Point<f64, Logical>, Option<RegionAttributes>)> = None;
        if let Some(focus) = pointer.current_focus()
            && !self.takes_pointer()
        {
            let origin = self
                .under(pos)
                .surface
                .filter(|(s, _)| *s == focus)
                .map(|(_, at)| at);
            with_pointer_constraint(&focus, &pointer, |c| {
                let Some(c) = c.filter(|c| c.is_active()) else {
                    return;
                };
                match &*c {
                    PointerConstraint::Locked(_) => locked = true,
                    PointerConstraint::Confined(c) => {
                        if let Some(origin) = origin {
                            confined = Some((origin, c.region().cloned()));
                        }
                    }
                }
            });
            let origin = origin.unwrap_or(pos);
            let event = RelativeMotionEvent {
                delta,
                delta_unaccel: raw,
                time,
            };
            pointer.relative_motion(self, Some((focus.clone(), origin)), &event);
            if locked {
                pointer.frame(self);
                return;
            }
        }
        let mut to = self.clamp_to_outputs(pos + delta);
        if let Some((origin, region)) = confined {
            let focus = pointer.current_focus();
            let allowed = |p: Point<f64, Logical>| {
                region
                    .as_ref()
                    .is_none_or(|r| r.contains((p - origin).to_i32_floor()))
                    && self.under(p).surface.map(|(s, _)| s) == focus
            };
            if !allowed(to) {
                // Slide along the edge.
                let (x, y) = (Point::from((to.x, pos.y)), Point::from((pos.x, to.y)));
                to = if allowed(x) {
                    x
                } else if allowed(y) {
                    y
                } else {
                    pos
                };
            }
        }
        self.move_pointer(to, time, true);
    }

    pub fn pointer_to(&mut self, to: Point<f64, Logical>, time: InputTime) {
        self.activity();
        let to = self.clamp_to_outputs(to);
        self.move_pointer(to, time, true);
    }

    fn takes_pointer(&self) -> bool {
        self.drag.is_some() || self.region.is_some()
    }

    /// `by_user`: may change the focus, unlike a window moving under the pointer.
    fn move_pointer(&mut self, to: Point<f64, Logical>, time: InputTime, by_user: bool) {
        let pointer = self.pointer.clone();
        let serial = SERIAL_COUNTER.next_serial();
        let from = std::mem::replace(&mut self.pointer_pos, to);
        let (old, new) = (self.output_at(from), self.output_at(to));
        if let Some(old) = old
            && (old != new.unwrap_or(old) || from != to)
        {
            self.queue_redraw(old);
        }
        if let Some(new) = new {
            self.queue_redraw(new);
        }

        if self.takes_pointer() {
            if let Some(region) = &mut self.region {
                region.now = (to.x, to.y);
            }
            pointer.motion(
                self,
                None,
                &MotionEvent {
                    location: to,
                    serial,
                    time,
                },
            );
            pointer.frame(self);
            return;
        }

        let under = self.under(to);
        self.hover(&under);
        if under.surface.is_none() && !pointer.is_grabbed() {
            self.set_cursor(CursorImageStatus::default_named());
        }
        let focus = under.surface.clone();
        pointer.motion(
            self,
            focus.clone(),
            &MotionEvent {
                location: to,
                serial,
                time,
            },
        );
        pointer.frame(self);
        if let Some((surface, origin)) = focus {
            with_pointer_constraint(&surface, &pointer, |c| {
                if let Some(c) = c.filter(|c| !c.is_active())
                    && c.region()
                        .is_none_or(|r| r.contains((to - origin).to_i32_floor()))
                {
                    c.activate();
                }
            });
        }

        if by_user
            && !pointer.is_grabbed()
            && !self.lock.is_locked()
            && self.shell.ui.panel().is_none()
        {
            self.focus_follows(&under, new);
        }
    }

    fn focus_follows(&mut self, under: &Under, output: Option<usize>) {
        if !self.config.general.focus_follows_mouse {
            return;
        }
        if let Some(id) = under.window {
            if self.layout.focused() != Some(id) {
                self.layer_focus = None;
                self.layout.focus(id);
                self.layout_dirty = true;
            }
        } else if let Some(i) = output
            && self.focused_output() != Some(i)
        {
            let name = self.outputs[i].name.clone();
            self.layout.focus_output(&name);
            self.layout_dirty = true;
        }
    }

    fn set_cursor(&mut self, cursor: CursorImageStatus) {
        if self.cursor_status != cursor {
            self.cursor_status = cursor;
            self.queue_redraw_at_pointer();
        }
    }

    /// Something may have moved under a pointer that did not.
    pub fn refresh_pointer(&mut self) {
        self.pointer_stale = true;
    }
    pub fn refresh_pointer_now(&mut self) {
        self.pointer_stale = false;
        let pos = self.pointer_pos;
        let under = self.under(pos);
        let same = self.pointer.current_focus() == under.surface.as_ref().map(|(s, _)| s.clone());
        if !same || under.shell.is_some() || self.input.hovered.is_some() {
            self.move_pointer(pos, InputTime::now(), false);
        }
    }

    fn hover(&mut self, under: &Under) {
        let id = match &under.shell {
            Some(ShellHit {
                surface: ShellSurface::Panel,
                hit: Some(hit),
                ..
            }) => match hit.target {
                Target::Ui(id) => Some(id),
                _ => None,
            },
            _ => None,
        };
        if let (Some(pressed), Some(hit)) = (self.input.pressed, &under.shell)
            && id == Some(pressed)
        {
            // Dragging a slider.
            let outcome = self.shell.ui.click(pressed, hit.at.0, hit.at.1);
            self.ui_outcome(outcome);
        }
        if self.input.hovered != id {
            self.input.hovered = id;
            let outcome = self.shell.ui.hover(id);
            self.ui_outcome(outcome);
        }
    }

    pub fn pointer_button(&mut self, button: u32, pressed: bool, time: InputTime) {
        self.activity();
        self.input.tap = None;
        let used = if pressed {
            self.button_pressed(button)
        } else {
            self.button_released(button)
        };
        if pressed && used {
            self.input.used_buttons.push(button);
        }
        let state = if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };
        if used {
            return;
        }
        let pointer = self.pointer.clone();
        let serial = SERIAL_COUNTER.next_serial();
        pointer.button(
            self,
            &ButtonEvent {
                button,
                state,
                serial,
                time,
            },
        );
        pointer.frame(self);
    }

    fn button_released(&mut self, button: u32) -> bool {
        self.input.pressed = None;
        if button == BTN_LEFT || button == BTN_RIGHT {
            if self.drag.is_some() {
                self.finish_drag();
            }
            if button == BTN_LEFT
                && let Some(region) = self.region.take_if(|r| r.start.is_some())
            {
                self.set_cursor(CursorImageStatus::default_named());
                self.queue_redraw_all();
                self.screenshot_region(region.rect());
            }
        }
        match self.input.used_buttons.iter().position(|b| *b == button) {
            Some(i) => {
                self.input.used_buttons.swap_remove(i);
                true
            }
            None => false,
        }
    }

    /// True if the press is not for a client.
    fn button_pressed(&mut self, button: u32) -> bool {
        let pos = self.pointer_pos;
        if self.lock.is_locked() {
            return self.lock.is_builtin();
        }
        if let Some(region) = &mut self.region {
            if button == BTN_LEFT {
                region.start = Some((pos.x, pos.y));
                region.now = (pos.x, pos.y);
            } else {
                self.region = None;
                self.set_cursor(CursorImageStatus::default_named());
            }
            self.queue_redraw_all();
            return true;
        }
        let under = self.under(pos);
        let mods = mods_of(&self.keyboard.modifier_state());
        if let Some(bind) =
            self.find_bind(|b| b.mods == mods && b.trigger == Trigger::Button(button))
            && !(mods == Mods::default() && under.shell.is_some())
        {
            let action = bind.action.clone();
            self.run_bound(action);
            return true;
        }
        let logo = Mods {
            logo: true,
            ..Default::default()
        };
        if let Some(id) = under.window
            && mods == logo
            && (button == BTN_LEFT || button == BTN_RIGHT)
        {
            self.layout.focus(id);
            self.layout_dirty = true;
            if button == BTN_LEFT {
                self.start_move(id);
            } else {
                let r = self.windows[&id].rect;
                let (cx, cy) = r.center();
                self.start_resize(id, pos.x < cx as f64, pos.y < cy as f64, true, true);
            }
            return true;
        }
        if self.shell.ui.panel().is_some() && under.shell.is_none() && under.layer.is_none() {
            self.close_panel();
            return true;
        }
        if let Some(shell) = under.shell {
            self.click_shell(shell, button);
            return true;
        }
        if self
            .outputs
            .iter()
            .any(|o| o.hatch_open && o.rect().contains(pos.x, pos.y))
            && under.window.is_none()
            && under.layer.is_none()
        {
            self.run_action(Action::ToggleHatch);
            return true;
        }

        // A click moves the keyboard to where it landed.
        if self.pointer.is_grabbed() {
            return false;
        }
        if let Some(layer) = &under.layer {
            let wants = self.outputs.iter().any(|o| {
                layer_map_for_output(&o.output)
                    .layer_for_surface(layer, WindowSurfaceType::TOPLEVEL)
                    .is_some_and(|l| {
                        l.cached_state().keyboard_interactivity != KeyboardInteractivity::None
                    })
            });
            if wants {
                self.layer_focus = Some(layer.clone());
                self.update_focus();
            }
        } else if let Some(id) = under.window {
            let had_layer = self.layer_focus.take().is_some();
            if self.layout.focused() != Some(id) || had_layer {
                self.layout.focus(id);
                self.apply_layout();
            }
        } else if let Some(i) = self.output_at(pos)
            && self.focused_output() != Some(i)
        {
            let name = self.outputs[i].name.clone();
            self.layout.focus_output(&name);
            self.apply_layout();
        }
        false
    }

    fn click_shell(&mut self, shell: ShellHit, button: u32) {
        let Some(hit) = shell.hit.filter(|_| button == BTN_LEFT) else {
            return;
        };
        // The bar acts on the output it is on.
        if let Some(i) = self.output_at(self.pointer_pos)
            && self.focused_output() != Some(i)
        {
            let name = self.outputs[i].name.clone();
            self.layout.focus_output(&name);
            self.layout_dirty = true;
        }
        match hit.target {
            Target::Action(action) => self.run_action(action),
            Target::Ui(id) => {
                self.input.pressed = Some(id);
                let outcome = self.shell.ui.click(id, shell.at.0, shell.at.1);
                self.ui_outcome(outcome);
            }
            Target::Scroll(..) | Target::Block => {}
        }
    }

    fn pointer_axis<B: InputBackend>(&mut self, event: B::PointerAxisEvent) {
        self.activity();
        self.input.tap = None;
        let factor = self.config.input.scroll_factor;
        let steps = |axis| event.amount_v120(axis);
        let amount = |axis| {
            event
                .amount(axis)
                .unwrap_or_else(|| steps(axis).unwrap_or(0.0) * 15.0 / NOTCH)
                * factor
        };
        // A notch counts as one; a touchpad scrolls 15 units for the same.
        let vertical = steps(Axis::Vertical).unwrap_or(amount(Axis::Vertical) / 15.0 * NOTCH);
        if vertical != 0.0 && self.wheel(vertical) {
            return;
        }
        let mut frame = AxisFrame::new(event.time()).source(event.source());
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let value = amount(axis);
            if value != 0.0 {
                frame = frame
                    .relative_direction(axis, event.relative_direction(axis))
                    .value(axis, value);
                if let Some(steps) = steps(axis) {
                    frame = frame.v120(axis, (steps * factor) as i32);
                }
            } else if event.source() == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                frame = frame.stop(axis);
            }
        }
        let pointer = self.pointer.clone();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Scrolling that the compositor uses itself. `v120`: positive is down.
    pub fn wheel(&mut self, v120: f64) -> bool {
        let mods = mods_of(&self.keyboard.modifier_state());
        let trigger = if v120 > 0.0 {
            Trigger::WheelDown
        } else {
            Trigger::WheelUp
        };
        let bound = self
            .find_bind(|b| b.mods == mods && b.trigger == trigger)
            .map(|b| b.action.clone());
        let mut to_panel = false;
        let action = bound.or_else(|| {
            let under = self.under(self.pointer_pos);
            let shell = under.shell?;
            to_panel = shell.surface == ShellSurface::Panel;
            Some(match shell.scroll {
                Some((_, down)) if v120 > 0.0 => down,
                Some((up, _)) => up,
                None => Action::None,
            })
        });
        if self.takes_pointer()
            || (self.shell.ui.panel().is_some() && action.is_none() && !to_panel)
        {
            return true;
        }
        if to_panel && matches!(action, None | Some(Action::None)) {
            let outcome = self.shell.ui.scroll(v120 / NOTCH);
            self.ui_outcome(outcome);
            return true;
        }
        let Some(action) = action else {
            self.input.wheel = 0.0;
            return to_panel;
        };
        if (self.input.wheel > 0.0) != (v120 > 0.0) {
            self.input.wheel = 0.0;
        }
        self.input.wheel += v120;
        let notches = (self.input.wheel / NOTCH).trunc();
        self.input.wheel -= notches * NOTCH;
        for _ in 0..(notches.abs() as u32).min(5) {
            self.run_action(action.clone());
        }
        true
    }

    // ---- dragging windows ----------------------------------------------------------------

    pub fn start_move(&mut self, id: WindowId) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let Some(placed) = w.placed.filter(|p| p.fullscreen.is_none()) else {
            return;
        };
        self.drag = Some(Drag::Move {
            id,
            start: self.pointer_pos,
            rect: w.rect,
            floating: placed.floating,
            moved: false,
        });
        self.begin_drag(CursorIcon::Grabbing);
    }

    pub fn start_resize(
        &mut self,
        id: WindowId,
        left: bool,
        top: bool,
        horizontal: bool,
        vertical: bool,
    ) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        if w.placed.is_none_or(|p| p.fullscreen.is_some()) {
            return;
        }
        let done = self.pointer_pos;
        self.drag = Some(Drag::Resize {
            id,
            done,
            left,
            top,
            horizontal,
            vertical,
        });
        self.begin_drag(match (horizontal, vertical, left == top) {
            (true, false, _) => CursorIcon::EwResize,
            (false, true, _) => CursorIcon::NsResize,
            (_, _, true) => CursorIcon::NwseResize,
            (_, _, false) => CursorIcon::NeswResize,
        });
    }

    fn begin_drag(&mut self, icon: CursorIcon) {
        let pointer = self.pointer.clone();
        let (serial, time) = (SERIAL_COUNTER.next_serial(), InputTime::now());
        // The window sees the pointer leave, not a button that never comes up.
        pointer.unset_grab(self, serial, time);
        let location = self.pointer_pos;
        pointer.motion(
            self,
            None,
            &MotionEvent {
                location,
                serial,
                time,
            },
        );
        pointer.frame(self);
        self.set_cursor(CursorImageStatus::Named(icon));
        self.apply_layout();
    }

    /// Brings the dragged window to where the pointer is now.
    pub fn apply_drag(&mut self) {
        let pos = self.pointer_pos;
        match &mut self.drag {
            None => {}
            Some(Drag::Move {
                id,
                start,
                rect,
                floating,
                moved,
            }) => {
                let delta = pos - *start;
                // A click with a shaky hand is not a drag.
                *moved |= delta.x.abs() > 4.0 || delta.y.abs() > 4.0;
                if !*moved {
                    return;
                }
                let (id, floating) = (*id, *floating);
                if floating {
                    let to = Rect::new(
                        rect.x + delta.x.round() as i32,
                        rect.y + delta.y.round() as i32,
                        rect.w,
                        rect.h,
                    );
                    if self.windows.get(&id).is_some_and(|w| w.rect != to) {
                        self.layout.set_floating_rect(id, to);
                        self.apply_layout();
                    }
                } else if let Some(w) = self.windows.get_mut(&id) {
                    w.drag_offset = delta;
                }
            }
            Some(Drag::Resize {
                id,
                done,
                left,
                top,
                horizontal,
                vertical,
            }) => {
                let delta = pos - *done;
                let dx = if *horizontal { delta.x.trunc() } else { 0.0 };
                let dy = if *vertical { delta.y.trunc() } else { 0.0 };
                if dx == 0.0 && dy == 0.0 {
                    return;
                }
                *done += Point::from((dx, dy));
                let (id, left, top) = (*id, *left, *top);
                self.layout.resize_by(id, dx as i32, dy as i32, left, top);
                self.apply_layout();
            }
        }
    }

    fn finish_drag(&mut self) {
        self.apply_drag();
        let Some(drag) = self.drag.take() else { return };
        if let Drag::Move {
            id,
            floating: false,
            moved,
            ..
        } = drag
        {
            let pos = self.pointer_pos;
            if let Some(w) = self.windows.get_mut(&id) {
                // Continue from where it was let go.
                let from = std::mem::take(&mut w.drag_offset);
                w.slide = Some((from, Instant::now()));
            }
            if moved {
                self.layout.drop_at(id, pos.x, pos.y);
            }
        }
        self.set_cursor(CursorImageStatus::default_named());
        self.apply_layout();
        self.refresh_pointer();
    }
}

fn tree_under(
    surface: &WlSurface,
    pos: Point<f64, Logical>,
    at: Point<f64, Logical>,
) -> Option<(WlSurface, Point<f64, Logical>)> {
    smithay::desktop::utils::under_from_surface_tree(
        surface,
        pos - at,
        (0, 0),
        WindowSurfaceType::ALL,
    )
    .map(|(s, loc)| (s, loc.to_f64() + at))
}
