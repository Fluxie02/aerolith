//! Prints every service event.
//!
//! `cargo run -p aerolith-services --example watch [idle-seconds]`
//! With a number, it also reports the context switches made while idle.

use aerolith_services::{Options, Services};
use aerolith_types::ServiceEvent;
use std::time::Duration;

/// Context switches of all threads of this process.
fn switches() -> u64 {
    let tasks = std::fs::read_dir("/proc/self/task")
        .into_iter()
        .flatten()
        .flatten();
    tasks
        .filter_map(|t| std::fs::read_to_string(t.path().join("status")).ok())
        .flat_map(|s| {
            s.lines()
                .filter(|l| l.contains("ctxt_switches"))
                .filter_map(|l| l.split_ascii_whitespace().nth(1)?.parse::<u64>().ok())
                .collect::<Vec<_>>()
        })
        .sum()
}

fn main() {
    let options = Options {
        notifications: true,
        ..Options::default()
    };
    let services = Services::start(options, |event| match event {
        ServiceEvent::Apps(apps) => println!("Apps({} entries)", apps.len()),
        other => println!("{other:?}"),
    });
    let Some(seconds) = std::env::args().nth(1).and_then(|s| s.parse::<u64>().ok()) else {
        loop {
            std::thread::park();
        }
    };
    std::thread::sleep(Duration::from_secs(2));
    let before = switches();
    std::thread::sleep(Duration::from_secs(seconds));
    // One switch of the count is this thread's own sleep.
    println!(
        "context switches in {seconds} s: {}",
        switches().saturating_sub(before)
    );
    drop(services);
}
