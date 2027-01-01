//! The lock. Rules: a locked session shows nothing but the lock, takes no
//! action but the ones marked for it, and only a correct password or a lock
//! client that unlocks properly ends it. A crash of the lock client leaves the
//! session locked with the built-in screen.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::time::Duration;

use aerolith_shell::{Key, LockModel};
use aerolith_types::ServiceCommand;
use smithay::reexports::calloop::channel;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::session_lock::SessionLocker;
use tracing::{info, warn};

use crate::shell_host::Dirty;
use crate::state::Aerolith;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Kind {
    #[default]
    Open,
    Builtin,
    /// ext-session-lock.
    Client,
}

/// Wiped when dropped.
#[derive(Default)]
struct Secret(Vec<u8>);
impl Secret {
    fn wipe(&mut self) {
        for b in &mut self.0 {
            // SAFETY: a valid reference; volatile so that it is not optimised away.
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        self.0.clear();
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[derive(Default)]
pub struct Lock {
    kind: Kind,
    /// Told once every output shows a locked frame.
    confirm: Option<SessionLocker>,
    /// The lock object of the lock client, to notice when it is gone.
    client: Option<ExtSessionLockV1>,
    /// logind waits for us before it suspends.
    sleep_waits: bool,
    password: Secret,
    checking: bool,
}

/// Longest password PAM accepts.
const MAX_PASSWORD: usize = 511;

impl Lock {
    pub fn is_locked(&self) -> bool {
        self.kind != Kind::Open
    }
    pub fn is_builtin(&self) -> bool {
        self.kind == Kind::Builtin
    }
}

impl Aerolith {
    pub fn lock_session(&mut self) {
        if !self.lock.is_locked() {
            self.engage(Kind::Builtin);
        }
    }

    fn engage(&mut self, kind: Kind) {
        info!(?kind, "locking");
        self.close_panel();
        self.lock.kind = kind;
        self.lock.password.wipe();
        self.lock.password.0.reserve_exact(MAX_PASSWORD + 8);
        let caps_lock = self.shell.ui.model.lock.caps_lock;
        self.shell.ui.model.lock = LockModel {
            user: user_name(),
            caps_lock,
            ..Default::default()
        };
        self.drag = None;
        self.region = None;
        self.dnd_icon = None;
        if let Some((_, mut grab)) = self.popup_grab.take() {
            grab.ungrab(smithay::desktop::PopupUngrabStrategy::All);
        }
        let (keyboard, pointer) = (self.keyboard.clone(), self.pointer.clone());
        let serial = SERIAL_COUNTER.next_serial();
        keyboard.unset_grab(self);
        pointer.unset_grab(self, serial, smithay::backend::input::InputTime::now());
        self.input.release_binds();
        for o in &mut self.outputs {
            o.locked_frame = false;
        }
        self.update_focus();
        self.refresh_pointer();
        self.shell_dirty_all();
        self.queue_redraw_all();
        self.check_locked_frames();
    }

    fn open_lock(&mut self) {
        info!("unlocked");
        self.lock = Lock::default();
        for o in &mut self.outputs {
            o.lock_surface = None;
        }
        self.shell.ui.model.lock = LockModel {
            caps_lock: self.shell.ui.model.lock.caps_lock,
            ..Default::default()
        };
        self.update_focus();
        self.refresh_pointer();
        self.shell_dirty_all();
        self.queue_redraw_all();
    }

    pub fn lock_by_client(&mut self, confirmation: SessionLocker) {
        if self.lock.kind == Kind::Client {
            return; // Dropping the confirmation refuses the second locker.
        }
        // Taking over from the built-in screen would let any program unlock it.
        if self.lock.kind == Kind::Builtin {
            return;
        }
        self.engage(Kind::Client);
        self.lock.client = Some(confirmation.ext_session_lock().clone());
        self.lock.confirm = Some(confirmation);
        self.check_locked_frames();
    }

    pub fn unlocked_by_client(&mut self) {
        if self.lock.kind == Kind::Client {
            self.open_lock();
        }
    }

    pub fn lock_client_gone(&mut self) {
        if self.lock.kind == Kind::Client {
            warn!("the lock program is gone; the built-in lock screen takes over");
            self.lock.client = None;
            self.lock.confirm = None;
            for o in &mut self.outputs {
                o.lock_surface = None;
            }
            self.engage(Kind::Builtin);
        }
    }

    /// Smithay does not report a lock client that dies after its lock was
    /// confirmed. Without this check nobody could unlock the session any more.
    pub fn check_lock_client(&mut self) {
        if self.lock.client.as_ref().is_some_and(|l| !l.is_alive()) {
            self.lock_client_gone();
        }
    }

    pub fn configure_lock_surfaces(&mut self) {
        for o in &self.outputs {
            if let Some(surface) = &o.lock_surface {
                let size = o.logical_size();
                surface
                    .with_pending_state(|s| s.size = Some((size.w as u32, size.h as u32).into()));
                surface.send_configure();
            }
        }
    }

    /// Called whenever an output may have shown its first locked frame, or
    /// no longer has to.
    pub fn check_locked_frames(&mut self) {
        if !self.lock.is_locked() || (self.lock.confirm.is_none() && !self.lock.sleep_waits) {
            return;
        }
        // Dark displays and a session on another VT show nothing to hide.
        let hidden = self.idle.displays_off || !self.backend.is_active();
        if hidden || self.outputs.iter().all(|o| o.locked_frame) {
            if let Some(confirm) = self.lock.confirm.take() {
                confirm.lock();
            }
            if std::mem::take(&mut self.lock.sleep_waits) {
                self.services.send(ServiceCommand::LockReady);
            }
        }
    }

    pub fn before_sleep(&mut self) {
        if self.config.idle.lock_before_sleep {
            self.lock.sleep_waits = true;
            if !self.lock.is_locked() {
                self.engage(Kind::Builtin);
                self.lock.sleep_waits = true;
            }
            self.check_locked_frames();
        } else {
            self.services.send(ServiceCommand::LockReady);
        }
    }

    pub fn after_sleep(&mut self) {
        self.lock.sleep_waits = false;
        self.repaint_shell();
        self.activity();
        self.clock_tick();
        self.queue_redraw_all();
    }

    // ---- password ----------------------------------------------------------------

    pub fn lock_key(&mut self, key: Key) {
        if self.lock.checking || !self.lock.is_builtin() {
            return;
        }
        let password = &mut self.lock.password;
        match key {
            Key::Text(text) => {
                if password.0.len() + text.len() <= MAX_PASSWORD {
                    password.0.extend_from_slice(text.as_bytes());
                }
            }
            Key::Backspace => {
                while let Some(byte) = password.0.pop() {
                    if byte & 0xC0 != 0x80 {
                        break; // The first byte of a character.
                    }
                }
            }
            Key::DeleteWord | Key::Escape | Key::Ctrl('u') => password.wipe(),
            Key::Enter if !password.0.is_empty() => return self.check_password(),
            _ => return,
        }
        let typed = String::from_utf8_lossy(&self.lock.password.0)
            .chars()
            .count();
        let model = &mut self.shell.ui.model.lock;
        model.typed = typed;
        if typed > 0 {
            model.message = None;
        }
        self.shell_dirty(Dirty::LOCK);
    }

    fn check_password(&mut self) {
        self.lock.checking = true;
        let model = &mut self.shell.ui.model.lock;
        model.checking = true;
        model.message = None;
        self.shell_dirty(Dirty::LOCK);
        let secret = std::mem::take(&mut self.lock.password);
        let (tx, rx) = channel::channel::<Result<(), String>>();
        let inserted = self
            .handle
            .insert_source(rx, |event, _, state| match event {
                channel::Event::Msg(result) => state.password_checked(result),
                // The thread died without an answer: that is a no.
                channel::Event::Closed => {
                    if state.lock.checking {
                        state.password_checked(Err("The password check failed. Try again.".into()));
                    }
                }
            });
        if inserted.is_err() {
            return self.password_checked(Err("The password check could not start.".into()));
        }
        // PAM waits on purpose after a wrong password, so not on this thread.
        let _ = std::thread::Builder::new()
            .name("password".into())
            .spawn(move || {
                let _ = tx.send(authenticate(&secret));
            });
    }

    fn password_checked(&mut self, result: Result<(), String>) {
        self.lock.checking = false;
        if !self.lock.is_builtin() {
            return;
        }
        match result {
            Ok(()) => self.open_lock(),
            Err(message) => {
                self.lock.password.wipe();
                self.lock.password.0.reserve_exact(MAX_PASSWORD + 8);
                let model = &mut self.shell.ui.model.lock;
                model.checking = false;
                model.typed = 0;
                model.message = Some(message);
                self.shell_dirty(Dirty::LOCK);
                let timer = Timer::from_duration(Duration::from_secs(8));
                let _ = self.handle.insert_source(timer, |_, _, state| {
                    if state.shell.ui.model.lock.message.take().is_some() {
                        state.shell_dirty(Dirty::LOCK);
                    }
                    TimeoutAction::Drop
                });
            }
        }
    }
}

// ---- PAM -----------------------------------------------------------------------

#[repr(C)]
struct PamMessage {
    style: c_int,
    msg: *const c_char,
}
#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    retcode: c_int,
}
#[repr(C)]
struct PamConv {
    conv: extern "C" fn(c_int, *mut *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int,
    data: *mut c_void,
}
const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_AUTH_ERR: c_int = 7;
const PAM_MAXTRIES: c_int = 11;
const PAM_CONV_ERR: c_int = 19;
const PAM_REINITIALIZE_CRED: c_int = 0x8;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const PamConv,
        pamh: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut c_void, status: c_int) -> c_int;
}

struct Conversation<'a> {
    password: &'a [u8],
    said: Vec<String>,
}

