//! Audio through PipeWire's PulseAudio server, on a standard libpulse
//! mainloop. Commands wake the loop through an eventfd.

use crate::sys::{self, Inbox, Inotify, Input};
use crate::{Changed, Sink};
use aerolith_types::{Audio, AudioDevice, ServiceCommand, ServiceEvent};
use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::subscribe::InterestMaskSet;
use libpulse_binding::context::{Context, FlagSet, State};
use libpulse_binding::mainloop::api::Mainloop as _;
use libpulse_binding::mainloop::events::io::FlagSet as IoFlags;
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::volume::{ChannelVolumes, Volume};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const MAX_PERCENT: u32 = 150;
const MAX_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Clone)]
struct Endpoint {
    index: u32,
    name: String,
    description: String,
    volume: ChannelVolumes,
    muted: bool,
    monitor: bool,
}

struct Record {
    source: u32,
    ignored: bool,
}

/// Replies of one refresh, gathered by callbacks.
#[derive(Default)]
struct Snapshot {
    default_sink: String,
    default_source: String,
    sinks: Vec<Endpoint>,
    sources: Vec<Endpoint>,
    records: Vec<Record>,
    pending: u8,
}

#[derive(Default)]
struct Shared {
    building: Snapshot,
    done: Option<Snapshot>,
    dirty: bool,
    /// Sink inputs to move to this sink, filled by a list reply.
    moves: Vec<(u32, String)>,
}

pub(crate) fn percent(volume: Volume) -> u32 {
    (f64::from(volume.0) * 100.0 / f64::from(Volume::NORMAL.0)).round() as u32
}

fn volume(percent: u32) -> Volume {
    Volume((u64::from(percent) * u64::from(Volume::NORMAL.0) / 100) as u32)
}

/// Clamped to 0..150; going up by steps stops at 100.
pub(crate) fn adjusted(current: u32, delta: i32) -> u32 {
    let next = (i64::from(current) + i64::from(delta)).clamp(0, i64::from(MAX_PERCENT)) as u32;
    if delta > 0 {
        next.min(100).max(current.min(MAX_PERCENT))
    } else {
        next
    }
}

fn state_of(snapshot: &Snapshot) -> Option<Audio> {
    let sink = snapshot
        .sinks
        .iter()
        .find(|s| s.name == snapshot.default_sink)?;
    let mic = snapshot
        .sources
        .iter()
        .find(|s| s.name == snapshot.default_source && !s.monitor);
    let mic_in_use = snapshot.records.iter().any(|r| {
        !r.ignored
            && snapshot
                .sources
                .iter()
                .any(|s| s.index == r.source && !s.monitor)
    });
    Some(Audio {
        volume: percent(sink.volume.max()),
        muted: sink.muted,
        mic_muted: mic.map(|m| m.muted),
        mic_in_use,
        outputs: snapshot
            .sinks
            .iter()
            .map(|s| AudioDevice {
                id: s.index,
                name: s.description.clone(),
                active: s.index == sink.index,
            })
            .collect(),
    })
}

fn refresh(context: &Context, shared: &Rc<RefCell<Shared>>) {
    shared.borrow_mut().building = Snapshot {
        pending: 4,
        ..Snapshot::default()
    };
    fn finish(shared: &mut Shared) {
        shared.building.pending = shared.building.pending.saturating_sub(1);
        if shared.building.pending == 0 {
            shared.done = Some(std::mem::take(&mut shared.building));
        }
    }
    let introspect = context.introspect();
    let s = shared.clone();
    introspect.get_server_info(move |info| {
        let mut s = s.borrow_mut();
        s.building.default_sink = info.default_sink_name.as_deref().unwrap_or("").into();
        s.building.default_source = info.default_source_name.as_deref().unwrap_or("").into();
        finish(&mut s);
    });
    let s = shared.clone();
    introspect.get_sink_info_list(move |result| match result {
        ListResult::Item(i) => s.borrow_mut().building.sinks.push(Endpoint {
            index: i.index,
            name: i.name.as_deref().unwrap_or("").into(),
            description: i.description.as_deref().unwrap_or("Output").into(),
            volume: i.volume,
            muted: i.mute,
            monitor: false,
        }),
        ListResult::End | ListResult::Error => finish(&mut s.borrow_mut()),
    });
    let s = shared.clone();
    introspect.get_source_info_list(move |result| match result {
        ListResult::Item(i) => s.borrow_mut().building.sources.push(Endpoint {
            index: i.index,
            name: i.name.as_deref().unwrap_or("").into(),
            description: i.description.as_deref().unwrap_or("Input").into(),
            volume: i.volume,
            muted: i.mute,
            monitor: i.monitor_of_sink.is_some(),
        }),
        ListResult::End | ListResult::Error => finish(&mut s.borrow_mut()),
    });
    let s = shared.clone();
    introspect.get_source_output_info_list(move |result| match result {
        ListResult::Item(i) => {
            // Level meters record too, but nobody is listening.
            let peaks = i.resample_method.as_deref() == Some("peaks");
            let mixer = i
                .proplist
                .get_str("application.id")
                .is_some_and(|id| id == "org.PulseAudio.pavucontrol");
            s.borrow_mut().building.records.push(Record {
                source: i.source,
                ignored: peaks || mixer || i.corked,
            });
        }
        ListResult::End | ListResult::Error => finish(&mut s.borrow_mut()),
    });
}

