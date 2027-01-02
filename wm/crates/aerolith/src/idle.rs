//! Lock, displays off and suspend after a time without input.
//!
//! Input hardly does more than write a timestamp. One timer wakes up at the next step and
//! goes back to sleep if there was input in the meantime.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use aerolith_types::ServiceCommand;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::IsAlive;
use smithay::wayland::compositor::get_parent;

use crate::state::Aerolith;

/// How much too early an idle program may act.
const TELL_EVERY: Duration = Duration::from_millis(100);

pub struct Idle {
    handle: LoopHandle<'static, Aerolith>,
    last_input: Instant,
    /// When other programs were last told of it.
    told: Option<Instant>,
    timer: Option<RegistrationToken>,
    /// Steps already taken since the last input.
    done: [bool; 3],
    pub inhibitors: HashSet<WlSurface>,
    inhibited: bool,
    pub displays_off: bool,
}

impl Idle {
    pub fn new(handle: &LoopHandle<'static, Aerolith>) -> Self {
        Idle {
            handle: handle.clone(),
            last_input: Instant::now(),
            told: None,
            timer: None,
            done: [false; 3],
            inhibitors: HashSet::new(),
            inhibited: false,
            displays_off: false,
        }
    }

    /// Start counting from zero.
    pub fn reset(&mut self) {
        self.last_input = Instant::now();
        self.done = [false; 3];
        if let Some(token) = self.timer.take() {
            self.handle.remove(token);
        }
        // The next loop iteration arms the timer with the current config.
        self.handle.insert_idle(|state| state.arm_idle());
    }
}

impl Aerolith {
    fn idle_steps(&self) -> [Option<Duration>; 3] {
        let c = &self.config.idle;
        [c.lock_after, c.displays_off_after, c.suspend_after]
            .map(|s| (s > 0).then(|| Duration::from_secs(s as u64)))
    }

    fn arm_idle(&mut self) {
        if self.idle.timer.is_some() || self.idle.inhibited {
            return;
        }
        let idle = self.idle.last_input.elapsed();
        let next = self
            .idle_steps()
            .into_iter()
            .zip(self.idle.done)
            .filter_map(|(s, done)| s.filter(|_| !done))
            .min();
        let Some(next) = next else { return };
        let token = self.handle.insert_source(
            Timer::from_duration(next.saturating_sub(idle)),
            |_, _, state| {
                state.idle.timer = None;
                state.idle_timer();
                state.arm_idle();
                TimeoutAction::Drop
            },
        );
        self.idle.timer = token.ok();
    }

    fn idle_timer(&mut self) {
        let idle = self.idle.last_input.elapsed();
        let steps = self.idle_steps();
        for (i, step) in steps.into_iter().enumerate() {
            if self.idle.done[i] || step.is_none_or(|s| idle < s) {
                continue;
            }
            self.idle.done[i] = true;
            match i {
                0 => self.lock_session(),
                1 => self.set_displays(false),
                _ => self.services.send(ServiceCommand::Suspend),
            }
        }
    }

    /// Any input from the user.
    pub fn activity(&mut self) {
        self.idle.last_input = Instant::now();
        // Walks all clients and restarts their timers: too much for each of the
        // thousands of events per second that a mouse sends.
        let now = self.idle.last_input;
        if self.idle.told.is_none_or(|t| now - t >= TELL_EVERY) {
            self.idle.told = Some(now);
            let seat = self.seat.clone();
            self.proto.idle_notifier.notify_activity(&seat);
        }
        if self.idle.done != [false; 3] {
            self.idle.done = [false; 3];
            if let Some(token) = self.idle.timer.take() {
                self.handle.remove(token);
            }
            self.arm_idle();
        }
        if self.idle.displays_off {
            self.set_displays(true);
        }
    }

    pub fn set_displays(&mut self, on: bool) {
        if self.idle.displays_off != on {
            return;
        }
        self.idle.displays_off = !on;
        self.backend.set_displays(on);
        if on {
            self.clock_tick();
            self.redraw_from_scratch();
        } else {
            self.arm_hidden_frames();
            // A locked frame that was on its way will not arrive any more.
            self.check_locked_frames();
        }
        self.shell_dirty_all();
    }

    /// A video player only counts while its window is in view.
    pub fn update_idle_inhibit(&mut self) {
        self.idle.inhibitors.retain(|s| s.alive());
        let inhibited = self.idle.inhibitors.iter().any(|s| {
            let mut root = s.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            match self.window_for(&root) {
                Some(id) => self.windows[&id].output.is_some(),
                None => self.mapped_layers.contains(&root),
            }
        });
        if self.idle.inhibited == inhibited {
            return;
        }
        self.idle.inhibited = inhibited;
        self.proto.idle_notifier.set_is_inhibited(inhibited);
        self.idle.reset();
    }
}