extern "C" fn converse(
    count: c_int,
    messages: *mut *const PamMessage,
    out: *mut *mut PamResponse,
    data: *mut c_void,
) -> c_int {
    if count <= 0 || count > 32 || messages.is_null() || out.is_null() || data.is_null() {
        return PAM_CONV_ERR;
    }
    // SAFETY: PAM passes `count` valid messages and takes ownership of the
    // malloc'ed answers; `data` is the `Conversation` given to `pam_start`,
    // which outlives the transaction.
    unsafe {
        let conversation = &mut *(data as *mut Conversation);
        let answers = libc::calloc(count as usize, size_of::<PamResponse>()) as *mut PamResponse;
        if answers.is_null() {
            return PAM_BUF_ERR;
        }
        for i in 0..count as usize {
            let message = &**messages.add(i);
            match message.style {
                PAM_PROMPT_ECHO_OFF => {
                    let n = conversation.password.len();
                    let copy = libc::calloc(n + 1, 1) as *mut u8;
                    if copy.is_null() {
                        return PAM_BUF_ERR;
                    }
                    std::ptr::copy_nonoverlapping(conversation.password.as_ptr(), copy, n);
                    (*answers.add(i)).resp = copy as *mut c_char;
                }
                PAM_ERROR_MSG | PAM_TEXT_INFO if !message.msg.is_null() => {
                    conversation
                        .said
                        .push(CStr::from_ptr(message.msg).to_string_lossy().into_owned());
                }
                _ => {}
            }
        }
        *out = answers;
    }
    PAM_SUCCESS
}