fn report(ok: bool, sink: &Sink, text: &'static str) {
    if !ok {
        sink.failed(text);
    }
}

fn apply(
    context: &mut Context,
    snapshot: &mut Snapshot,
    shared: &Rc<RefCell<Shared>>,
    command: ServiceCommand,
    sink: &Sink,
) {
    let mut introspect = context.introspect();
    let default = snapshot.default_sink.clone();
    let current = snapshot.sinks.iter_mut().find(|s| s.name == default);
    let done = |text: &'static str| -> Option<Box<dyn FnMut(bool)>> {
        let sink = sink.clone();
        Some(Box::new(move |ok| report(ok, &sink, text)))
    };
    match command {
        ServiceCommand::AdjustVolume(_) | ServiceCommand::SetVolume(_) => {
            let Some(current) = current else {
                return sink.failed("There is no audio output.");
            };
            let now = percent(current.volume.max());
            let target = match command {
                ServiceCommand::AdjustVolume(delta) => adjusted(now, delta),
                ServiceCommand::SetVolume(v) => v.min(MAX_PERCENT),
                _ => return,
            };
            let mut cv = current.volume;
            // Scaling keeps the balance; a silent sink has none to keep.
            if cv.max() == Volume::MUTED {
                let channels = cv.len();
                cv.set(channels, volume(target));
            } else {
                cv.scale(volume(target));
            }
            // Remembered at once so quick key presses add up.
            current.volume = cv;
            introspect.set_sink_volume_by_index(
                current.index,
                &cv,
                done("Could not set the volume."),
            );
        }
        ServiceCommand::ToggleMute => {
            let Some(current) = current else {
                return sink.failed("There is no audio output.");
            };
            current.muted = !current.muted;
            introspect.set_sink_mute_by_index(
                current.index,
                current.muted,
                done("Could not mute the output."),
            );
        }
        ServiceCommand::ToggleMicMute => {
            let name = snapshot.default_source.clone();
            let mic = snapshot
                .sources
                .iter_mut()
                .find(|s| s.name == name && !s.monitor);
            let Some(mic) = mic else {
                return sink.failed("There is no microphone.");
            };
            mic.muted = !mic.muted;
            introspect.set_source_mute_by_index(
                mic.index,
                mic.muted,
                done("Could not mute the microphone."),
            );
        }
        ServiceCommand::SetAudioOutput(index) => {
            let Some(name) = snapshot
                .sinks
                .iter()
                .find(|s| s.index == index)
                .map(|s| s.name.clone())
            else {
                return sink.failed("That audio output is gone.");
            };
            snapshot.default_sink = name.clone();
            let failed = sink.clone();
            context.set_default_sink(&name, move |ok| {
                report(ok, &failed, "Could not switch the audio output.")
            });
            // Running streams follow to the new output.
            let s = shared.clone();
            context
                .introspect()
                .get_sink_input_info_list(move |result| {
                    if let ListResult::Item(i) = result {
                        s.borrow_mut().moves.push((i.index, name.clone()));
                    }
                });
        }
        _ => {}
    }
}

fn socket_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
}

