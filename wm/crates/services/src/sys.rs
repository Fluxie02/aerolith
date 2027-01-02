//! Small Linux helpers: a mailbox that can be waited on with `poll`, and
//! inotify.

use aerolith_types::ServiceCommand;
use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn owned(fd: RawFd) -> io::Result<OwnedFd> {
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: the descriptor was just returned to us and has no other owner.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }
}

fn event_fd() -> Option<OwnedFd> {
    // SAFETY: plain syscall without pointers.
    owned(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) }).ok()
}

pub(crate) enum Input {
    Command(ServiceCommand),
    Stop,
}

/// Sending side, held by `Services`.
pub(crate) struct Mailbox {
    tx: mpsc::Sender<Input>,
    wake: Arc<Option<OwnedFd>>,
}

impl Mailbox {
    fn post(&self, input: Input) {
        let _ = self.tx.send(input);
        if let Some(fd) = self.wake.as_ref() {
            let one = 1u64.to_ne_bytes();
            // SAFETY: writes 8 bytes from a live buffer to a non-blocking eventfd.
            unsafe { libc::write(fd.as_raw_fd(), one.as_ptr().cast(), one.len()) };
        }
    }
    pub(crate) fn send(&self, command: ServiceCommand) {
        self.post(Input::Command(command));
    }
    pub(crate) fn stop(&self) {
        self.post(Input::Stop);
    }
}

/// Receiving side, owned by one service thread.
pub(crate) struct Inbox {
    pub(crate) rx: mpsc::Receiver<Input>,
    wake: Arc<Option<OwnedFd>>,
}

impl Inbox {
    /// Readable when something was posted; -1 (ignored by poll) if unavailable.
    pub(crate) fn fd(&self) -> RawFd {
        self.wake.as_ref().as_ref().map_or(-1, |f| f.as_raw_fd())
    }
    /// Reset the wake-up; call before draining `rx`.
    pub(crate) fn clear(&self) {
        drain(self.fd());
    }
}

pub(crate) fn mailbox() -> (Mailbox, Inbox) {
    let (tx, rx) = mpsc::channel();
    let wake = Arc::new(event_fd());
    (
        Mailbox {
            tx,
            wake: wake.clone(),
        },
        Inbox { rx, wake },
    )
}

/// Read a non-blocking descriptor until empty, discarding the data.
pub(crate) fn drain(fd: RawFd) {
    let mut buf = [0u8; 4096];
    // SAFETY: reads into a live buffer of the given length.
    while fd >= 0 && unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
}

/// Wait until one of the descriptors is readable. Returns a flag per
/// descriptor; negative descriptors are ignored. `None` waits forever.
pub(crate) fn poll(fds: &[RawFd], timeout: Option<Duration>) -> Vec<bool> {
    let mut set: Vec<libc::pollfd> = fds
        .iter()
        .map(|&fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    let ms = timeout.map_or(-1, |t| t.as_millis().min(i32::MAX as u128) as i32);
    // SAFETY: `set` is a valid array of `set.len()` pollfd structures.
    let ready = unsafe { libc::poll(set.as_mut_ptr(), set.len() as libc::nfds_t, ms) };
    set.iter().map(|p| ready > 0 && p.revents != 0).collect()
}

pub(crate) struct Inotify(OwnedFd);

pub(crate) struct InotifyEvent {
    pub(crate) watch: i32,
    pub(crate) name: Vec<u8>,
}

impl Inotify {
    pub(crate) fn new() -> io::Result<Inotify> {
        // SAFETY: plain syscall without pointers.
        owned(unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) }).map(Inotify)
    }
    pub(crate) fn watch(&self, path: &Path, mask: u32) -> Option<i32> {
        let path = CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: `path` is a NUL-terminated string that outlives the call.
        let wd = unsafe { libc::inotify_add_watch(self.0.as_raw_fd(), path.as_ptr(), mask) };
        (wd >= 0).then_some(wd)
    }
    pub(crate) fn fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
    /// Read all pending events.
    pub(crate) fn read(&self) -> Vec<InotifyEvent> {
        const HEADER: usize = std::mem::size_of::<libc::inotify_event>();
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            // SAFETY: reads into a live buffer of the given length.
            let n = unsafe { libc::read(self.fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                return out;
            }
            let mut at = 0;
            while at + HEADER <= n as usize {
                // Layout: i32 wd, u32 mask, u32 cookie, u32 len, name[len].
                let word = |o: usize| {
                    let mut w = [0u8; 4];
                    w.copy_from_slice(&buf[at + o..at + o + 4]);
                    w
                };
                let len = u32::from_ne_bytes(word(12)) as usize;
                let end = (at + HEADER + len).min(n as usize);
                let name = buf[at + HEADER..end]
                    .split(|&b| b == 0)
                    .next()
                    .unwrap_or_default()
                    .to_vec();
                out.push(InotifyEvent {
                    watch: i32::from_ne_bytes(word(0)),
                    name,
                });
                at += HEADER + len;
            }
        }
    }
}

/// Kernel uevent socket, or `None` where it is not permitted.
pub(crate) fn uevent_socket() -> Option<OwnedFd> {
    // SAFETY: plain syscall without pointers.
    let fd = owned(unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            libc::NETLINK_KOBJECT_UEVENT,
        )
    })
    .ok()?;
    // SAFETY: sockaddr_nl is plain data for which all zeroes is valid.
    let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
    addr.nl_groups = 1; // kernel events
    // SAFETY: `addr` is a valid sockaddr_nl of the stated size.
    let bound = unsafe {
        libc::bind(
            fd.as_raw_fd(),
            (&raw const addr).cast(),
            std::mem::size_of_val(&addr) as libc::socklen_t,
        )
    };
    (bound == 0).then_some(fd)
}

/// Read pending uevents; true if one belongs to `subsystem`.
pub(crate) fn uevents_mention(fd: RawFd, subsystem: &str) -> bool {
    let want = format!("SUBSYSTEM={subsystem}");
    let mut buf = [0u8; 8192];
    let mut hit = false;
    loop {
        // SAFETY: reads into a live buffer of the given length.
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            return hit;
        }
        hit |= buf[..n as usize]
            .split(|&b| b == 0)
            .any(|f| f == want.as_bytes());
    }
}