fn user_name() -> String {
    // SAFETY: `getpwuid` returns null or a valid entry; it is copied at once.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_name.is_null() {
            return String::new();
        }
        CStr::from_ptr((*entry).pw_name)
            .to_string_lossy()
            .into_owned()
    }
}

fn authenticate(secret: &Secret) -> Result<(), String> {
    // A missing service file means "other", which refuses everyone.
    let own = ["/etc/pam.d/aerolith", "/usr/lib/pam.d/aerolith"]
        .iter()
        .any(|p| std::path::Path::new(p).exists());
    let service = CString::new(if own { "aerolith" } else { "login" }).expect("no NUL");
    let user = CString::new(user_name()).map_err(|_| "Unknown user.".to_string())?;
    if secret.0.contains(&0) {
        return Err("Wrong password".into());
    }
    let mut conversation = Conversation {
        password: &secret.0,
        said: Vec::new(),
    };
    let conv = PamConv {
        conv: converse,
        data: (&raw mut conversation).cast(),
    };
    let mut pam: *mut c_void = std::ptr::null_mut();
    // SAFETY: all pointers live until `pam_end`, and the handle is only used
    // after `pam_start` succeeded.
    let code = unsafe {
        let code = pam_start(service.as_ptr(), user.as_ptr(), &conv, &mut pam);
        if code != PAM_SUCCESS {
            return Err("The system cannot check passwords right now.".into());
        }
        let code = pam_authenticate(pam, 0);
        if code == PAM_SUCCESS {
            // Renews Kerberos tickets and the like; its result does not matter here.
            pam_setcred(pam, PAM_REINITIALIZE_CRED);
        }
        pam_end(pam, code);
        code
    };
    match code {
        PAM_SUCCESS => Ok(()),
        PAM_AUTH_ERR | PAM_MAXTRIES => {
            // For example how long the account stays blocked.
            let said = conversation
                .said
                .iter()
                .map(|s| crate::state::clean(s))
                .find(|s| !s.is_empty());
            Err(said.unwrap_or_else(|| "Wrong password".into()))
        }
        other => {
            warn!(code = other, "PAM refused");
            Err(format!("The system refused the login (PAM error {other})."))
        }
    }
}
