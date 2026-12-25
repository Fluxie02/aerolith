//! Panels: a titled box with a list of rows, plus what is special to the
//! launcher and the system monitor.

use super::{Ctx, app_icon, body, caps, corners, overview};
use crate::actions::panel_name;
use crate::canvas::{Canvas, Style};
use crate::rows::{Row, RowKind, kib};
use crate::text::Face;
use crate::ui::id;
use crate::{PanelView, Target, metrics};
use aerolith_types::Panel;

const PAD: f32 = 20.0;

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    c.fill(0.0, 0.0, w, h, p.surface);
    c.frame(0.0, 0.0, w, h, p.grid);
    corners(c, 0.0, 0.0, w, h, p.signal);
    c.hit(0.0, 0.0, w, h, Target::Block);

    match view.panel {
        Panel::Launcher => input(c, cx, view, w),
        _ => header(c, cx, view, w),
    }
    footer(c, cx, view, w, h);
    match view.panel {
        Panel::Overview => overview::draw(c, cx, view, w, h),
        Panel::System => {
            charts(c, cx, w, metrics::header(s), metrics::charts_height(s, h));
            list(c, cx, view, w, h);
        }
        _ => list(c, cx, view, w, h),
    }
}

fn header(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32) {
    let (p, s) = (cx.p, cx.s);
    let hh = metrics::header(s);
    c.text(
        PAD,
        hh / 2.0,
        w - 2.0 * PAD - 110.0,
        panel_name(view.panel),
        Style::new(Face::Strong, s.lg, p.text),
    );
    let style = caps(cx, p.dim).right();
    let used = c.text(w - PAD, hh / 2.0, 100.0 * s.factor, "ESC CLOSE", style);
    c.hit(
        w - PAD - used - 8.0,
        8.0,
        used + 16.0,
        hh - 16.0,
        Target::Ui(id::make(id::CLOSE, 0, 0)),
    );
    c.hline(PAD, hh - 4.0, w - 2.0 * PAD, p.grid);
}

/// The end of a query that is longer than the field.
fn tail(query: &str, keep: usize) -> String {
    let n = query.chars().count();
    query.chars().skip(n.saturating_sub(keep)).collect()
}

fn input(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32) {
    let (p, s) = (cx.p, cx.s);
    let h = metrics::input_height(s);
    c.fill(8.0, 8.0, w - 16.0, h - 8.0, p.bg);
    c.fill(8.0, h - 2.0, w - 16.0, 2.0, p.signal);
    let mid = 8.0 + (h - 8.0) / 2.0;
    let style = Style::new(Face::Sans, s.xl, p.text);
    let x = 24.0;
    if view.query.is_empty() {
        c.fill(x, mid - s.xl * 0.6, 2.0, s.xl * 1.2, p.signal);
        c.text(
            x + 8.0,
            mid,
            w - x - 32.0,
            "Search apps, windows and actions",
            style.color(p.dim),
        );
    } else {
        let field = w - x - 40.0;
        let keep = (field / (s.xl * 0.62)).max(4.0) as usize;
        let shown = tail(&view.query, keep);
        let used = c.text(x, mid, field, &shown, style);
        c.fill(x + used + 3.0, mid - s.xl * 0.6, 2.0, s.xl * 1.2, p.signal);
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
        hints(view),
        Style::new(Face::Sans, s.sm, color),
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
        c.fill(w - 6.0, top + at, 3.0, len, p.dim);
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
    let pad = PAD - x;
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
            let right_style = Style::new(Face::Mono, s.sm, right_color).right();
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
            if row.sub.is_empty() {
                c.text(tx, y + h / 2.0, tw, &row.title, body(cx, s.md));
            } else {
                let gap = s.md * 0.68;
                c.text(tx, y + h / 2.0 - gap, tw, &row.title, body(cx, s.md));
                c.text(
                    tx,
                    y + h / 2.0 + gap,
                    tw,
                    &row.sub,
                    body(cx, s.sm).color(p.dim),
                );
            }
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
                c.text(
                    x + pad,
                    top + th / 2.0,
                    w - 2.0 * pad,
                    &row.title,
                    body(cx, s.md),
                );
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
                        &cell.label,
                        body(cx, s.sm).color(color),
                    );
                } else {
                    c.text(
                        bx + cw / 2.0,
                        by + ch / 2.0,
                        cw - 8.0,
                        &cell.label,
                        body(cx, s.sm).color(color).center(),
                    );
                }
                c.hit(bx, by, cw, ch, Target::Ui(id::make(id::ROW, i, n)));
            }
        }
    }
}

