//! System load from /proc and /sys, sampled only while somebody looks.

mod gpu;

use crate::Sink;
use crate::sys::{self, Inbox, Input};
use aerolith_types::{Process, ServiceCommand, ServiceEvent, Telemetry, Watch};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FIRST: Duration = Duration::from_millis(250);
/// While only the bar or the desktop shows it: nobody is reading along.
const EVERY: Duration = Duration::from_secs(2);
const EVERY_IN_PANEL: Duration = Duration::from_secs(1);
const MAX_PROCESSES: usize = 40;

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Busy and total ticks of one `cpu` line.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Ticks {
    busy: u64,
    total: u64,
}

impl Ticks {
    fn percent_since(self, old: Ticks) -> f32 {
        let total = self.total.saturating_sub(old.total);
        if total == 0 {
            return 0.0;
        }
        (self.busy.saturating_sub(old.busy) as f32 * 100.0 / total as f32).min(100.0)
    }
}

/// The total line and one entry per core of /proc/stat.
pub(crate) fn parse_stat(text: &str) -> (Ticks, Vec<Ticks>) {
    let mut total = Ticks::default();
    let mut cores = Vec::new();
    for line in text.lines().filter(|l| l.starts_with("cpu")) {
        let mut fields = line.split_ascii_whitespace();
        let Some(label) = fields.next() else { continue };
        // user nice system idle iowait irq softirq steal; guest is in user.
        let v: Vec<u64> = fields.take(8).map(|f| f.parse().unwrap_or(0)).collect();
        let sum: u64 = v.iter().sum();
        let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
        let ticks = Ticks {
            busy: sum.saturating_sub(idle),
            total: sum,
        };
        if label == "cpu" {
            total = ticks;
        } else {
            cores.push(ticks);
        }
    }
    (total, cores)
}

/// Memory and swap: used and total, in KiB.
pub(crate) fn parse_meminfo(text: &str) -> (u64, u64, u64, u64) {
    let field = |name: &str| -> u64 {
        text.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
            .and_then(|v| v.split_ascii_whitespace().next()?.parse().ok())
            .unwrap_or(0)
    };
    let (total, swap) = (field("MemTotal"), field("SwapTotal"));
    (
        total.saturating_sub(field("MemAvailable")),
        total,
        swap.saturating_sub(field("SwapFree")),
        swap,
    )
}

/// Received and sent bytes over the interfaces accepted by `physical`.
pub(crate) fn parse_net_dev(text: &str, physical: impl Fn(&str) -> bool) -> (u64, u64) {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(':')?;
            let v: Vec<u64> = rest
                .split_ascii_whitespace()
                .map(|f| f.parse().unwrap_or(0))
                .collect();
            physical(name.trim()).then(|| {
                (
                    v.first().copied().unwrap_or(0),
                    v.get(8).copied().unwrap_or(0),
                )
            })
        })
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

/// Name, CPU ticks and resident pages from /proc/<pid>/stat.
pub(crate) fn parse_pid_stat(text: &str) -> Option<(&str, u64, u64)> {
    // The name is in parentheses and may itself contain them or spaces.
    let (head, tail) = text.rsplit_once(')')?;
    let name = head.split_once('(')?.1;
    let f: Vec<&str> = tail.split_ascii_whitespace().collect();
    let ticks = f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?;
    Some((name, ticks, f.get(21)?.parse().ok()?))
}

/// The CPU package sensor.
fn cpu_temp_path(sysfs: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(sysfs.join("class/hwmon")).ok()?;
    entries.flatten().find_map(|e| {
        let name = read(e.path().join("name"));
        matches!(name.trim(), "k10temp" | "coretemp" | "zenpower")
            .then(|| e.path().join("temp1_input"))
    })
}

fn millidegrees(path: &Path) -> Option<f32> {
    Some(read(path).trim().parse::<i64>().ok()? as f32 / 1000.0)
}

struct Sampler {
    sysfs: PathBuf,
    cpu_temp: Option<PathBuf>,
    gpu: gpu::Gpu,
    /// Shown until the next sample when the desktop comes into view.
    gpu_last: (Option<f32>, Option<f32>),
    at: Instant,
    total: Ticks,
    cores: Vec<Ticks>,
    net: (u64, u64),
    processes: HashMap<i32, u64>,
}

impl Sampler {
    fn new(sysfs: &Path) -> Sampler {
        let mut sampler = Sampler {
            sysfs: sysfs.to_path_buf(),
            cpu_temp: cpu_temp_path(sysfs),
            gpu: gpu::Gpu::new(sysfs),
            gpu_last: (None, None),
            at: Instant::now(),
            total: Ticks::default(),
            cores: Vec::new(),
            net: (0, 0),
            processes: HashMap::new(),
        };
        (sampler.total, sampler.cores) = parse_stat(&read("/proc/stat"));
        sampler.net = sampler.network();
        sampler.gpu_last = sampler.gpu.sample();
        sampler
    }

    fn network(&self) -> (u64, u64) {
        let net = self.sysfs.join("class/net");
        parse_net_dev(&read("/proc/net/dev"), |name| {
            net.join(name).join("device").exists()
        })
    }

