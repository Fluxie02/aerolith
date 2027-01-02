//! Starting programs, and telling the rest of the session where we are.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use tracing::{debug, info, warn};

use crate::state::Aerolith;

impl Aerolith {
    /// Variables every program started from here gets.
    pub fn child_env(&self) -> Vec<(String, String)> {
        let mut env = vec![
            ("WAYLAND_DISPLAY".to_string(), self.socket_name.clone()),
            ("XDG_CURRENT_DESKTOP".into(), "aerolith".into()),
            ("XDG_SESSION_TYPE".into(), "wayland".into()),
            (
                "AEROLITH_SOCKET".into(),
                self.ipc.path.display().to_string(),
            ),
            (
                "XCURSOR_THEME".into(),
                self.config.input.cursor_theme.clone(),
            ),
            (
                "XCURSOR_SIZE".into(),
                self.config.input.cursor_size.to_string(),
            ),
        ];
        if let Some(x) = &self.xwayland {
            env.push(("DISPLAY".into(), x.display.clone()));
        }
        env.extend(self.config.env.iter().map(|(k, v)| (k.clone(), v.clone())));
        env
    }

    pub fn spawn(&mut self, command: &str) {
        info!(command, "starting");
        let mut child = Command::new("/bin/sh");
        child.arg("-c").arg(command);
        self.launch(child);
    }

    fn launch(&self, mut command: Command) {
        command
            .env_remove("DISPLAY")
            .envs(self.child_env())
            .stdin(Stdio::null());
        if let Some(home) = std::env::var_os("HOME") {
            command.current_dir(home);
        }
        detach(command);
    }

    /// Once per session, when outputs and X11 are ready.
    pub fn session_started(&mut self) {
        if std::mem::replace(&mut self.session_started, true) {
            return;
        }
        if self.backend.is_real_session() {
            // Portals and user services are started by systemd and D-Bus, which
            // do not know this display yet.
            let names = "WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE AEROLITH_SOCKET \
                         XCURSOR_THEME XCURSOR_SIZE";
            let mut announce = Command::new("/bin/sh");
            announce.arg("-c").arg(format!(
                "if command -v systemctl >/dev/null; then systemctl --user import-environment {names}; fi; \
                 if command -v dbus-update-activation-environment >/dev/null; then \
                 dbus-update-activation-environment {names}; fi; \
                 if command -v systemctl >/dev/null; then \
                 systemctl --user start --no-block aerolith-session.target 2>/dev/null; fi; true"
            ));
            self.launch(announce);
        }
        for command in &self.config.clone().autostart {
            self.spawn(command);
        }
    }

    pub fn session_ended(&mut self) {
        if !self.backend.is_real_session() {
            return;
        }
        // Waits, but there is nobody left to keep waiting.
        let _ = Command::new("systemctl")
            .args(["--user", "stop", "aerolith-session.target"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("systemctl")
            .args([
                "--user",
                "unset-environment",
                "WAYLAND_DISPLAY",
                "DISPLAY",
                "AEROLITH_SOCKET",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Starts a program in a session of its own and collects its exit status.
/// On a thread of its own, because reading a program from disk takes time.
fn detach(mut command: Command) {
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            // The compositor raised its own limit; old programs that use
            // select() break with a high one.
            let mut limit: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 {
                limit.rlim_cur = limit.rlim_max.min(1024);
                libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
            }
            unblock_signals();
            Ok(())
        });
    }
    let run = move || match command.spawn() {
        Ok(mut child) => {
            let status = child.wait();
            debug!(?status, "program ended");
        }
        Err(err) => warn!("could not start a program: {err}"),
    };
    if let Err(err) = std::thread::Builder::new()
        .name("child".into())
        .stack_size(128 * 1024)
        .spawn(run)
    {
        warn!("could not start a program: {err}");
    }
}

/// The compositor blocks the signals it waits for, and programs inherit that.
/// Only async-signal-safe calls: this runs between fork and exec.
pub fn unblock_signals() {
    // SAFETY: plain libc calls on a local value.
    unsafe {
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
    }
}
