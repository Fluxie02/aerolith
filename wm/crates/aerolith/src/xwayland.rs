//! X11 programs through xwayland-satellite, started when the first one
//! connects. Until then X11 costs two sleeping sockets.

use std::io::Write;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use smithay::reexports::calloop::channel;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, Mode, PostAction, RegistrationToken};
use tracing::{debug, info, warn};

use crate::state::Aerolith;

const PROGRAM: &str = "xwayland-satellite";

pub struct Satellite {
    /// `:0`
    pub display: String,
    number: u32,
    /// Filesystem and abstract socket; they stay open for the whole session.
    sockets: [OwnedFd; 2],
    watch: Vec<RegistrationToken>,
}

impl Drop for Satellite {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(format!("/tmp/.X11-unix/X{}", self.number));
        let _ = std::fs::remove_file(format!("/tmp/.X{}-lock", self.number));
    }
}

impl Aerolith {
    /// Looks for the program on a thread, then starts the session.
    pub fn start_xwayland(&mut self) {
        if !self.config.general.xwayland {
            return self.session_started();
        }
        let (tx, rx) = channel::channel::<bool>();
        let inserted = self.handle.insert_source(rx, |event, _, state| {
            if let channel::Event::Msg(works) = event {
                if works {
                    match Satellite::open() {
                        Ok(satellite) => {
                            info!(display = satellite.display, "X11 programs can connect");
                            state.xwayland = Some(satellite);
                            state.watch_x11();
                        }
                        Err(err) => warn!("no X11 display: {err}"),
                    }
                } else {
                    info!("{PROGRAM} is missing or too old; X11 programs will not run");
                }
                state.session_started();
            }
        });
        if inserted.is_err() {
            return self.session_started();
        }
        let _ = std::thread::Builder::new()
            .name("x11-check".into())
            .spawn(move || {
                let status = Command::new(PROGRAM)
                    .args([":0", "--test-listenfd-support"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = tx.send(status.is_ok_and(|s| s.success()));
            });
    }

    fn watch_x11(&mut self) {
        let Some(x) = &mut self.xwayland else { return };
        for socket in &x.sockets {
            let Ok(fd) = socket.try_clone() else { continue };
            let source = Generic::new(fd, Interest::READ, Mode::Level);
            let token = self
                .handle
                .insert_source(source, |_, _, state: &mut Aerolith| {
                    state.x11_client_waits();
                    Ok(PostAction::Continue)
                });
            x.watch.extend(token.ok());
        }
    }

    fn x11_client_waits(&mut self) {
        let env = self.child_env();
        let Some(x) = &mut self.xwayland else { return };
        // From here on the satellite accepts; watch again when it is gone.
        for token in x.watch.drain(..) {
            self.handle.disable(&token).ok();
            self.handle
                .insert_idle(move |state| state.handle.remove(token));
        }
        let fds: Vec<OwnedFd> = x
            .sockets
            .iter()
            .filter_map(|s| s.try_clone().ok())
            .collect();
        let display = x.display.clone();
        let (tx, rx) = channel::channel::<bool>();
        let _ = self.handle.insert_source(rx, |event, _, state| {
            if let channel::Event::Msg(ran) = event {
                if ran {
                    state.watch_x11();
                } else {
                    state.tell_user(
                        "X11 programs cannot run",
                        "xwayland-satellite could not be started.",
                    );
                }
            }
        });
        let _ = std::thread::Builder::new()
            .name("x11".into())
            .spawn(move || {
                let mut command = Command::new(PROGRAM);
                command
                    .arg(&display)
                    .env_remove("DISPLAY")
                    .envs(env.into_iter().filter(|(k, _)| k != "DISPLAY"));
                for fd in &fds {
                    command.arg("-listenfd").arg(fd.as_raw_fd().to_string());
                }
                command.stdin(Stdio::null());
                let raw: Vec<i32> = fds.iter().map(|f| f.as_raw_fd()).collect();
                // SAFETY: only async-signal-safe calls between fork and exec.
                unsafe {
                    command.pre_exec(move || {
                        for fd in &raw {
                            // The sockets are close-on-exec; these must survive.
                            libc::fcntl(*fd, libc::F_SETFD, 0);
                        }
                        let mut none: libc::sigset_t = std::mem::zeroed();
                        libc::sigemptyset(&mut none);
                        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
                        Ok(())
                    });
                }
                let started = std::time::Instant::now();
                let status = command.status();
                debug!(?status, "{PROGRAM} ended");
                // One that dies at once would be started again forever.
                let ran = status.is_ok() && started.elapsed().as_secs() >= 2;
                let _ = tx.send(ran);
            });
    }
}

impl Satellite {
    fn open() -> std::io::Result<Self> {
        std::fs::create_dir_all("/tmp/.X11-unix")?;
        for number in 0..64 {
            let lock = format!("/tmp/.X{number}-lock");
            let created = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock);
            let Ok(mut file) = created else { continue };
            let _ = writeln!(file, "{:>10}", std::process::id());
            let path = PathBuf::from(format!("/tmp/.X11-unix/X{number}"));
            let abstract_name = format!("/tmp/.X11-unix/X{number}");
            let sockets = (|| {
                let hidden = UnixListener::bind_addr(&SocketAddr::from_abstract_name(
                    abstract_name.as_bytes(),
                )?)?;
                // Ours: the lock file was free.
                let _ = std::fs::remove_file(&path);
                let visible = UnixListener::bind(&path)?;
                std::io::Result::Ok([OwnedFd::from(visible), OwnedFd::from(hidden)])
            })();
            match sockets {
                Ok(sockets) => {
                    return Ok(Satellite {
                        display: format!(":{number}"),
                        number,
                        sockets,
                        watch: Vec::new(),
                    });
                }
                Err(_) => {
                    let _ = std::fs::remove_file(&lock);
                }
            }
        }
        Err(std::io::Error::other("all display numbers are taken"))
    }
}