fn meter(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, share: Option<f32>) {
    let p = cx.p;
    c.fill(x, y, w, 8.0, p.bg);
    if let Some(v) = share {
        let v = v.clamp(0.0, 1.0);
        let color = if v > 0.9 { p.caution } else { p.signal };
        c.fill(x, y, w * v, 8.0, color);
    }
    c.frame(x, y, w, 8.0, p.grid);
}

fn rate(v: u64) -> String {
    if v >= 1 << 20 {
        format!("{:.1} MB/s", v as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB/s", v >> 10)
    }
}

fn charts(c: &mut Canvas, cx: &Ctx, w: f32, top: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let t = cx.m.telemetry.as_deref();
    let half = (w - 3.0 * PAD) / 2.0;
    let label = caps(cx, p.dim);
    let big = Style::new(Face::Mono, s.xl, p.text);
    let line = body(cx, s.md);

    // Processor, one column per core.
    let x = PAD;
    c.text(x, top + 14.0, half, "PROCESSOR", label);
    let total = t.map_or("N/A".into(), |t| format!("{:.0}%", t.cpu));
    c.text(x, top + 16.0 + s.xl, half, &total, big);
    let cores = t.map_or(&[][..], |t| &t.cores[..t.cores.len().min(128)]);
    let cy = top + 24.0 + s.xl * 1.6;
    let ch = (top + h - cy - 34.0 * s.factor).max(10.0);
    if cores.is_empty() {
        c.text(x, cy + ch / 2.0, half, "Cores: N/A", line.color(p.dim));
    } else {
        let gap = if cores.len() > 32 { 1.0 } else { 3.0 };
        let bw = ((half - gap * (cores.len() as f32 - 1.0)) / cores.len() as f32).clamp(1.0, 24.0);
        for (i, v) in cores.iter().enumerate() {
            let bx = x + i as f32 * (bw + gap);
            if bx + bw > x + half + 0.5 {
                break;
            }
            let v = if v.is_finite() {
                v.clamp(0.0, 100.0)
            } else {
                0.0
            };
            let filled = (ch * v / 100.0).max(1.0);
            c.fill(bx, cy, bw, ch, p.bg);
            c.fill(bx, cy + ch - filled, bw, filled, p.signal);
        }
    }
    let temp = |v: Option<f32>| v.map_or("N/A".into(), |v| format!("{v:.0} °C"));
    let gpu = t
        .and_then(|t| t.gpu_percent)
        .map_or("N/A".into(), |v| format!("{v:.0}%"));
    c.text(
        x,
        top + h - 18.0 * s.factor,
        half,
        &format!(
            "Temperature {}  ·  Graphics {}, {}",
            temp(t.and_then(|t| t.cpu_temp_c)),
            gpu,
            temp(t.and_then(|t| t.gpu_temp_c)),
        ),
        line.color(p.dim),
    );

    // Memory and network.
    let x = 2.0 * PAD + half;
    let mut y = top + 14.0;
    for (name, used, all) in [
        (
            "MEMORY",
            t.map(|t| t.mem_used_kib),
            t.map(|t| t.mem_total_kib),
        ),
        (
            "SWAP",
            t.map(|t| t.swap_used_kib),
            t.map(|t| t.swap_total_kib),
        ),
    ] {
        c.text(x, y, half, name, label);
        let (text, share) = match (used, all) {
            (Some(u), Some(a)) if a > 0 => (
                format!("{} of {}", kib(u), kib(a)),
                Some(u as f32 / a as f32),
            ),
            (_, Some(0)) => ("None".into(), None),
            _ => ("N/A".into(), None),
        };
        c.text(x + half, y, half * 0.7, &text, line.right());
        meter(c, cx, x, y + s.xs + 4.0, half, share);
        y += 2.0 * s.xs + 34.0;
    }
    c.text(x, y, half, "NETWORK", label);
    let (down, up) = t.map_or(("N/A".into(), "N/A".into()), |t| {
        (rate(t.net_down), rate(t.net_up))
    });
    c.text(
        x,
        y + s.md * 1.8,
        half,
        &format!("Down {down}  ·  Up {up}"),
        line,
    );
}