/// Wait for the server: until its socket appears, or for `backoff` when the
/// socket exists but connecting failed. Returns false to stop.
fn wait(inbox: &Inbox, sink: &Sink, backoff: Duration) -> bool {
    let runtime = socket_dir();
    let socket = runtime.as_ref().map(|r| r.join("pulse/native"));
    let remote = std::env::var_os("PULSE_SERVER").is_some();
    let inotify = Inotify::new().ok();
    let watch = |inotify: &Inotify, runtime: &Path| {
        let mask = libc::IN_CREATE | libc::IN_MOVED_TO;
        inotify.watch(runtime, mask);
        inotify.watch(&runtime.join("pulse"), mask);
    };
    if let (Some(i), Some(r)) = (&inotify, &runtime) {
        watch(i, r);
    }
    // Only retry on a timer when something is there to retry against.
    let timed = remote || socket.as_ref().is_some_and(|s| s.exists());
    let deadline = timed.then(|| Instant::now() + backoff);
    loop {
        let left = deadline.map(|d| d.saturating_duration_since(Instant::now()));
        if left == Some(Duration::ZERO) {
            return true;
        }
        let fd = inotify.as_ref().map_or(-1, Inotify::fd);
        let ready = sys::poll(&[inbox.fd(), fd], left);
        if let (true, Some(i), Some(r)) = (ready[1], &inotify, &runtime) {
            let relevant = i
                .read()
                .iter()
                .any(|e| e.name == b"native" || e.name == b"pulse");
            watch(i, r);
            if relevant && socket.as_ref().is_some_and(|s| s.exists()) {
                return true;
            }
        }
        inbox.clear();
        while let Ok(input) = inbox.rx.try_recv() {
            match input {
                Input::Stop => return false,
                Input::Command(_) => sink.failed("No audio server is running."),
            }
        }
    }
}

enum Outcome {
    Stop,
    Retry { connected: bool },
}

fn session(inbox: &Inbox, sink: &Sink, state: &mut Changed<Option<Audio>>) -> Outcome {
    let retry = Outcome::Retry { connected: false };
    let Some(mut mainloop) = Mainloop::new() else {
        return retry;
    };
    let Some(mut context) = Context::new(&mainloop, "AEROLITH") else {
        return retry;
    };
    if context.connect(None, FlagSet::NOAUTOSPAWN, None).is_err() {
        return retry;
    }
    // Makes `iterate` return when a command arrives.
    let wake = mainloop.new_io_event(
        inbox.fd(),
        IoFlags::INPUT,
        Box::new(|_, fd, _| sys::drain(fd)),
    );
    let shared = Rc::new(RefCell::new(Shared::default()));
    let mut snapshot: Option<Snapshot> = None;
    let mut queued = Vec::new();
    let mut subscribed = false;
    let mut connected = false;
    let outcome = loop {
        if !matches!(mainloop.iterate(true), IterateResult::Success(_)) {
            break Outcome::Retry { connected };
        }
        match context.get_state() {
            State::Ready if !subscribed => {
                subscribed = true;
                connected = true;
                let s = shared.clone();
                context.set_subscribe_callback(Some(Box::new(move |_, _, _| {
                    s.borrow_mut().dirty = true;
                })));
                context.subscribe(
                    InterestMaskSet::SINK
                        | InterestMaskSet::SOURCE
                        | InterestMaskSet::SOURCE_OUTPUT
                        | InterestMaskSet::SERVER,
                    |_| {},
                );
                shared.borrow_mut().dirty = true;
            }
            State::Failed | State::Terminated => break Outcome::Retry { connected },
            _ => {}
        }
        let mut stop = false;
        while let Ok(input) = inbox.rx.try_recv() {
            match input {
                Input::Stop => stop = true,
                Input::Command(command) => queued.push(command),
            }
        }
        if stop {
            break Outcome::Stop;
        }
        if let Some(done) = shared.borrow_mut().done.take() {
            state.send(sink, state_of(&done), ServiceEvent::Audio);
            snapshot = Some(done);
        }
        if let Some(snapshot) = &mut snapshot {
            for command in queued.drain(..) {
                apply(&mut context, snapshot, &shared, command, sink);
            }
        }
        let moves = std::mem::take(&mut shared.borrow_mut().moves);
        for (input, to) in moves {
            context
                .introspect()
                .move_sink_input_by_name(input, &to, None);
        }
        let start = {
            let mut s = shared.borrow_mut();
            let start = subscribed && s.dirty && s.building.pending == 0;
            if start {
                s.dirty = false;
            }
            start
        };
        if start {
            refresh(&context, &shared);
        }
    };
    context.set_subscribe_callback(None);
    context.disconnect();
    drop(wake);
    outcome
}

pub(crate) fn run(inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let mut backoff = Duration::from_secs(1);
    loop {
        match session(&inbox, &sink, &mut state) {
            Outcome::Stop => return,
            Outcome::Retry { connected } => {
                if connected {
                    backoff = Duration::from_secs(1);
                }
                state.send(&sink, None, ServiceEvent::Audio);
                if !wait(&inbox, &sink, backoff) {
                    return;
                }
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stop_at_100_going_up() {
        assert_eq!(adjusted(98, 5), 100);
        assert_eq!(adjusted(100, 5), 100);
        assert_eq!(adjusted(130, 5), 130);
        assert_eq!(adjusted(130, -5), 125);
        assert_eq!(adjusted(2, -5), 0);
        assert_eq!(percent(volume(150)), 150);
    }
}
