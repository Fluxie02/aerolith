//! `cargo run --release --example bench`: paint times against the limits.

mod common;

use aerolith_shell::{Job, Key, Model, Painter, Surface, Ui};
use aerolith_types::Panel;
use std::sync::Arc;
use std::time::Instant;

const SIZE: (i32, i32) = (2560, 1440);
const SCALE: f64 = 1.5;

fn job(ui: &Ui, surface: Surface) -> Job {
    let r = ui.placement(surface, SIZE).expect("surface is shown");
    Job {
        surface,
        output: "DP-1".into(),
        size: (r.w, r.h),
        scale: SCALE,
        oled: false,
        model: ui.model.clone(),
        panel: ui.view(),
    }
}

fn report(name: &str, mut ms: Vec<f64>, limit: f64) {
    ms.sort_by(f64::total_cmp);
    let median = ms[ms.len() / 2];
    let worst = ms[ms.len() - 1];
    let verdict = if limit == 0.0 {
        String::new()
    } else if median <= limit {
        format!("limit {limit} ms: ok")
    } else {
        format!("limit {limit} ms: OVER")
    };
    println!("{name:<44} median {median:7.3} ms   worst {worst:7.3} ms   {verdict}");
}

fn time(mut f: impl FnMut()) -> f64 {
    let start = Instant::now();
    f();
    start.elapsed().as_secs_f64() * 1000.0
}

fn tick(model: &mut Model, i: u32) {
    model.time.minute = i % 60;
    let mut windows = (*model.windows).clone();
    windows[0].title = format!("pilot@aerolith: build step {i}");
    model.windows = Arc::new(windows);
}

fn main() {
    let dir = std::env::temp_dir().join("aerolith-bench");
    let mut painter = Painter::new();
    let mut ui = Ui::new(common::model(&dir, "limb", SIZE, SCALE), None);

    for (name, surface, limit) in [
        ("bar 3840 wide", Surface::Bar, 2.0),
        ("notices", Surface::Notices, 2.0),
        ("ground 3840x2160", Surface::Ground, 40.0),
    ] {
        let mut first = Vec::new();
        for _ in 0..10 {
            painter.forget(surface, "DP-1");
            let j = job(&ui, surface);
            first.push(time(|| drop(painter.paint(&j))));
        }
        report(&format!("{name}: whole"), first, limit);
        let mut same = Vec::new();
        for _ in 0..20 {
            let j = job(&ui, surface);
            same.push(time(|| drop(painter.paint(&j))));
        }
        report(&format!("{name}: nothing changed"), same, limit);
        let mut changed = Vec::new();
        for i in 0..20 {
            tick(&mut ui.model, i);
            if surface == Surface::Notices {
                ui.model.notices[0].summary = format!("Message {i}");
            }
            let j = job(&ui, surface);
            changed.push(time(|| drop(painter.paint(&j))));
        }
        report(&format!("{name}: small change"), changed, limit);
    }

    // Launcher: key press to pixels.
    let mut keys = Vec::new();
    for round in 0..5 {
        ui.open(Panel::Launcher);
        drop(painter.paint(&job(&ui, Surface::Panel)));
        for c in ["f", "i", "r", "e", "f", "o", "x"] {
            let ms = time(|| {
                ui.key(Key::Text(c.into()));
                let j = job(&ui, Surface::Panel);
                drop(painter.paint(&j));
            });
            if round > 0 {
                keys.push(ms);
            }
        }
        ui.key(Key::Escape);
        ui.close();
    }
    report("launcher: key press to pixels", keys, 6.0);

    let mut open = Vec::new();
    for panel in [
        Panel::Launcher,
        Panel::Overview,
        Panel::System,
        Panel::Controls,
        Panel::Settings,
        Panel::Help,
    ] {
        painter.forget(Surface::Panel, "DP-1");
        open.push(time(|| {
            ui.open(panel);
            let j = job(&ui, Surface::Panel);
            drop(painter.paint(&j));
        }));
    }
    report("panels: first picture", open, 0.0);
}
