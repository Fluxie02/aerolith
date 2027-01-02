//! The control socket: one JSON request per line, one JSON answer per line.
//! Also the client side, `aerolith-wm msg`.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

use aerolith_config::Problem;
use aerolith_types::{Event, OutputInfo, Request, Response, TestInput, WindowInfo, WorkspaceInfo};
use smithay::backend::input::InputTime;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use tracing::debug;

use crate::state::Aerolith;

const MAX_LINE: usize = 64 * 1024;

pub struct IpcServer {
    pub path: PathBuf,
    subscribers: Vec<UnixStream>,
    last: (Vec<WindowInfo>, Vec<WorkspaceInfo>),
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

struct Connection {
    stream: UnixStream,
    input: Vec<u8>,
}

impl IpcServer {
    pub fn start(
        handle: &LoopHandle<'static, Aerolith>,
        display: &str,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
        let path = PathBuf::from(dir).join(format!("aerolith-wm.{display}.sock"));
        // The Wayland socket of this name is ours, so a leftover is stale.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        handle.insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, state| {
                while let Ok((stream, _)) = listener.accept() {
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    let Ok(reader) = stream.try_clone() else {
                        continue;
                    };
                    let mut connection = Connection {
                        stream,
                        input: Vec::new(),
                    };
                    let source = Generic::new(reader, Interest::READ, Mode::Level);
                    let _ = state.handle.insert_source(source, move |_, reader, state| {
                        // SAFETY: the stream is not dropped here.
                        let reader = unsafe { reader.get_mut() };
                        Ok(if connection.ready(reader, state) {
                            PostAction::Continue
                        } else {
                            PostAction::Remove
                        })
                    });
                }
                Ok(PostAction::Continue)
            },
        )?;
        Ok(IpcServer {
            path,
            subscribers: Vec::new(),
            last: Default::default(),
        })
    }

    fn send(&mut self, event: &Event) {
        if self.subscribers.is_empty() {
            return;
        }
        let Ok(mut line) = serde_json::to_vec(event) else {
            return;
        };
        line.push(b'\n');
        // Whoever does not read is dropped; nobody makes the compositor wait.
        self.subscribers
            .retain_mut(|s| matches!(s.write(&line), Ok(n) if n == line.len()));
    }

    pub fn publish(&mut self, windows: &[WindowInfo], workspaces: &[WorkspaceInfo]) {
        if self.subscribers.is_empty() {
            return;
        }
        if self.last.0 != windows {
            self.last.0 = windows.to_vec();
            self.send(&Event::Windows {
                windows: windows.to_vec(),
            });
        }
        if self.last.1 != workspaces {
            self.last.1 = workspaces.to_vec();
            self.send(&Event::Workspaces {
                workspaces: workspaces.to_vec(),
            });
        }
    }

    pub fn config_reloaded(&mut self, problems: &[Problem]) {
        self.send(&Event::ConfigReloaded {
            errors: problems.iter().map(|p| p.message.clone()).collect(),
        });
    }
}

impl Connection {
    /// False closes the connection.
    fn ready(&mut self, reader: &mut UnixStream, state: &mut Aerolith) -> bool {
        let mut chunk = [0; 4096];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => return false,
                Ok(n) => self.input.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
            if self.input.len() > MAX_LINE {
                return false;
            }
        }
        while let Some(end) = self.input.iter().position(|b| *b == b'\n') {
            let request = serde_json::from_slice::<Request>(&self.input[..=end]);
            self.input.drain(..=end);
            let answer = match request {
                Ok(Request::Subscribe) => {
                    if let Ok(stream) = self.stream.try_clone() {
                        if state.ipc.subscribers.is_empty() {
                            // Not kept while nobody listens.
                            state.ipc.last = (state.window_infos(), state.workspace_infos());
                        }
                        state.ipc.subscribers.push(stream);
                    }
                    Response::Ok
                }
                Ok(request) => state.answer(request),
                Err(err) => Response::Error {
                    message: err.to_string(),
                },
            };
            let Ok(mut text) = serde_json::to_vec(&answer) else {
                return false;
            };
            text.push(b'\n');
            if !matches!(self.stream.write(&text), Ok(n) if n == text.len()) {
                debug!("a control client does not read its answers");
                return false;
            }
        }
        true
    }
}

pub fn outputs(state: &Aerolith) -> Vec<OutputInfo> {
    let focused = state.focused_output();
    state
        .outputs
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let p = o.output.physical_properties();
            let show = |m: smithay::output::Mode| {
                format!("{}x{}@{:.3}", m.size.w, m.size.h, m.refresh as f64 / 1000.0)
            };
            OutputInfo {
                name: o.name.clone(),
                description: format!("{} {} {}", p.make, p.model, p.serial_number)
                    .trim()
                    .to_string(),
                rect: o.rect(),
                scale: o.scale(),
                mode: o.output.current_mode().map(show).unwrap_or_default(),
                modes: o.output.modes().into_iter().map(show).collect(),
                vrr: state.backend.vrr(&o.name),
                focused: focused == Some(i),
                fullscreen: o.fullscreen.is_some(),
            }
        })
        .collect()
}

