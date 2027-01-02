//! Drawing of every surface, in logical coordinates.

mod bar;
mod engrave;
mod ground;
mod overlay;
mod overview;
mod panel;

use crate::canvas::{Canvas, Style};
use crate::launcher::app_for;
use crate::text::Face;
use crate::theme::{Palette, Rgba, Sizes};
use crate::{Job, LocalTime, Model, Surface, Target};
use aerolith_types::{Action, WindowInfo};

pub(crate) struct Ctx<'a> {
    pub job: &'a Job,
    pub m: &'a Model,
    pub p: &'a Palette,
    pub s: &'a Sizes,
}

impl<'a> Ctx<'a> {
    fn new(job: &'a Job, p: &'a Palette, s: &'a Sizes) -> Self {
        let m = &job.model;
        Self { job, m, p, s }
    }
}

/// The unchanging layer of the desktop, to be kept by the painter.
pub(crate) fn layer(c: &mut Canvas, job: &Job, size: (i32, i32), p: &Palette, s: &Sizes) {
    ground::layer(c, &Ctx::new(job, p, s), size.0 as f32, size.1 as f32);
}

/// Draws the job; true when the result covers the surface completely (the
/// desktop does together with its [`layer`]).
pub(crate) fn surface(c: &mut Canvas, job: &Job, size: (i32, i32), p: &Palette, s: &Sizes) -> bool {
    let cx = Ctx::new(job, p, s);
    let (w, h) = (size.0 as f32, size.1 as f32);
    match job.surface {
        Surface::Ground => ground::draw(c, &cx, w, h),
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

/// The name of the app a window belongs to, or its app id.
pub(crate) fn app_name<'a>(m: &'a Model, win: &'a WindowInfo) -> &'a str {
    app_for(&m.apps, &win.app_id).map_or(&win.app_id, |a| &a.name)
}

/// What a window is called in a list: its title, or its app id.
pub(crate) fn title(win: &WindowInfo) -> &str {
    if win.title.is_empty() {
        &win.app_id
    } else {
        &win.title
    }
}

pub(crate) fn mono(size: f32, color: Rgba) -> Style {
    Style::new(Face::Mono, size, color)
}

/// A short technical label in capitals.
pub(crate) fn caps(cx: &Ctx, color: Rgba) -> Style {
    mono(cx.s.xs, color).tracked(0.08)
}

pub(crate) fn body(cx: &Ctx, size: f32) -> Style {
    Style::new(Face::Sans, size, cx.p.text)
}

/// A filled rectangle with a hairline border.
pub(crate) fn plate(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, fill: Rgba, edge: Rgba) {
    c.fill(x, y, w, h, fill);
    c.frame(x, y, w, h, edge);
}

/// A hairline border, drawn twice as wide when `bold`.
pub(crate) fn border(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Rgba, bold: bool) {
    c.frame(x, y, w, h, color);
    if bold {
        c.frame(x + 1.0, y + 1.0, w - 2.0, h - 2.0, color);
    }
}

/// The two strokes of a close button.
pub(crate) fn cross(c: &mut Canvas, x: f32, y: f32, size: f32, color: Rgba) {
    c.line((x, y), (x + size, y + size), 1.5, color);
    c.line((x + size, y), (x, y + size), 1.5, color);
}

/// A square button with a centred label.
pub(crate) fn button(
    c: &mut Canvas,
    cx: &Ctx,
    (x, y, w, h): (f32, f32, f32, f32),
    label: &str,
    action: Action,
) {
    plate(c, x, y, w, h, cx.p.bg, cx.p.grid);
    c.text(
        x + w / 2.0,
        y + h / 2.0,
        w - 8.0,
        &label.to_uppercase(),
        mono(cx.s.xs, cx.p.text).center(),
    );
    c.hit(x, y, w, h, Target::Action(action));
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
        mono(size * 0.5, cx.p.dim).center(),
    );
}
