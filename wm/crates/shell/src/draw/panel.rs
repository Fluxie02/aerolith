//! Panels: the chamfered instrument frame with a header, a list of rows, and
//! what is special to the launcher and the system monitor.

use super::{Ctx, app_icon, body, caps, overview};
use crate::actions::panel_name;
use crate::canvas::{Canvas, Style};
use crate::rows::{Row, RowKind, kib};
use crate::text::Face;
use crate::ui::id;
use crate::ui::{HISTORY, Sample};
use crate::{PanelView, Target, metrics};
use aerolith_types::Panel;

const PAD: f32 = 28.0;
/// The cut corner, top right.
const CUT: f32 = 20.0;

/// The pressure skin: one cut corner, two opposite registrations and the
/// graduations along the top edge.
fn frame(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let p = cx.p;
    let cut = CUT.min(w / 8.0).min(h / 8.0);
    c.fill(0.0, 0.0, w - cut, cut, p.surface);
    c.fill(0.0, cut, w, h - cut, p.surface);
    c.poly(&[(w - cut, 0.0), (w, cut), (w - cut, cut)], p.surface);
    c.hline(0.0, 0.0, w - cut, p.grid);
    c.line((w - cut, 0.5), (w - 0.5, cut), 1.0, p.grid);
    c.vline(w - 1.0, cut, h - cut, p.grid);
    c.hline(0.0, h - 1.0, w, p.grid);
    c.vline(0.0, 0.0, h, p.grid);
    let (long, short) = (54.0_f32.min(w / 3.0), 28.0_f32.min(h / 3.0));
    c.fill(0.0, 0.0, long, 2.0, p.signal);
    c.fill(0.0, 0.0, 2.0, short, p.signal);
    c.fill(w - long, h - 1.0, long, 1.0, p.dim);
    c.fill(w - 1.0, h - short, 1.0, short, p.dim);
    let mut x = long + 12.0;
    let mut k = 0;
    while x < w - cut - 12.0 {
        c.vline(x, 1.0, if k % 5 == 4 { 7.0 } else { 3.0 }, p.grid);
        x += 12.0;
        k += 1;
    }
}

/// The mark in front of a panel's name; the number is its fixed place.
fn mark(panel: Panel) -> &'static str {
    match panel {
        Panel::Help => "HELP / 00",
        Panel::Launcher => "FIND / 01",
        Panel::Overview => "WINDOWS / 02",
        Panel::System => "SYSTEM / 03",
        Panel::Controls => "CONTROL / 04",
        Panel::Notifications => "NOTICES / 05",
        Panel::Session => "POWER / 06",
        Panel::Settings => "SETUP / 07",
    }
}

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32, h: f32) {
    let s = cx.s;
    frame(c, cx, w, h);
    c.hit(0.0, 0.0, w, h, Target::Block);
    header(c, cx, view, w);
    if view.panel == Panel::Launcher {
        input(c, cx, view, w);
    }
    footer(c, cx, view, w, h);
    match view.panel {
        Panel::Overview => overview::draw(c, cx, view, w, h),
        Panel::System => {
            charts(
                c,
                cx,
                view,
                w,
                metrics::header(s),
                metrics::charts_height(s, h),
            );
            list(c, cx, view, w, h);
        }
        _ => list(c, cx, view, w, h),
    }
}

fn header(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32) {
    let (p, s) = (cx.p, cx.s);
    let hh = metrics::header(s);
    let mid = hh / 2.0;
    let style = Style::new(Face::Mono, s.xs, p.signal);
    let used = c.text(PAD, mid, w * 0.3, mark(view.panel), style);
    let title = Style::new(Face::Mono, s.sm, p.text).tracked(0.2);
    c.text(
        PAD + used + 20.0,
        mid,
        w - 2.0 * PAD - used - 130.0,
        &panel_name(view.panel).to_uppercase(),
        title,
    );
    let style = caps(cx, p.dim).right();
    let used = c.text(w - PAD, mid, 110.0 * s.factor, "ESC / CLOSE", style);
    c.hit(
        w - PAD - used - 8.0,
        8.0,
        used + 16.0,
        hh - 16.0,
        Target::Ui(id::make(id::CLOSE, 0, 0)),
    );
    c.hline(PAD, hh - 1.0, w - 2.0 * PAD, p.grid);
}

/// The end of a query that is longer than the field.
fn tail(query: &str, keep: usize) -> String {
    let n = query.chars().count();
    query.chars().skip(n.saturating_sub(keep)).collect()
}

