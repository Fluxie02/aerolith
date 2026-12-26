//! Where surfaces and their parts are. Shared by `Ui` and the painter so that
//! both agree without talking.

use crate::rows::Row;
use crate::theme::Sizes;
use aerolith_types::{Notification, Panel, Rect};

pub const MAX_NOTICES: usize = 4;

/// Height of a panel's title area.
pub fn header(s: &Sizes) -> f32 {
    (56.0 * s.factor).round()
}
/// Height of the line with key hints.
pub fn footer(s: &Sizes) -> f32 {
    (30.0 * s.factor).round()
}
/// Where the launcher's list starts: the header and the input field.
pub fn input_height(s: &Sizes) -> f32 {
    header(s) + (96.0 * s.factor).round()
}
/// The charts of the system monitor.
pub fn charts_height(s: &Sizes, panel_h: f32) -> f32 {
    (330.0 * s.factor).round().min(panel_h * 0.55)
}

/// Panel size and position on an output of `out` logical pixels.
pub fn panel_rect(
    panel: Panel,
    out: (i32, i32),
    bar: i32,
    bar_top: bool,
    s: &Sizes,
    rows: &[Row],
) -> Rect {
    let f = s.factor;
    let (ow, oh) = (out.0.max(1), out.1.max(1));
    let margin = 8;
    let avail_w = (ow - 2 * margin).max(1);
    let avail_h = (oh - bar - 2 * margin).max(1);
    let (w, h) = match panel {
        Panel::Launcher => {
            let list = 8.0 * (s.row as f32 * 1.65).round();
            (720.0 * f, input_height(s) + list + footer(s) + 20.0)
        }
        Panel::Overview => (ow as f32 * 0.92, avail_h as f32 * 0.92),
        Panel::System => (1200.0 * f, 820.0 * f),
        Panel::Controls => (460.0 * f, 760.0 * f),
        Panel::Notifications => (460.0 * f, 760.0 * f),
        Panel::Session => {
            let list: f32 = rows.iter().map(|r| r.height(s, false)).sum();
            (460.0 * f, header(s) + list + footer(s) + 8.0)
        }
        Panel::Settings => (760.0 * f, 800.0 * f),
        Panel::Help => (720.0 * f, 800.0 * f),
    };
    let w = (w.round() as i32).min(avail_w);
    let h = (h.round() as i32).min(avail_h);
    let top = if bar_top { bar } else { 0 };
    let free = oh - bar;
    let (x, y) = match panel {
        // Next to the bar items that open them.
        Panel::Controls | Panel::Notifications => (
            ow - w - margin,
            if bar_top {
                top + margin
            } else {
                free - h - margin
            },
        ),
        Panel::Launcher => (
            (ow - w) / 2,
            top + ((free - h) / 3).max(margin.min(free - h)),
        ),
        _ => ((ow - w) / 2, top + (free - h) / 2),
    };
    Rect::new(x.max(0), y.max(0), w, h)
}

/// The scrolling list inside a panel of `w` x `h`: (x, y, width, height).
pub fn list_area(panel: Panel, w: f32, h: f32, s: &Sizes) -> (f32, f32, f32, f32) {
    let top = match panel {
        Panel::Launcher => input_height(s) + 12.0,
        Panel::System => header(s) + charts_height(s, h),
        _ => header(s),
    };
    let bottom = footer(s) + 4.0;
    let x = 28.0_f32.min(w / 10.0);
    (x, top, (w - 2.0 * x).max(1.0), (h - top - bottom).max(1.0))
}

/// Index after the last row that fits, starting at `first`. At least one.
pub fn visible_end(rows: &[Row], first: usize, height: f32, s: &Sizes, launcher: bool) -> usize {
    let mut used = 0.0;
    let mut end = first;
    while end < rows.len() {
        used += rows[end].height(s, launcher);
        if used > height + 0.5 && end > first {
            break;
        }
        end += 1;
    }
    end
}

pub fn notice_width(s: &Sizes, out_w: i32) -> i32 {
    ((400.0 * s.factor) as i32).min(out_w - 16).max(1)
}

pub fn notice_height(n: &Notification, s: &Sizes) -> f32 {
    let mut h = 20.0 + (s.sm * 1.3).round() + 6.0 + (s.md * 1.3).round();
    if !n.body.is_empty() {
        h += 4.0 + 2.0 * (s.sm * 1.3).round();
    }
    if !n.actions.is_empty() {
        h += 8.0 + s.row as f32;
    }
    h.round()
}

pub const NOTICE_GAP: f32 = 8.0;

pub fn notices_height(notices: &[Notification], s: &Sizes) -> f32 {
    let mut h: f32 = notices
        .iter()
        .take(MAX_NOTICES)
        .map(|n| notice_height(n, s) + NOTICE_GAP)
        .sum::<f32>()
        - NOTICE_GAP;
    if notices.len() > MAX_NOTICES {
        h += NOTICE_GAP + s.row as f32;
    }
    h.max(0.0)
}

/// Columns of the overview for `n` workspaces in a `w` x `h` area, when the
/// outputs have the width to height ratio `aspect`.
pub fn overview_columns(n: usize, w: f32, h: f32, aspect: f32) -> usize {
    let n = n.max(1);
    let aspect = aspect.clamp(0.2, 5.0);
    // Pick the column count that shows the miniatures largest.
    (1..=n.min(8))
        .max_by(|&a, &b| {
            let size = |c: usize| {
                let r = n.div_ceil(c);
                (w / c as f32).min(h / r as f32 * aspect)
            };
            size(a).total_cmp(&size(b))
        })
        .unwrap_or(1)
}
