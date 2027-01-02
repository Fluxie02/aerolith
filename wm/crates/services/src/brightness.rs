//! Built-in display backlight. Changes are noticed through kernel uevents and
//! inotify; setting goes through logind.

use crate::sys::{self, Inbox, Inotify, Input};
use crate::{Changed, Sink};
use aerolith_types::{ServiceCommand, ServiceEvent};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

pub(crate) struct Device {
    name: String,
    dir: PathBuf,
    max: u64,
}

fn number(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Firmware before platform before raw; among equals the finest control.
pub(crate) fn pick(sysfs: &Path) -> Option<Device> {
    let entries = std::fs::read_dir(sysfs.join("class/backlight")).ok()?;
    entries
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let name = e.file_name().into_string().ok()?;
            let max = number(&dir.join("max_brightness")).filter(|&m| m > 0)?;
            let kind = std::fs::read_to_string(dir.join("type")).unwrap_or_default();
            let rank = match kind.trim() {
                "firmware" => 3,
                "platform" => 2,
                "raw" => 1,
                _ => 0,
            };
            Some((rank, max, Device { name, dir, max }))
        })
        .max_by_key(|(rank, max, _)| (*rank, *max))
        .map(|(_, _, d)| d)
}

impl Device {
    fn raw(&self) -> Option<u64> {
        number(&self.dir.join("brightness"))
    }
    fn percent(&self) -> Option<u32> {
        Some(percent_of(self.raw()?, self.max))
    }
}

fn percent_of(raw: u64, max: u64) -> u32 {
    (raw.min(max) as f64 * 100.0 / max as f64).round() as u32
}

/// Never 0: on many panels that turns the backlight off.
fn raw_for(percent: u32, max: u64) -> u64 {
    let p = f64::from(percent.clamp(1, 100));
    ((p * max as f64 / 100.0).round() as u64).max(1)
}

/// The new raw value for a relative step, aligned so that repeated presses
/// land on 5, 10, 15 and always moving at least one hardware level.
fn step(raw: u64, max: u64, delta: i32) -> u64 {
    if delta == 0 {
        return raw;
    }
    let current = i64::from(percent_of(raw, max));
    let size = i64::from(delta.unsigned_abs().clamp(1, 100));
    let next = if delta > 0 {
        (current / size) * size + size
    } else {
        ((current + size - 1) / size) * size - size
    };
    let target = raw_for(next.clamp(1, 100) as u32, max);
    if delta > 0 {
        target.max(raw + 1).min(max)
    } else {
        target.min(raw.saturating_sub(1)).max(raw_for(1, max))
    }
}

fn set(
    device: &Device,
    value: u64,
    fake: bool,
    conn: &mut Option<zbus::blocking::Connection>,
) -> Result<(), String> {
    if fake {
        return std::fs::write(device.dir.join("brightness"), format!("{value}\n"))
            .map_err(|e| e.to_string());
    }
    if conn.is_none() {
        let built = zbus::blocking::connection::Builder::system()
            .map(|b| b.method_timeout(std::time::Duration::from_secs(3)))
            .and_then(|b| b.build());
        *conn = Some(built.map_err(|e| e.to_string())?);
    }
    let Some(conn) = conn else {
        return Err("no system bus".into());
    };
    conn.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1/session/auto",
        Some("org.freedesktop.login1.Session"),
        "SetBrightness",
        &(
            "backlight",
            device.name.as_str(),
            value.min(u64::from(u32::MAX)) as u32,
        ),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

pub(crate) fn run(sysfs: PathBuf, fake: bool, inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let mut conn = None;
    let uevents = (!fake).then(sys::uevent_socket).flatten();
    let uevent_fd = uevents.as_ref().map_or(-1, |f| f.as_raw_fd());
    let inotify = Inotify::new().ok();
    let inotify_fd = inotify.as_ref().map_or(-1, Inotify::fd);
    let mut device = pick(&sysfs);
    let watch = |device: &Option<Device>| {
        if let (Some(inotify), Some(d)) = (&inotify, device) {
            inotify.watch(
                &d.dir.join("brightness"),
                libc::IN_MODIFY | libc::IN_CLOSE_WRITE,
            );
        }
    };
    watch(&device);
    loop {
        let value = device.as_ref().and_then(Device::percent);
        state.send(&sink, value, ServiceEvent::Brightness);
        let ready = sys::poll(&[inbox.fd(), uevent_fd, inotify_fd], None);
        if ready[1] && sys::uevents_mention(uevent_fd, "backlight") {
            // A backlight may have appeared or gone.
            device = pick(&sysfs);
            watch(&device);
        }
        if let Some(inotify) = inotify.as_ref().filter(|_| ready[2]) {
            inotify.read();
        }
        inbox.clear();
        while let Ok(input) = inbox.rx.try_recv() {
            let command = match input {
                Input::Stop => return,
                Input::Command(command) => command,
            };
            let target = device.as_ref().and_then(|d| {
                let target = match command {
                    ServiceCommand::AdjustBrightness(delta) => step(d.raw()?, d.max, delta),
                    ServiceCommand::SetBrightness(p) => raw_for(p, d.max),
                    _ => return None,
                };
                Some((d, target))
            });
            let Some((d, target)) = target else {
                sink.failed("This screen's brightness cannot be changed from here.");
                continue;
            };
            if let Err(error) = set(d, target, fake, &mut conn) {
                tracing::warn!(%error, "cannot set brightness");
                sink.failed("Could not change the screen brightness.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_reaches_zero_and_steps_align() {
        assert_eq!(raw_for(0, 1000), 10);
        assert_eq!(raw_for(1, 7), 1);
        assert_eq!(step(120, 1000, 5), 150);
        assert_eq!(step(150, 1000, -5), 100);
        assert_eq!(step(10, 1000, -5), 10, "1 % is the floor");
        // Coarse hardware still moves.
        assert_eq!(step(3, 7, 5), 4);
        assert_eq!(step(3, 7, -5), 2);
        assert_eq!(step(1, 7, -5), 1);
    }

    #[test]
    fn prefers_firmware_then_platform_then_raw() {
        let tmp = crate::tests::TempDir::new("backlight");
        for (name, kind, max) in [
            ("raw0", "raw", "9000"),
            ("acpi0", "firmware", "10"),
            ("p0", "platform", "500"),
        ] {
            let dir = tmp.path().join("class/backlight").join(name);
            crate::tests::write(&dir.join("type"), kind);
            crate::tests::write(&dir.join("max_brightness"), max);
            crate::tests::write(&dir.join("brightness"), "5");
        }
        let device = pick(tmp.path()).expect("a device");
        assert_eq!(device.name, "acpi0");
        assert_eq!(device.percent(), Some(50));
    }
}