    fn processes(&mut self, seconds: f32) -> Vec<Process> {
        // SAFETY: sysconf has no memory preconditions.
        let (hz, page) = unsafe {
            (
                libc::sysconf(libc::_SC_CLK_TCK),
                libc::sysconf(libc::_SC_PAGESIZE),
            )
        };
        let (hz, page_kib) = (hz.max(1) as f32, page.max(1024) as u64 / 1024);
        let mut seen = HashMap::new();
        let mut out = Vec::new();
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<i32>().ok())
            else {
                continue;
            };
            let text = read(entry.path().join("stat"));
            let Some((name, ticks, pages)) = parse_pid_stat(&text) else {
                continue;
            };
            seen.insert(pid, ticks);
            let used = self
                .processes
                .get(&pid)
                .map_or(0, |&old| ticks.saturating_sub(old));
            out.push(Process {
                pid,
                name: name.to_string(),
                // Percent of one core, as in top.
                cpu: used as f32 * 100.0 / (hz * seconds.max(0.001)),
                mem_kib: pages * page_kib,
            });
        }
        self.processes = seen;
        out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem_kib.cmp(&a.mem_kib)));
        out.truncate(MAX_PROCESSES);
        out
    }

    fn sample(&mut self, watch: Watch) -> Telemetry {
        let now = Instant::now();
        let seconds = now.duration_since(self.at).as_secs_f32().max(0.001);
        self.at = now;
        let (total, cores) = parse_stat(&read("/proc/stat"));
        let net = self.network();
        let rate = |new: u64, old: u64| (new.saturating_sub(old) as f32 / seconds) as u64;
        let (mem_used_kib, mem_total_kib, swap_used_kib, swap_total_kib) =
            parse_meminfo(&read("/proc/meminfo"));
        if watch >= Watch::Desktop {
            self.gpu_last = self.gpu.sample();
        }
        let (gpu_percent, gpu_temp_c) = self.gpu_last;
        let telemetry = Telemetry {
            cpu: total.percent_since(self.total),
            cores: cores
                .iter()
                .enumerate()
                .map(|(i, c)| c.percent_since(self.cores.get(i).copied().unwrap_or(*c)))
                .collect(),
            mem_used_kib,
            mem_total_kib,
            swap_used_kib,
            swap_total_kib,
            cpu_temp_c: self.cpu_temp.as_deref().and_then(millidegrees),
            gpu_percent,
            gpu_temp_c,
            net_down: rate(net.0, self.net.0),
            net_up: rate(net.1, self.net.1),
            processes: if watch == Watch::Panel {
                self.processes(seconds)
            } else {
                Vec::new()
            },
        };
        (self.total, self.cores, self.net) = (total, cores, net);
        telemetry
    }
}

pub(crate) fn run(sysfs: PathBuf, inbox: Inbox, sink: Sink) {
    let mut sampler: Option<Sampler> = None;
    let mut watch = Watch::Nothing;
    let mut next = Instant::now();
    loop {
        // Without a sampler this blocks until a command arrives.
        let input = if sampler.is_some() {
            let left = next.saturating_duration_since(Instant::now());
            match inbox.rx.recv_timeout(left) {
                Ok(input) => Some(input),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match inbox.rx.recv() {
                Ok(input) => Some(input),
                Err(_) => return,
            }
        };
        sys::drain(inbox.fd());
        match input {
            Some(Input::Stop) => return,
            Some(Input::Command(ServiceCommand::Telemetry(now))) => {
                let more = now > watch;
                watch = now;
                if watch == Watch::Nothing {
                    // Dropping also releases the NVIDIA library's GPU handle.
                    sampler = None;
                } else if more {
                    next = Instant::now() + FIRST;
                    let s = sampler.get_or_insert_with(|| Sampler::new(&sysfs));
                    if watch == Watch::Panel {
                        // Baseline for per-process CPU.
                        s.processes(1.0);
                    }
                }
            }
            Some(Input::Command(_)) => {}
            None => {
                if let Some(sampler) = &mut sampler {
                    sink.emit(ServiceEvent::Telemetry(sampler.sample(watch)));
                }
                let every = match watch {
                    Watch::Panel => EVERY_IN_PANEL,
                    _ => EVERY,
                };
                next = Instant::now() + every;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percent_from_two_samples() {
        let a = parse_stat("cpu 100 0 100 800 0 0 0 0 9 9\ncpu0 100 0 100 800 0 0 0 0\nintr 5\n");
        let b = parse_stat("cpu 150 0 150 900 0 0 0 0\ncpu0 100 0 100 900 0 0 0 0\n");
        assert_eq!(b.0.percent_since(a.0), 50.0);
        assert_eq!(b.1[0].percent_since(a.1[0]), 0.0);
        assert_eq!(a.0.percent_since(a.0), 0.0);
    }

    #[test]
    fn memory_and_network() {
        let m = "MemTotal: 1000 kB\nMemFree: 1 kB\nMemAvailable:  400 kB\nSwapTotal: 50 kB\nSwapFree: 20 kB\n";
        assert_eq!(parse_meminfo(m), (600, 1000, 30, 50));
        let n =
            "Inter-|\n face |bytes\n    lo: 9 0 0 0 0 0 0 0 9 0\n  eth0:100 1 0 0 0 0 0 0 200 2\n";
        assert_eq!(parse_net_dev(n, |i| i == "eth0"), (100, 200));
    }

    #[test]
    fn process_names_with_spaces_and_parentheses() {
        let line = "7 (a) b (c)) S 1 1 1 0 -1 0 0 0 0 0 11 4 0 0 20 0 1 0 100 5000 25 0\n";
        assert_eq!(parse_pid_stat(line), Some(("a) b (c)", 15, 25)));
        assert_eq!(parse_pid_stat("garbage"), None);
    }
}
