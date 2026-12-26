//! Drawing of every surface, in logical coordinates.

mod bar;
mod engrave;
mod ground;
mod overlay;
mod overview;
mod panel;

use crate::canvas::{Canvas, Style};
use crate::text::Face;
use crate::theme::{Palette, Rgba, Sizes};
use crate::{Job, LocalTime, Model, Surface, Target};
use aerolith_types::{Action, WindowInfo};
use std::sync::Arc;
use tiny_skia::Pixmap;

pub(crate) struct Ctx<'a> {
    pub job: &'a Job,
    pub m: &'a Model,
    pub p: &'a Palette,
    pub s: &'a Sizes,
}

/// The unchanging layer of the desktop, to be kept by the painter.
pub(crate) fn layer(c: &mut Canvas, job: &Job, size: (i32, i32), p: &Palette, s: &Sizes) {
    let cx = Ctx {
        job,
        m: &job.model,
        p,
        s,
    };
    ground::layer(c, &cx, size.0 as f32, size.1 as f32);
}

/// Draws the job; true when the result covers the surface completely. `layer`
/// is the picture from [`layer`], for the desktop.
pub(crate) fn surface(
    c: &mut Canvas,
    job: &Job,
    layer: Option<Arc<Pixmap>>,
    size: (i32, i32),
    p: &Palette,
    s: &Sizes,
) -> bool {
    let cx = Ctx {
        job,
        m: &job.model,
        p,
        s,
    };
    let (w, h) = (size.0 as f32, size.1 as f32);
    match job.surface {
        Surface::Ground => {
            let Some(layer) = layer else {
                return false;
            };
            ground::draw(c, &cx, layer, w, h);
        }
        Surface::Bar => bar::draw(c, &cx, w, h),
        Surface::Panel => {
            let Some(view) = &job.panel else {
                return false;
            };
            panel::draw(c, &cx, view, w, h);
        }
        Surface::Notices => overlay::notices(c, &cx, w, h),
        Surface::Osd => overlay::osd(c, &cx, w, h),
        Surface::Lock => overlay::lock(c, &cx, w, h),
    }
    matches!(job.surface, Surface::Ground | Surface::Bar | Surface::Lock)
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub(crate) fn date(t: &LocalTime, short: bool) -> String {
    let day = WEEKDAYS[(t.weekday % 7) as usize];
    let month = MONTHS[(t.month.clamp(1, 12) - 1) as usize];
    if short {
        format!("{} {} {}", &day[..3], t.day, &month[..3])
    } else {
        format!("{day}, {} {month}", t.day)
    }
}

pub(crate) fn clock(t: &LocalTime, h24: bool, seconds: bool) -> String {
    let (hour, suffix) = if h24 {
        (t.hour, "")
    } else {
        (
            (t.hour + 11) % 12 + 1,
            if t.hour < 12 { " AM" } else { " PM" },
        )
    };
    let secs = if seconds {
        format!(":{:02}", t.second)
    } else {
        String::new()
    };
    let pad = if h24 { 2 } else { 1 };
    format!("{hour:0pad$}:{:02}{secs}{suffix}", t.minute)
}

pub(crate) fn focused_window(m: &Model) -> Option<&WindowInfo> {
    m.windows.iter().find(|w| w.focused)
}

/// A short technical label in capitals.
pub(crate) fn caps(cx: &Ctx, color: Rgba) -> Style {
    Style::new(Face::Mono, cx.s.xs, color).tracked(0.08)
}

pub(crate) fn body(cx: &Ctx, size: f32) -> Style {
    Style::new(Face::Sans, size, cx.p.text)
}

/// A square button with a centred label.
#[allow(clippy::too_many_arguments)]
pub(crate) fn button(
    c: &mut Canvas,
    cx: &Ctx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    primary: bool,
    target: Option<Target>,
) {
    let (fill, ink, edge) = if primary {
        (cx.p.signal, cx.p.bg, cx.p.signal)
    } else {
        (cx.p.bg, cx.p.text, cx.p.grid)
    };
    c.fill(x, y, w, h, fill);
    c.frame(x, y, w, h, edge);
    c.text(
        x + w / 2.0,
        y + h / 2.0,
        w - 8.0,
        &label.to_uppercase(),
        Style::new(Face::Mono, cx.s.xs, ink).center(),
    );
    if let Some(t) = target {
        c.hit(x, y, w, h, t);
    }
}

pub(crate) fn action(a: Action) -> Option<Target> {
    Some(Target::Action(a))
}

/// Registration marks on the corners of the surface that has the attention.
pub(crate) fn corners(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
    let (len, t) = (14.0_f32.min(w / 3.0).min(h / 3.0), 2.0);
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let cx = x + dx * (w - len);
        let cy = y + dy * (h - t);
        c.fill(cx, cy, len, t, color);
        let vx = x + dx * (w - t);
        let vy = y + dy * (h - len);
        c.fill(vx, vy, t, len, color);
    }
}

/// An app icon, or a square with its first letter.
pub(crate) fn app_icon(
    c: &mut Canvas,
    cx: &Ctx,
    path: Option<&std::path::Path>,
    name: &str,
    x: f32,
    y: f32,
    size: f32,
) {
    if c.icon(path, x, y, size) {
        return;
    }
    c.frame(x, y, size, size, cx.p.grid);
    let letter: String = name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect())
        .unwrap_or_default();
    c.text(
        x + size / 2.0,
        y + size / 2.0,
        size,
        &letter,
        Style::new(Face::Mono, size * 0.5, cx.p.dim).center(),
    );
}