fn input(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32) {
    let (p, s) = (cx.p, cx.s);
    let f = s.factor;
    let top = metrics::header(s);
    let y = top + 20.0 * f;
    let style = Style::new(Face::Mono, s.xs, p.dim).tracked(0.12);
    let used = c.text(PAD, y, w * 0.5, "SEARCH EVERYTHING", style);
    let found = view.rows.iter().filter(|r| r.selectable()).count();
    let text = match found {
        1 => "1 MATCH".to_string(),
        n => format!("{n} MATCHES"),
    };
    c.text(PAD + used + 16.0, y, w * 0.3, &text, caps(cx, p.signal));
    let (top, h) = (top + 36.0 * f, 60.0 * f);
    c.fill(PAD, top, w - 2.0 * PAD, h, p.bg);
    c.fill(PAD, top + h - 2.0, w - 2.0 * PAD, 2.0, p.signal);
    let mid = top + h / 2.0;
    let size = (s.xl * 0.95).round();
    let style = Style::new(Face::Mono, size, p.text);
    c.text(PAD + 18.0, mid, 30.0, "›", style.color(p.signal));
    let x = PAD + 46.0;
    let caret = |c: &mut Canvas, x: f32| c.fill(x, mid - size * 0.6, 2.0, size * 1.2, p.signal);
    if view.query.is_empty() {
        caret(c, x);
        c.text(
            x + 10.0,
            mid,
            w - x - PAD - 20.0,
            "Search apps, windows and actions",
            body(cx, s.lg).color(p.dim),
        );
    } else {
        let field = w - x - PAD - 16.0;
        let keep = (field / (size * 0.62)).max(4.0) as usize;
        let used = c.text(x, mid, field, &tail(&view.query, keep), style);
        caret(c, x + used + 3.0);
    }
}

fn hints(view: &PanelView) -> &'static str {
    match view.panel {
        Panel::Launcher => {
            "Enter runs  ·  Up and Down choose  ·  > runs a command  ·  Esc clears or closes"
        }
        Panel::Overview if view.moving => {
            "Press the number of the workspace to move the window to  ·  Esc cancels"
        }
        Panel::Overview => {
            "Enter goes there  ·  Tab picks a window  ·  M moves it  ·  Del closes it"
        }
        Panel::System => "C sorts by CPU  ·  M sorts by memory",
        Panel::Controls => "Left and Right change a value  ·  Enter selects  ·  M mutes",
        Panel::Notifications => "Enter opens  ·  Del dismisses  ·  D do not disturb",
        Panel::Session => "Log out, reboot and power off ask twice",
        Panel::Settings => "Left and Right choose  ·  Enter applies  ·  Changes are saved",
        Panel::Help => "Up and Down scroll",
    }
}

fn footer(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let fh = metrics::footer(s);
    c.hline(PAD, h - fh, w - 2.0 * PAD, p.grid);
    let color = if view.moving { p.caution } else { p.dim };
    c.text(
        PAD,
        h - fh / 2.0,
        w - 2.0 * PAD,
        &hints(view).to_uppercase(),
        Style::new(Face::Mono, s.xs, color),
    );
}