impl Aerolith {
    fn answer(&mut self, request: Request) -> Response {
        match request {
            Request::Action { action } => {
                self.run_action(action);
                Response::Ok
            }
            Request::Version => Response::Version {
                version: env!("CARGO_PKG_VERSION").into(),
            },
            Request::Outputs => Response::Outputs {
                outputs: outputs(self),
            },
            Request::Workspaces => Response::Workspaces {
                workspaces: self.workspace_infos(),
            },
            Request::Windows => Response::Windows {
                windows: self.window_infos(),
            },
            Request::Stats => {
                let mut stats = self.stats.clone();
                stats.shell_buffer_bytes = self.shell.buffer_bytes();
                let leads = self.outputs.iter().filter_map(|o| o.pacer.lead());
                stats.frame_lead_us = leads.max().unwrap_or_default().as_micros() as u32;
                Response::Stats { stats }
            }
            Request::Subscribe => Response::Ok,
            Request::Capture { output, path } => {
                if self.lock.is_locked() && !self.backend.is_headless() {
                    return Response::Error {
                        message: "The session is locked.".into(),
                    };
                }
                match self.capture_to(output.as_deref(), &path) {
                    Ok(()) => Response::Ok,
                    Err(message) => Response::Error { message },
                }
            }
            Request::Input { input } => {
                if !self.backend.is_headless() {
                    return Response::Error {
                        message: "Only for tests without a display.".into(),
                    };
                }
                self.test_input(input);
                Response::Ok
            }
        }
    }

    fn test_input(&mut self, input: TestInput) {
        let time = InputTime::now();
        match input {
            // XKB counts from 8.
            TestInput::Key { code, pressed } => self.key((code + 8).into(), pressed, time, false),
            TestInput::Motion { x, y } => self.pointer_to((x, y).into(), time),
            TestInput::Button { code, pressed } => self.pointer_button(code, pressed, time),
            TestInput::Wheel { notches } => {
                if !self.wheel(notches as f64 * 120.0) {
                    use smithay::backend::input::{Axis, AxisSource};
                    let frame = smithay::input::pointer::AxisFrame::new(time)
                        .source(AxisSource::Wheel)
                        .value(Axis::Vertical, notches as f64 * 15.0)
                        .v120(Axis::Vertical, notches * 120);
                    let pointer = self.pointer.clone();
                    pointer.axis(self, frame);
                    pointer.frame(self);
                }
            }
        }
    }
}

// ---- `aerolith-wm msg` ----------------------------------------------------------------

pub const MSG_HELP: &str = "\
Talk to the running AEROLITH.

  aerolith-wm msg <action>            run an action, for example: workspace 3
  aerolith-wm msg windows             list windows (also: outputs, workspaces,
                                      stats, version), as JSON
  aerolith-wm msg capture FILE [OUT]  write a picture of an output as PNG
  aerolith-wm msg subscribe           print changes as they happen
  aerolith-wm msg --raw JSON          send a request as it is";

pub fn client(args: &[String]) -> Result<(), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let request = match words.as_slice() {
        [] | ["-h" | "--help"] => {
            println!("{MSG_HELP}");
            return Ok(());
        }
        ["--raw", json] => serde_json::from_str(json).map_err(|e| e.to_string())?,
        ["version"] => Request::Version,
        ["outputs"] => Request::Outputs,
        ["workspaces"] => Request::Workspaces,
        ["windows"] => Request::Windows,
        ["stats"] => Request::Stats,
        ["subscribe"] => Request::Subscribe,
        ["capture", path, rest @ ..] => Request::Capture {
            path: std::path::absolute(path).map_err(|e| e.to_string())?,
            output: rest.first().map(|s| s.to_string()),
        },
        words => Request::Action {
            action: aerolith_config::parse_action(&words.join(" "))?,
        },
    };
    let path = std::env::var_os("AEROLITH_SOCKET")
        .map(PathBuf::from)
        .or_else(|| {
            let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
            let display = std::env::var("WAYLAND_DISPLAY").ok()?;
            Some(dir.join(format!("aerolith-wm.{display}.sock")))
        })
        .ok_or("AEROLITH is not running in this session (AEROLITH_SOCKET is not set).")?;
    let mut stream = UnixStream::connect(&path)
        .map_err(|e| format!("Cannot reach AEROLITH at {}: {e}", path.display()))?;
    let mut line = serde_json::to_string(&request).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    for line in BufReader::new(stream).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if request == Request::Subscribe {
            println!("{line}");
            continue;
        }
        return match serde_json::from_str::<Response>(&line) {
            Ok(Response::Ok) => Ok(()),
            Ok(Response::Error { message }) => Err(message),
            Ok(Response::Version { version }) => {
                println!("{version}");
                Ok(())
            }
            Ok(other) => {
                // Only the content: `{"result":"windows","windows":[...]}` is for programs.
                let value = serde_json::to_value(other).map_err(|e| e.to_string())?;
                let content = value
                    .as_object()
                    .and_then(|o| o.iter().find(|(k, _)| *k != "result"))
                    .map(|(_, v)| v);
                let text = serde_json::to_string_pretty(content.unwrap_or(&value))
                    .map_err(|e| e.to_string())?;
                println!("{text}");
                Ok(())
            }
            Err(err) => Err(err.to_string()),
        };
    }
    if request == Request::Subscribe {
        return Ok(());
    }
    Err("AEROLITH closed the connection without an answer.".into())
}
