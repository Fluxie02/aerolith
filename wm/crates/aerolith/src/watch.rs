//! Signals and changes of the config file.

use std::ffi::{CString, OsStr, OsString};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction};
use tracing::{info, warn};

use crate::state::Aerolith;

/// SIGTERM, SIGINT and SIGHUP end the session in an orderly way.
pub fn signals(handle: &LoopHandle<'static, Aerolith>) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: plain libc calls; the descriptor is checked before it is owned.
    let fd = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut set, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        let fd = libc::signalfd(-1, &set, libc::SFD_CLOEXEC | libc::SFD_NONBLOCK);
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        OwnedFd::from_raw_fd(fd)
    };
    handle.insert_source(
        Generic::new(fd, Interest::READ, Mode::Level),
        |_, _, state| {
            info!("asked to stop");
            state.signal.stop();
            Ok(PostAction::Remove)
        },
    )?;
    Ok(())
}

/// Reloads the config when it is saved. Watches directories, because editors
/// replace the file, and the target too if the file is a link (dotfiles).
pub fn config(handle: &LoopHandle<'static, Aerolith>, path: &Path) {
    // SAFETY: as above.
    let fd = unsafe {
        let fd = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
        if fd < 0 {
            return warn!(
                "the config file is not watched: {}",
                std::io::Error::last_os_error()
            );
        }
        OwnedFd::from_raw_fd(fd)
    };
    let mut names: Vec<OsString> = Vec::new();
    for file in [Some(path.to_path_buf()), path.canonicalize().ok()]
        .into_iter()
        .flatten()
    {
        let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
            continue;
        };
        let Ok(dir) = CString::new(dir.as_os_str().as_bytes()) else {
            continue;
        };
        // SAFETY: both arguments are valid for the call.
        let watched = unsafe {
            libc::inotify_add_watch(
                fd.as_raw_fd(),
                dir.as_ptr(),
                libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO,
            )
        };
        if watched < 0 {
            warn!(
                "{dir:?} is not watched, so changes there need a restart: {}",
                std::io::Error::last_os_error()
            );
        }
        names.push(name.to_os_string());
    }
    let source = Generic::new(fd, Interest::READ, Mode::Level);
    let inserted = handle.insert_source(source, move |_, fd, state| {
        let mut buffer = [0u8; 4096];
        let mut ours = false;
        loop {
            // SAFETY: the kernel writes at most `buffer.len()` bytes.
            let n = unsafe { libc::read(fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) };
            if n <= 0 {
                break;
            }
            ours |= names_in(&buffer[..n as usize]).any(|n| names.iter().any(|own| own == n));
        }
        if ours && !std::mem::replace(&mut state.reload_waits, true) {
            // One save is often several events.
            let _ = state.handle.insert_source(
                Timer::from_duration(Duration::from_millis(60)),
                |_, _, state| {
                    state.reload_waits = false;
                    state.reload_config();
                    TimeoutAction::Drop
                },
            );
        }
        Ok(PostAction::Continue)
    });
    if let Err(err) = inserted {
        warn!("the config file is not watched: {err}");
    }
}

fn names_in(events: &[u8]) -> impl Iterator<Item = &OsStr> {
    const HEAD: usize = size_of::<libc::inotify_event>();
    let mut rest = events;
    std::iter::from_fn(move || {
        if rest.len() < HEAD {
            return None;
        }
        let len = u32::from_ne_bytes(rest[HEAD - 4..HEAD].try_into().ok()?) as usize;
        let name = rest.get(HEAD..HEAD + len)?;
        rest = &rest[HEAD + len..];
        let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
        Some(OsStr::from_bytes(&name[..end]))
    })
}