fn list(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let (x, top, lw, lh) = metrics::list_area(view.panel, w, h, s);
    let launcher = view.panel == Panel::Launcher;
    let first = view.first.min(view.rows.len().saturating_sub(1));
    let end = metrics::visible_end(&view.rows, first, lh, s, launcher);
    let mut y = top;
    for (i, row) in view.rows.iter().enumerate().take(end).skip(first) {
        let rh = row.height(s, launcher);
        if y + rh > top + lh + 0.5 {
            break;
        }
        draw_row(c, cx, view, i, row, x, y, lw, rh);
        y += rh;
    }
    // Where in the list this is.
    if first > 0 || end < view.rows.len() {
        let total: f32 = view.rows.iter().map(|r| r.height(s, launcher)).sum();
        let before: f32 = view.rows[..first]
            .iter()
            .map(|r| r.height(s, launcher))
            .sum();
        let len = (lh * lh / total.max(1.0)).max(24.0).min(lh);
        let at = (lh * before / total.max(1.0)).min(lh - len);
        c.fill(w - 10.0, top + at, 3.0, len, p.dim);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    c: &mut Canvas,
    cx: &Ctx,
    view: &PanelView,
    i: usize,
    row: &Row,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let (p, s) = (cx.p, cx.s);
    let selected = i == view.sel && row.selectable();
    let pad = 16.0_f32.min(w / 10.0);
    let launcher = view.panel == Panel::Launcher;
    match &row.kind {
        RowKind::Header => {
            c.text(
                x + pad,
                y + h - s.xs,
                w - 2.0 * pad,
                &row.title.to_uppercase(),
                caps(cx, p.signal),
            );
        }
        RowKind::Note => {
            let color = if row.critical { p.caution } else { p.dim };
            c.text(
                x + pad,
                y + h / 2.0,
                w - 2.0 * pad,
                &row.title,
                body(cx, s.sm).color(color),
            );
        }
        RowKind::Item => {
            let confirm = view.confirm == Some(i);
            if selected {
                c.fill(x, y + 1.0, w, h - 2.0, p.surface2);
                c.fill(
                    x,
                    y + 1.0,
                    3.0,
                    h - 2.0,
                    if confirm { p.caution } else { p.signal },
                );
            } else if row.critical {
                c.fill(x, y + 1.0, 3.0, h - 2.0, p.critical);
            }
            let mut tx = x + pad;
            if row.iconic || row.icon.is_some() {
                let size = (h - 16.0).clamp(12.0, 36.0).round();
                app_icon(
                    c,
                    cx,
                    row.icon.as_deref(),
                    &row.title,
                    tx,
                    y + (h - size) / 2.0,
                    size,
                );
                tx += size + 14.0;
            } else if row.active {
                c.fill(tx, y + h / 2.0 - 3.0, 6.0, 6.0, p.signal);
                tx += 14.0;
            }
            let (right, right_color) = if confirm {
                ("Press Enter again".to_string(), p.caution)
            } else {
                (row.right.clone(), if row.active { p.signal } else { p.dim })
            };
            let right_style = Style::new(Face::Mono, s.xs, right_color).right();
            let used = if right.is_empty() {
                0.0
            } else {
                c.text(
                    x + w - pad,
                    y + h / 2.0,
                    (w * 0.45).max(40.0),
                    &right,
                    right_style,
                )
            };
            let tw = x + w - pad - used - 16.0 - tx;
            let title = if launcher {
                Style::new(Face::Mono, s.md, p.text)
            } else {
                body(cx, s.md)
            };
            if row.sub.is_empty() {
                c.text(tx, y + h / 2.0, tw, &row.title, title);
            } else {
                let gap = s.md * 0.68;
                c.text(tx, y + h / 2.0 - gap, tw, &row.title, title);
                let sub = Style::new(Face::Mono, s.xs, p.dim);
                c.text(tx, y + h / 2.0 + gap, tw, &row.sub, sub);
            }
            c.hline(x, y + h - 1.0, w, p.grid.alpha(120));
            c.hit(x, y, w, h, Target::Ui(id::make(id::ROW, i, 0)));
        }
        RowKind::Slider { value, .. } => {
            if selected {
                c.fill(x, y + 1.0, w, h - 2.0, p.surface2);
                c.fill(x, y + 1.0, 3.0, h - 2.0, p.signal);
            }
            let left = x + pad;
            let width = w - 2.0 * pad;
            c.text(left, y + h * 0.3, width * 0.6, &row.title, body(cx, s.md));
            c.text(
                left + width,
                y + h * 0.3,
                width * 0.4,
                &row.right,
                Style::new(Face::Mono, s.md, p.text).right(),
            );
            let ty = y + h * 0.68;
            c.fill(left, ty - 3.0, width, 6.0, p.bg);
            c.frame(left, ty - 3.0, width, 6.0, p.grid);
            if let Some(v) = value {
                let fill = width * (*v).min(100) as f32 / 100.0;
                c.fill(left, ty - 3.0, fill, 6.0, p.signal);
                c.fill((left + fill - 2.0).max(left), ty - 8.0, 4.0, 16.0, p.text);
            }
            c.hit(x, y, w, h, Target::Ui(id::make(id::ROW, i, 0)));
            c.hit(
                left,
                ty - 12.0,
                width,
                24.0,
                Target::Ui(id::make(id::TRACK, i, 0)),
            );
        }
        RowKind::Cells(cells) => {
            let columns = row.columns();
            let mut top = y + 2.0;
            if !row.title.is_empty() {
                let th = (s.row as f32 * 0.7).round();
                let style = Style::new(Face::Mono, s.xs, p.dim).tracked(0.08);
                let title = row.title.to_uppercase();
                c.text(x + pad, top + th / 2.0, w - 2.0 * pad, &title, style);
                top += th;
            }
            let gap = 6.0;
            let cw = (w - 2.0 * pad - gap * (columns as f32 - 1.0)) / columns as f32;
            let ch = s.row as f32;
            for (n, cell) in cells.iter().enumerate() {
                let bx = x + pad + (n % columns) as f32 * (cw + gap);
                let by = top + (n / columns) as f32 * (ch + 6.0);
                let cursor = selected && view.sub == n;
                c.fill(bx, by, cw, ch, if cursor { p.surface2 } else { p.bg });
                if cell.selected {
                    c.fill(bx, by + ch - 3.0, cw, 3.0, p.signal);
                }
                c.frame(bx, by, cw, ch, if cursor { p.signal } else { p.grid });
                if cursor {
                    c.frame(bx + 1.0, by + 1.0, cw - 2.0, ch - 2.0, p.signal);
                }
                let color = if cell.selected { p.signal } else { p.text };
                if let Some(sw) = cell.swatch {
                    let size = 10.0;
                    for (k, col) in sw.iter().enumerate() {
                        c.fill(
                            bx + 8.0 + k as f32 * size,
                            by + ch / 2.0 - size / 2.0,
                            size,
                            size,
                            *col,
                        );
                    }
                    c.frame(
                        bx + 7.0,
                        by + ch / 2.0 - size / 2.0 - 1.0,
                        3.0 * size + 2.0,
                        size + 2.0,
                        p.grid,
                    );
                    c.text(
                        bx + 46.0,
                        by + ch / 2.0,
                        cw - 52.0,
                        &cell.label.to_uppercase(),
                        Style::new(Face::Mono, s.xs, color),
                    );
                } else {
                    c.text(
                        bx + cw / 2.0,
                        by + ch / 2.0,
                        cw - 8.0,
                        &cell.label.to_uppercase(),
                        Style::new(Face::Mono, s.xs, color).center(),
                    );
                }
                c.hit(bx, by, cw, ch, Target::Ui(id::make(id::ROW, i, n)));
            }
        }
    }
}

fn rate(v: u64) -> String {
    if v >= 1 << 20 {
        format!("{:.1} MB/s", v as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB/s", v >> 10)
    }
}

/// A grid with the history as a line, newest at the right. `share` is each
/// sample from 0 to 1.
#[allow(clippy::too_many_arguments)]
fn graph(
    c: &mut Canvas,
    cx: &Ctx,
    (x, y, w, h): (f32, f32, f32, f32),
    history: &[Sample],
    share: impl Fn(&Sample) -> Option<f32>,
    limit: Option<f32>,
) {
    let p = cx.p;
    c.fill(x, y, w, h, p.bg);
    let line = p.grid.alpha(120);
    let mut gx = x + 30.0;
    while gx < x + w - 1.0 {
        c.vline(gx, y, h, line);
        gx += 30.0;
    }
    for i in 1..4 {
        c.hline(x, y + h * i as f32 / 4.0, w, line);
    }
    c.frame(x, y, w, h, p.grid);
    if let Some(limit) = limit {
        let at = y + h * (1.0 - limit);
        let mut dx = x;
        while dx < x + w - 3.0 {
            c.hline(dx, at, 3.0, p.dim);
            dx += 6.0;
        }
    }
    let step = w / (HISTORY - 1) as f32;
    let skip = history.len().saturating_sub(HISTORY);
    let shown = &history[skip..];
    let point = |i: usize| {
        let v = share(&shown[i]).filter(|v| v.is_finite())?;
        let back = (shown.len() - 1 - i) as f32;
        Some((
            x + w - back * step,
            y + h - 1.0 - (h - 2.0) * v.clamp(0.0, 1.0),
        ))
    };
    for i in 1..shown.len() {
        if let (Some(a), Some(b)) = (point(i - 1), point(i)) {
            c.line(a, b, 1.5, p.signal);
        }
    }
    if shown.iter().all(|s| share(s).is_none()) {
        let style = Style::new(Face::Mono, cx.s.xs, p.dim).center();
        c.text(x + w / 2.0, y + h / 2.0, w, "N/A", style);
    }
}

/// Four instruments with their history, the other readings, and the cores.
fn charts(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32, top: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let f = s.factor;
    let t = cx.m.telemetry.as_deref();
    let history = view.history.as_slice();
    let gap = 24.0_f32.min(w / 30.0);
    let cw = (w - 2.0 * PAD - 3.0 * gap) / 4.0;
    let gh = (h - 170.0 * f).max(20.0);
    let gy = top + 68.0 * f;
    let peak = history
        .iter()
        .map(|s| s.net_down)
        .max()
        .unwrap_or(0)
        .max(64 << 10);
    let percent = |v: Option<f32>| v.map_or("N/A".into(), |v| format!("{v:.0}%"));
    let memory = t
        .filter(|t| t.mem_total_kib > 0)
        .map(|t| t.mem_used_kib as f32 * 100.0 / t.mem_total_kib as f32);
    let values = [
        ("CPU LOAD".to_string(), percent(t.map(|t| t.cpu))),
        ("MEMORY".to_string(), percent(memory)),
        (
            format!("DOWNLOAD / PEAK {}", rate(peak)),
            t.map_or("N/A".into(), |t| rate(t.net_down)),
        ),
        (
            "GPU LOAD".to_string(),
            percent(t.and_then(|t| t.gpu_percent)),
        ),
    ];
    for (i, (name, value)) in values.into_iter().enumerate() {
        let x = PAD + i as f32 * (cw + gap);
        let style = Style::new(Face::Mono, s.xs, p.dim).tracked(0.08);
        c.text(x, top + 18.0 * f, cw, &name, style);
        let color = if i == 0 { p.signal } else { p.text };
        let big = Style::new(Face::Mono, (s.xl * 1.25).round(), color);
        c.text(x, top + 46.0 * f, cw, &value, big);
        let area = (x, gy, cw, gh);
        match i {
            0 => graph(c, cx, area, history, |s| Some(s.cpu), Some(0.9)),
            1 => graph(c, cx, area, history, |s| s.memory, Some(0.9)),
            2 => {
                let share = |s: &Sample| Some(s.net_down as f32 / peak as f32);
                graph(c, cx, area, history, share, None);
            }
            _ => graph(c, cx, area, history, |s| s.gpu, None),
        }
    }

    let temp = |v: Option<f32>| v.map_or("N/A".into(), |v| format!("{v:.0} °C"));
    let used = |used: u64, all: u64| {
        if all == 0 {
            "NONE".to_string()
        } else {
            format!("{} of {}", kib(used), kib(all))
        }
    };
    let text = match t {
        Some(t) => format!(
            "MEM {}  ·  SWAP {}  ·  CPU {}  ·  GPU {}  ·  UPLOAD {}",
            used(t.mem_used_kib, t.mem_total_kib),
            used(t.swap_used_kib, t.swap_total_kib),
            temp(t.cpu_temp_c),
            temp(t.gpu_temp_c),
            rate(t.net_up),
        ),
        None => "No readings yet".to_string(),
    };
    let y = gy + gh + 18.0 * f;
    let small = Style::new(Face::Mono, s.xs, p.dim);
    c.text(PAD, y, w - 2.0 * PAD, &text, small);
    let rule = y + 16.0 * f;
    c.hline(PAD, rule, w - 2.0 * PAD, p.grid);
    let mut tx = PAD + 24.0;
    while tx < w - PAD {
        c.vline(tx, rule, 4.0, p.grid);
        tx += 24.0;
    }

    // One column per core.
    let cores = t.map_or(&[][..], |t| &t.cores[..t.cores.len().min(128)]);
    let style = Style::new(Face::Mono, s.xs, p.dim).tracked(0.08);
    let text = match cores.len() {
        0 => "CORES / N/A".to_string(),
        n => format!("CORES / {n}"),
    };
    c.text(PAD, rule + 18.0 * f, w - 2.0 * PAD, &text, style);
    let (by, bh) = (rule + 30.0 * f, (top + h - rule - 38.0 * f).max(8.0));
    let width = w - 2.0 * PAD;
    c.fill(PAD, by, width, bh, p.bg);
    c.frame(PAD, by, width, bh, p.grid);
    if !cores.is_empty() {
        let n = cores.len() as f32;
        let gap = if cores.len() > 32 { 1.0 } else { 3.0 };
        let bw = ((width - 4.0 - gap * (n - 1.0)) / n).max(1.0);
        for (i, v) in cores.iter().enumerate() {
            let bx = PAD + 2.0 + i as f32 * (bw + gap);
            if bx + bw > PAD + width {
                break;
            }
            let v = if v.is_finite() {
                v.clamp(0.0, 100.0)
            } else {
                0.0
            };
            let fill = ((bh - 4.0) * v / 100.0).max(1.0);
            c.fill(bx, by + bh - 2.0 - fill, bw, fill, p.signal);
        }
    }
}
