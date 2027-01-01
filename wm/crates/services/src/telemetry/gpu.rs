//! GPU load and temperature: amdgpu and Intel through sysfs, NVIDIA through
//! libnvidia-ml when the machine has one.

use super::{millidegrees, read};
use libloading::Library;
use std::ffi::{c_int, c_uint, c_void};
use std::path::{Path, PathBuf};
use std::time::Instant;

enum Source {
    /// amdgpu reports load directly.
    Busy(PathBuf),
    /// Intel: load is the time not spent idle (milliseconds counter).
    Idle {
        file: PathBuf,
        last: Option<(Instant, u64)>,
    },
    Nvidia(Nvml),
    None,
}

pub(super) struct Gpu {
    source: Source,
    temp: Option<PathBuf>,
    /// Set for NVIDIA: a suspended card is left asleep.
    power_state: Option<PathBuf>,
}

fn hwmon_temp(device: &Path) -> Option<PathBuf> {
    std::fs::read_dir(device.join("hwmon"))
        .ok()?
        .flatten()
        .map(|e| e.path().join("temp1_input"))
        .find(|p| p.exists())
}

impl Gpu {
    pub(super) fn new(sysfs: &Path) -> Gpu {
        let mut cards: Vec<PathBuf> = std::fs::read_dir(sysfs.join("class/drm"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .and_then(|n| n.strip_prefix("card"))
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            })
            .map(|e| e.path())
            .collect();
        cards.sort();
        // A discrete card is the one worth showing: NVIDIA, then AMD, then Intel.
        let vendor = |want: &str| {
            cards
                .iter()
                .find(|c| read(c.join("device/vendor")).trim() == want)
        };
        if let Some(card) = vendor("0x10de") {
            let device = card.join("device");
            return Gpu {
                source: Nvml::load().map_or(Source::None, Source::Nvidia),
                temp: hwmon_temp(&device),
                power_state: Some(device.join("power/runtime_status")),
            };
        }
        if let Some(card) = vendor("0x1002") {
            let device = card.join("device");
            return Gpu {
                source: Source::Busy(device.join("gpu_busy_percent")),
                temp: hwmon_temp(&device),
                power_state: None,
            };
        }
        if let Some(card) = vendor("0x8086") {
            let file = [
                "gt/gt0/rc6_residency_ms",
                "device/tile0/gt0/gtidle/idle_residency_ms",
            ]
            .iter()
            .map(|p| card.join(p))
            .find(|p| p.exists());
            return Gpu {
                source: file.map_or(Source::None, |file| Source::Idle { file, last: None }),
                temp: hwmon_temp(&card.join("device")),
                power_state: None,
            };
        }
        Gpu {
            source: Source::None,
            temp: None,
            power_state: None,
        }
    }

    /// Load in percent and temperature in Celsius.
    pub(super) fn sample(&mut self) -> (Option<f32>, Option<f32>) {
        if self
            .power_state
            .as_ref()
            .is_some_and(|p| read(p).trim() == "suspended")
        {
            return (None, None);
        }
        let temp = self.temp.as_deref().and_then(millidegrees);
        match &mut self.source {
            Source::Busy(file) => (read(file).trim().parse().ok(), temp),
            Source::Idle { file, last } => {
                let now = read(&*file)
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .map(|v| (Instant::now(), v));
                let load = last.zip(now).map(|((t0, idle0), (t1, idle1))| {
                    let elapsed = t1.duration_since(t0).as_secs_f32() * 1000.0;
                    let idle = idle1.saturating_sub(idle0) as f32;
                    (100.0 - idle * 100.0 / elapsed.max(1.0)).clamp(0.0, 100.0)
                });
                *last = now;
                (load, temp)
            }
            Source::Nvidia(nvml) => {
                let (load, t) = nvml.sample();
                (load, t.or(temp))
            }
            Source::None => (None, temp),
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: c_uint,
    memory: c_uint,
}

type Device = *mut c_void;

/// The first NVIDIA GPU, shut down again on drop.
struct Nvml {
    device: Device,
    utilization: unsafe extern "C" fn(Device, *mut Utilization) -> c_int,
    temperature: unsafe extern "C" fn(Device, c_int, *mut c_uint) -> c_int,
    shutdown: unsafe extern "C" fn() -> c_int,
    // Keeps the function pointers above valid; dropped last.
    _library: Library,
}

impl Nvml {
    fn load() -> Option<Nvml> {
        // SAFETY: the NVIDIA management library has no load-time preconditions,
        // and the signatures below are those of nvml.h.
        unsafe {
            let library = Library::new("libnvidia-ml.so.1").ok()?;
            let init: unsafe extern "C" fn() -> c_int = *library.get(b"nvmlInit_v2\0").ok()?;
            let handle: unsafe extern "C" fn(c_uint, *mut Device) -> c_int =
                *library.get(b"nvmlDeviceGetHandleByIndex_v2\0").ok()?;
            let utilization = *library.get(b"nvmlDeviceGetUtilizationRates\0").ok()?;
            let temperature = *library.get(b"nvmlDeviceGetTemperature\0").ok()?;
            let shutdown: unsafe extern "C" fn() -> c_int = *library.get(b"nvmlShutdown\0").ok()?;
            if init() != 0 {
                return None;
            }
            let mut device = std::ptr::null_mut();
            if handle(0, &mut device) != 0 {
                shutdown();
                return None;
            }
            Some(Nvml {
                device,
                utilization,
                temperature,
                shutdown,
                _library: library,
            })
        }
    }

    fn sample(&self) -> (Option<f32>, Option<f32>) {
        let mut load = Utilization::default();
        let mut temp = 0;
        // SAFETY: the device handle is valid until shutdown and both out
        // pointers refer to live values of the expected types.
        unsafe {
            let load = ((self.utilization)(self.device, &mut load) == 0).then_some(load.gpu as f32);
            // Sensor 0 is the GPU die.
            let temp = ((self.temperature)(self.device, 0, &mut temp) == 0).then_some(temp as f32);
            (load, temp)
        }
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: balances the successful nvmlInit_v2 in `load`.
        unsafe { (self.shutdown)() };
    }
}
