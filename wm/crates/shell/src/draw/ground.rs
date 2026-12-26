//! The desktop behind all windows: the approved instrument (see `engrave`)
//! with real state on top of it.

use super::engrave::{self, Geo, SEGMENTS};
use super::{Ctx, action, app_icon, body, button, caps, corners, focused_window};
use crate::Target;
use crate::canvas::{Canvas, Op, Style};
use crate::launcher::app_for;
use crate::text::Face;
use crate::ui::workspace_ids;
use aerolith_types::{Action, App, Panel, WindowInfo, WorkspaceId};
use std::sync::Arc;
use tiny_skia::Pixmap;

/// The part that never changes with state: plane, wallpaper, engraving. The
/// painter keeps it and every repaint copies from it.
pub(super) fn layer(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    c.fill(0.0, 0.0, w, h, cx.p.bg);
    let pictured =
        cx.m.config
            .desktop
            .wallpaper
            .as_deref()
            .and_then(|path| c.images.wallpaper(path, c.px(w) as u32, c.px(h) as u32));
    let wallpaper = pictured.is_some();
    if let Some(img) = pictured {
        c.ops.push(Op::Image { img, x: 0, y: 0 });
    }
    engrave::draw(c, cx, &Geo::new(cx, w, h), wallpaper);
}

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, layer: Arc<Pixmap>, w: f32, h: f32) {
    c.ops.push(Op::Image {
        img: layer,
        x: 0,
        y: 0,
    });
    let g = Geo::new(cx, w, h);
    let wallpaper = cx.m.config.desktop.wallpaper.is_some();
    if g.design {
        design(c, cx, &g, wallpaper);
    } else {
        narrow(c, cx, &g, wallpaper);
    }
}

/// A separator with room around it; plain spaces would be collapsed.
const SLASH: &str = "\u{a0}\u{a0}\u{a0}/\u{a0}\u{a0}\u{a0}";

/// Darkens the picture behind a block of text.
fn scrim(c: &mut Canvas, cx: &Ctx, wallpaper: bool, x: f32, y: f32, w: f32, h: f32) {
    if wallpaper {
        c.fill(x - 12.0, y - 12.0, w + 24.0, h + 24.0, cx.p.bg.alpha(214));
    }
}

fn windows_on(cx: &Ctx, ws: WorkspaceId) -> usize {
    cx.m.windows
        .iter()
        .filter(|w| w.workspace == Some(ws))
        .count()
}

fn current_workspace(cx: &Ctx) -> Option<WorkspaceId> {
    let here = |w: &&aerolith_types::WorkspaceInfo| w.output == cx.job.output && w.visible;
    cx.m.workspaces
        .iter()
        .find(here)
        .or_else(|| cx.m.workspaces.iter().find(|w| w.focused))
        .map(|w| w.id)
}

/// The workspace's name, as a two digit number where it has none of its own.
fn label(cx: &Ctx, ws: WorkspaceId) -> String {
    let name = cx.m.workspaces.iter().find(|w| w.id == ws).map(|w| &w.name);
    match name {
        Some(n) if !n.is_empty() && *n != ws.to_string() => n.clone(),
        _ => format!("{ws:02}"),
    }
}

/// A card for one workspace.
fn card(c: &mut Canvas, cx: &Ctx, ws: WorkspaceId, x: f32, y: f32, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let f = s.factor;
    let count = windows_on(cx, ws);
    let active = current_workspace(cx) == Some(ws);
    let urgent = cx.m.workspaces.iter().any(|i| i.id == ws && i.urgent);
    let (fill, ink, sub) = if active {
        (p.signal, p.bg, p.bg)
    } else if count > 0 {
        (p.bg, p.text, p.text)
    } else {
        (p.bg, p.text, p.dim)
    };
    let edge = if urgent {
        p.critical
    } else if active {
        p.signal
    } else if count > 0 {
        p.dim
    } else {
        p.grid
    };
    c.fill(x, y, w, h, fill);
    c.frame(x, y, w, h, edge);
    if urgent {
        c.frame(x + 1.0, y + 1.0, w - 2.0, h - 2.0, p.critical);
    }
    // Corner marks.
    let mark = if active { p.signal } else { p.grid };
    c.fill(x - 4.0 * f, y - 4.0 * f, 12.0 * f, 2.0 * f, mark);
    c.fill(x + w - 8.0 * f, y + h + 2.0 * f, 12.0 * f, 2.0 * f, mark);
    c.text(
        x + w / 2.0,
        y + h * 0.33,
        w - 8.0,
        &label(cx, ws),
        Style::new(Face::Mono, (18.0 * f).round(), ink).center(),
    );
    let text = match (urgent, count) {
        (true, _) => "URGENT".to_string(),
        (false, 0) => "EMPTY".to_string(),
        (false, n) => format!("{n} OPEN"),
    };
    c.text(
        x + w / 2.0,
        y + h * 0.73,
        w - 4.0,
        &text,
        Style::new(Face::Mono, s.xs, sub).center(),
    );
    c.hit(x, y, w, h, Target::Action(Action::Workspace(ws)));
}

/// Workspace cards along the lower ring, or in a row on small outputs.
fn stations(c: &mut Canvas, cx: &Ctx, g: &Geo) {
    let f = g.f;
    let ids = workspace_ids(cx.m);
    let radius = g.h * 0.29;
    let fit = if g.compact {
        ((g.w * 0.47 / (58.0 * f)) as usize).max(2)
    } else {
        (1 + (1.84 * radius / (72.0 * f)) as usize).clamp(2, 9)
    };
    let slots = ids.len().min(fit).max(1);
    let overflow = ids.len() > slots;
    let ch = 56.0 * f;
    let row_y = (g.h - 125.0 * f).min(g.apps().1 - 16.0 * f - ch / 2.0);
    let width = if g.compact {
        g.w * 0.47 / slots as f32 - 6.0 * f
    } else {
        1.84 * radius / (slots as f32 - 1.0).max(1.0) - 6.0 * f
    };
    let cw = (76.0 * f).min(width).max(24.0);
    let current = current_workspace(cx);
    for (i, &ws) in ids.iter().take(slots).enumerate() {
        let (x, y) = if g.compact {
            let at = 0.055 + 0.47 * (i as f32 + 0.5) / slots as f32;
            (g.w * at, row_y)
        } else {
            let a = -0.92 + i as f32 * 1.84 / (slots as f32 - 1.0).max(1.0);
            (g.cx + a.sin() * radius, g.cy + a.cos() * radius)
        };
        let (left, top) = ((x - cw / 2.0).round(), (y - ch / 2.0).round());
        if overflow && i == slots - 1 {
            // Stands for the workspaces that found no room.
            button(
                c,
                cx,
                left,
                top,
                cw,
                ch,
                &format!("+{}", ids.len() - i),
                false,
                action(Action::Panel(Panel::Overview)),
            );
            continue;
        }
        card(c, cx, ws, left, top, cw, ch);
        if current == Some(ws) && !g.compact {
            // The index arm points at the current workspace.
            let (dx, dy) = (x - g.cx, y - g.cy);
            let len = dx.hypot(dy).max(1.0);
            let at = |k: f32| (g.cx + dx / len * radius * k, g.cy + dy / len * radius * k);
            c.line(at(0.60), at(0.72), 2.0, cx.p.signal);
            c.line(at(0.55), at(0.57), 4.0, cx.p.signal);
        }
    }
}

/// Lit segments of the index band: one per window, each workspace having its
/// own sector clockwise from the start.
fn lit_segments(c: &mut Canvas, cx: &Ctx, g: &Geo) {
    let p = cx.p;
    let ids = workspace_ids(cx.m);
    let ids = &ids[..ids.len().min(16)];
    let sector = SEGMENTS / ids.len().max(1);
    let current = current_workspace(cx);
    for (k, &ws) in ids.iter().enumerate() {
        let col = if current == Some(ws) {
            p.signal
        } else {
            p.bg.mix(p.signal, 0.55)
        };
        for i in 0..windows_on(cx, ws).min(sector.saturating_sub(1)) {
            engrave::segment(c, g, k * sector + i, col);
        }
    }
}

/// The two bearings and the right hand scale show processor, memory and
/// volume; without a value they have no mark.
fn gauges(c: &mut Canvas, cx: &Ctx, g: &Geo, wallpaper: bool) {
    let (p, f) = (cx.p, g.f);
    if let Some(t) = cx.m.telemetry.as_deref() {
        let memory =
            (t.mem_total_kib > 0).then_some(t.mem_used_kib as f32 / t.mem_total_kib as f32);
        let values = [
            ("PROCESSOR", Some(t.cpu / 100.0), p.signal),
            ("MEMORY", memory, p.link),
        ];
        for ((x, y, w), (name, value, color)) in g.bearings().into_iter().zip(values) {
            let Some(v) = value.filter(|v| v.is_finite()) else {
                continue;
            };
            let at = x + (w - 42.0 * f) * v.clamp(0.0, 1.0);
            scrim(
                c,
                cx,
                wallpaper,
                x + 8.0 * f,
                y + 14.0 * f,
                w * 0.5,
                8.0 * f,
            );
            c.fill(at, y - 2.0 * f, 42.0 * f, 5.0 * f, color);
            c.text(x + 8.0 * f, y + 18.0 * f, w, name, caps(cx, p.dim));
        }
    }
    if let Some(a) = &cx.m.audio {
        let (x, y, h) = g.vernier();
        let v = if a.muted {
            0.0
        } else {
            a.volume.min(100) as f32 / 100.0
        };
        let mark = y + (h - 24.0 * f) * (1.0 - v);
        c.fill(x - 3.0 * f, mark, 8.0 * f, 24.0 * f, p.link);
        let text = if a.muted {
            "MUTED".to_string()
        } else {
            format!("VOLUME {}%", a.volume)
        };
        let (tx, tw) = (x - 72.0 * f, 81.0 * f);
        scrim(c, cx, wallpaper, tx, y + h + 12.0 * f, tw, 8.0 * f);
        c.text(
            x + 9.0 * f,
            y + h + 16.0 * f,
            g.w * 0.1,
            &text,
            caps(cx, p.dim).right(),
        );
        c.hit(
            x - 12.0 * f,
            y,
            24.0 * f,
            h,
            Target::Scroll(Action::Volume(5), Action::Volume(-5)),
        );
    }
}

fn header(c: &mut Canvas, cx: &Ctx, g: &Geo, wallpaper: bool) {
    let (p, s, f) = (cx.p, cx.s, g.f);
    let x = g.w * 0.055;
    let top = if g.bar_top { g.bar } else { 0.0 };
    let y = (top + 18.0 * f).max(g.h * 0.068);
    let w = g.w * 0.4;
    scrim(c, cx, wallpaper, x, y, w * 0.8, 70.0 * f);
    let style = Style::new(Face::Mono, s.sm, p.signal).tracked(0.14);
    c.text(
        x,
        y + 8.0 * f,
        w,
        "AEROLITH\u{a0}\u{a0}\u{a0}/\u{a0}\u{a0}\u{a0}YOUR WORKSPACE",
        style,
    );
    if g.compact {
        return;
    }
    let style = Style::new(Face::Mono, s.sm, p.dim);
    let ws = current_workspace(cx).map_or_else(|| "-".into(), |ws| label(cx, ws));
    let open =
        cx.m.windows
            .iter()
            .filter(|w| w.workspace.is_some())
            .count();
    let noun = if open == 1 { "WINDOW" } else { "WINDOWS" };
    let line = format!("WORKSPACE {ws}{SLASH}{open} {noun}");
    c.text(x, y + 37.0 * f, w, &line, style);
    if let Some(t) = cx.m.telemetry.as_deref()
        && t.mem_total_kib > 0
    {
        let mem = t.mem_used_kib as f64 * 100.0 / t.mem_total_kib as f64;
        let line = format!("CPU {:.0}%\u{a0}\u{a0}\u{a0}\u{a0}MEMORY {mem:.0}%", t.cpu);
        c.text(x, y + 66.0 * f, w, &line, style);
    }
}

/// The dominant number is always the current workspace.
fn active(c: &mut Canvas, cx: &Ctx, g: &Geo, wallpaper: bool) {
    let (m, p, s, f) = (cx.m, cx.p, cx.s, g.f);
    let (x, y, w) = (g.w * 0.135, g.h * 0.365, g.w * 0.24);
    let size = (170.0 * f)
        .min(g.h * if g.compact { 0.15 } else { 0.24 })
        .round();
    scrim(c, cx, wallpaper, x, y, w, size * 1.7);
    let style = Style::new(Face::Mono, s.sm, p.signal).tracked(0.08);
    c.text(x, y + 9.0 * f, w, "ACTIVE / WORKSPACE", style);
    let current = current_workspace(cx);
    let name = current.map_or_else(|| "--".into(), |ws| label(cx, ws));
    let numeric = name.chars().count() <= 2;
    let number = if numeric { size } else { size * 0.35 };
    c.text(
        x - if numeric { size * 0.04 } else { 0.0 },
        y + size * 0.70,
        w * 1.2,
        &name,
        Style::new(Face::Thin, number, p.text),
    );
    let focused = focused_window(m).filter(|w| w.workspace == current && current.is_some());
    let app = focused.map_or("NO FOCUSED APPLICATION".to_string(), |w| {
        app_for(&m.apps, &w.app_id)
            .map_or(w.app_id.as_str(), |a| a.name.as_str())
            .to_uppercase()
    });
    let ay = y + size * 1.41;
    c.fill(x, ay - 1.0, 22.0 * f, 3.0 * f, p.signal);
    let style = Style::new(Face::Mono, s.sm, p.signal);
    c.text(x + 29.0 * f, ay, g.w * 0.19, &app, style);
    if !g.compact {
        let title = focused.map_or("Search for an app to begin", |w| w.title.as_str());
        c.text(x, ay + 22.0 * f, w, title, body(cx, s.md).color(p.dim));
    }
}

/// A comb of the processor's cores.
fn cores(c: &mut Canvas, cx: &Ctx, g: &Geo) {
    let (p, f) = (cx.p, g.f);
    let Some(t) = cx.m.telemetry.as_deref() else {
        return;
    };
    let shown = &t.cores[..t.cores.len().min(32)];
    if shown.is_empty() {
        return;
    }
    let (x, y, w, h) = (g.w * 0.69, g.h * 0.105, g.column_width(), g.h * 0.085);
    let text = if shown.len() < t.cores.len() {
        format!("CPU CORES / {} OF {}", shown.len(), t.cores.len())
    } else {
        format!("CPU CORES / {}", t.cores.len())
    };
    c.text(x, y + 7.0 * f, w, &text, caps(cx, p.dim));
    let gap = 3.0 * f;
    let n = shown.len() as f32;
    let bw = (14.0 * f).min((w - gap * (n - 1.0)) / n).max(1.0);
    let (by, bh) = (y + 21.0 * f, (h - 21.0 * f).max(4.0));
    for (i, v) in shown.iter().enumerate() {
        let bx = x + i as f32 * (bw + gap);
        c.fill(bx, by, bw, bh, p.surface);
        if v.is_finite() {
            let fill = (bh * v.clamp(0.0, 100.0) / 100.0).max(1.0);
            c.fill(bx, by + bh - fill, bw, fill, p.signal);
        } else {
            c.frame(bx, by, bw, bh, p.dim);
        }
    }
    c.hit(x, y, w, h, Target::Action(Action::Panel(Panel::System)));
}

/// Returns the height used.
fn now_playing(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32) -> f32 {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let f = s.factor;
    let style = |col| Style::new(Face::Mono, s.xs, col).tracked(0.12);
    let Some(media) = &m.media else {
        let text = "NOW PLAYING / NOTHING YET";
        c.text(x, y + 7.0 * f, w, text, style(p.dim));
        c.hline(x, y + 28.0 * f, w, p.grid);
        return 28.0 * f;
    };
    let (head, color) = if media.playing {
        ("NOW PLAYING", p.link)
    } else {
        ("MEDIA / PAUSED", p.dim)
    };
    c.text(x, y + 7.0 * f, w, head, style(color));
    let title = Style::new(Face::Sans, s.xl, p.text);
    c.text(x, y + 42.0 * f, w, &media.title, title);
    let by = if media.artist.is_empty() {
        &media.player
    } else {
        &media.artist
    };
    c.text(x, y + 68.0 * f, w, by, body(cx, s.md).color(p.dim));
    let gap = 8.0 * f;
    let bw = (100.0 * f).min((w - 2.0 * gap) / 3.0);
    let top = y + 90.0 * f;
    let play = if media.playing { "Pause" } else { "Play" };
    let buttons = [
        ("Previous", Action::MediaPrevious, media.can_previous),
        (play, Action::MediaPlayPause, true),
        ("Next →", Action::MediaNext, media.can_next),
    ];
    let mut bx = x;
    for (name, act, can) in buttons {
        if can {
            button(c, cx, bx, top, bw, 36.0 * f, name, false, action(act));
            bx += bw + gap;
        }
    }
    let end = top + 48.0 * f;
    c.hline(x, end, w, p.grid);
    end - y
}

fn quick_buttons(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32) -> f32 {
    let h = (34.0 * cx.s.factor).round();
    let gap = 5.0 * cx.s.factor;
    let bw = (w - gap) / 2.0;
    for (i, (label, panel)) in [
        ("Search", Panel::Launcher),
        ("Windows", Panel::Overview),
        ("System monitor", Panel::System),
        ("Settings", Panel::Settings),
    ]
    .into_iter()
    .enumerate()
    {
        button(
            c,
            cx,
            x + (i % 2) as f32 * (bw + gap),
            y + (i / 2) as f32 * (h + gap),
            bw,
            h,
            label,
            false,
            action(Action::Panel(panel)),
        );
    }
    2.0 * h + gap
}

/// The register of open windows, as many as fit above `y + h`.
fn open_windows(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let f = s.factor;
    let (head, row, gap) = (23.0 * f, 28.0 * f, 4.0 * f);
    let windows: Vec<&WindowInfo> = m.windows.iter().filter(|w| w.workspace.is_some()).collect();
    let fit = ((h - head + gap) / (row + gap)).max(0.0) as usize;
    if fit == 0 {
        return;
    }
    let style = Style::new(Face::Mono, s.xs, p.dim).tracked(0.08);
    let text = format!("OPEN WINDOWS / {}", windows.len());
    c.text(x, y + 7.0 * f, w, &text, style);
    let shown = if windows.len() > fit {
        fit - 1
    } else {
        windows.len()
    };
    let mut ry = y + head;
    for win in windows.iter().take(shown) {
        c.hline(x, ry, w, p.grid);
        let place = win
            .workspace
            .map_or(String::new(), |n| format!("WORKSPACE {n}"));
        let used = c.text(
            x + w,
            ry + row / 2.0,
            w * 0.35,
            &place,
            Style::new(Face::Mono, s.xs, p.signal).right(),
        );
        let title = if win.title.is_empty() {
            &win.app_id
        } else {
            &win.title
        };
        let room = w - used - 12.0 * f;
        c.text(x, ry + row / 2.0, room, title, body(cx, s.sm));
        c.hit(x, ry, w, row, Target::Action(Action::FocusWindow(win.id)));
        ry += row + gap;
    }
    if shown < windows.len() {
        c.hline(x, ry, w, p.grid);
        let text = format!("+ {} MORE", windows.len() - shown);
        c.text(x, ry + row / 2.0, w, &text, caps(cx, p.dim));
        let overview = Target::Action(Action::Panel(Panel::Overview));
        c.hit(x, ry, w, row, overview);
    }
}

fn parked<'a>(cx: &Ctx<'a>) -> Vec<&'a WindowInfo> {
    cx.m.windows
        .iter()
        .filter(|w| w.workspace.is_none())
        .collect()
}

fn key_for(cx: &Ctx, action: &Action) -> Option<String> {
    cx.m.config
        .binds
        .iter()
        .find(|b| &b.action == action)
        .map(|b| b.label.clone())
}

/// The closed doors: louvres, rails, handles and the name across the seam.
fn leaves(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let f = s.factor;
    let half = w / 2.0;
    for (i, name) in ["SCRATCH", "SPACE"].into_iter().enumerate() {
        let left = i == 0;
        let lx = x + i as f32 * half;
        c.fill(lx, y, half, h, p.surface);
        c.frame(lx, y, half, h, p.grid);
        let rail = if left {
            lx + 8.0 * f
        } else {
            lx + half - 11.0 * f
        };
        c.fill(rail, y + 10.0 * f, 3.0 * f, h - 20.0 * f, p.grid);
        for k in 0..5 {
            let ly = y + (18.0 + k as f32 * 6.0) * f;
            c.fill(lx + 18.0 * f, ly, half - 36.0 * f, 1.0, p.grid);
        }
        c.text(
            lx + half / 2.0,
            y + h * 0.65 + 7.0 * f,
            half - 16.0 * f,
            name,
            Style::new(Face::Mono, s.xs, p.dim).center(),
        );
        let hx = if left {
            lx + half - 16.0 * f
        } else {
            lx + 8.0 * f
        };
        let (hy, hh) = (y + h * 0.36, h * 0.20);
        c.fill(hx, hy, 8.0 * f, hh, p.surface2);
        c.frame(hx, hy, 8.0 * f, hh, p.dim);
        c.fill(hx + 3.0 * f, hy + 5.0 * f, 2.0 * f, hh - 10.0 * f, p.text);
        let seam = if left { lx + half - 1.0 } else { lx };
        c.fill(seam, y, 1.0, h, p.dim);
    }
}

/// What is behind the doors.
fn inside(c: &mut Canvas, cx: &Ctx, windows: &[&WindowInfo], x: f32, y: f32, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let f = s.factor;
    let (x, y, w, h) = (x + 14.0 * f, y + 14.0 * f, w - 28.0 * f, h - 28.0 * f);
    let style = Style::new(Face::Mono, s.xs, p.signal).tracked(0.08);
    c.text(x, y + 6.0 * f, w, "SCRATCH SPACE", style);
    c.hline(x, y + 21.0 * f, w, p.grid);
    if windows.is_empty() {
        let big = Style::new(Face::Mono, s.lg, p.text).center();
        c.text(x + w / 2.0, y + h / 2.0 - 10.0 * f, w, "EMPTY", big);
        c.text(
            x + w / 2.0,
            y + h / 2.0 + 16.0 * f,
            w,
            "Park a window to keep it here.",
            body(cx, s.sm).color(p.dim).center(),
        );
        return;
    }
    let step = 50.0 * f;
    let fit = (((h - 50.0 * f) / step).max(0.0) as usize).min(3);
    let mut ry = y + 30.0 * f;
    for win in windows.iter().take(fit) {
        c.fill(x, ry + 4.0 * f, 3.0 * f, 24.0 * f, p.signal);
        let title = if win.title.is_empty() {
            "Untitled window"
        } else {
            &win.title
        };
        let (tx, tw) = (x + 12.0 * f, w - 12.0 * f);
        c.text(tx, ry + 8.0 * f, tw, title, body(cx, s.sm));
        let small = Style::new(Face::Mono, s.xs, p.dim);
        c.text(tx, ry + 26.0 * f, tw, &win.app_id, small);
        c.hit(x, ry, w, step, Target::Action(Action::FocusWindow(win.id)));
        ry += step;
    }
    if windows.len() > fit {
        let text = format!("+ {} MORE", windows.len() - fit);
        c.text(x, ry + 8.0 * f, w, &text, caps(cx, p.dim));
    }
}

/// The hatch: a door with the parked windows behind it.
fn hatch(c: &mut Canvas, cx: &Ctx, g: &Geo, wallpaper: bool) {
    let (m, p, s, f) = (cx.m, cx.p, cx.s, g.f);
    let w = (g.w * 0.18).min(360.0 * f);
    let ah = (g.h * 0.34).min(380.0 * f);
    let ay = 28.0 * f;
    let x = (g.w * 0.59 - w / 2.0).round();
    let y = (g.h * 0.49 - ah / 2.0 - ay).round();
    let parked = parked(cx);
    scrim(c, cx, wallpaper, x, y, w, ay + ah + 88.0 * f);
    let style = Style::new(Face::Mono, s.sm, p.signal).tracked(0.08);
    c.text(x, y + 8.0 * f, w * 0.4, "HATCH", style);
    let count = match parked.len() {
        0 => "EMPTY".to_string(),
        n => format!("{n} PARKED"),
    };
    let style = Style::new(Face::Mono, s.xs, p.dim).right();
    c.text(x + w, y + 8.0 * f, w * 0.55, &count, style);
    let top = y + ay;
    c.fill(x, top, w, ah, p.bg);
    c.frame(x, top, w, ah, if m.hatch_open { p.signal } else { p.dim });
    let area = ay + ah + 38.0 * f;
    c.hit(x, y, w, area, Target::Action(Action::ToggleHatch));
    if m.hatch_open {
        // The doors have retracted into the frame.
        for lx in [x + 5.0 * f, x + w - 10.0 * f] {
            c.fill(lx, top + 5.0 * f, 5.0 * f, ah - 10.0 * f, p.surface);
            c.frame(lx, top + 5.0 * f, 5.0 * f, ah - 10.0 * f, p.grid);
        }
        inside(c, cx, &parked, x, top, w, ah);
    } else {
        let inset = 5.0 * f;
        leaves(
            c,
            cx,
            x + inset,
            top + inset,
            w - 2.0 * inset,
            ah - 2.0 * inset,
        );
    }
    corners(c, x, top, w, ah, p.signal);

    let by = top + ah + 8.0 * f;
    let (bh, open) = (30.0 * f, m.hatch_open);
    c.fill(x, by, w, bh, if open { p.signal } else { p.bg });
    c.frame(x, by, w, bh, p.signal);
    let text = if open {
        "CLOSE SCRATCH SPACE"
    } else {
        "OPEN SCRATCH SPACE"
    };
    let style = Style::new(Face::Mono, s.xs, if open { p.bg } else { p.text });
    c.text(
        x + w / 2.0,
        by + bh / 2.0,
        w - 12.0 * f,
        text,
        style.center(),
    );
    let hints = [
        key_for(cx, &Action::ToggleHatch).map(|k| format!("{k} · toggle")),
        key_for(cx, &Action::ParkWindow).map(|k| format!("{k} · park window")),
    ];
    let mut hy = top + ah + 54.0 * f;
    for hint in hints.iter().flatten() {
        let style = Style::new(Face::Mono, s.xs, p.dim).center();
        c.text(x + w / 2.0, hy, w + 40.0 * f, hint, style);
        hy += 20.0 * f;
    }
}

fn row_apps<'a>(cx: &Ctx<'a>) -> Vec<&'a App> {
    let pinned = &cx.m.config.desktop.apps;
    if pinned.is_empty() {
        // Already ordered by use.
        cx.m.apps.iter().take(12).collect()
    } else {
        pinned
            .iter()
            .filter_map(|id| cx.m.apps.iter().find(|a| &a.id == id))
            .take(16)
            .collect()
    }
}

/// Apps along the bottom, then the way to all others.
fn app_row(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let f = s.factor;
    c.fill(x, y, w, h, p.bg);
    c.hline(x, y, w, p.grid);
    let more = (104.0 * f).min(w * 0.3);
    let apps = row_apps(cx);
    let fit = ((w - more - 8.0 * f) / (140.0 * f)).max(0.0) as usize;
    let n = apps.len().min(fit);
    let pitch = if n > 0 {
        (w - more - 8.0 * f) / n as f32
    } else {
        0.0
    };
    let tile = (164.0 * f).min(pitch - 6.0 * f);
    let (ty, th) = (y + 4.0 * f, h - 4.0 * f);
    let owner = |win: &WindowInfo| app_for(&m.apps, &win.app_id).map(|a| a.id.as_str());
    let focused = focused_window(m).and_then(owner);
    for (i, app) in apps.iter().take(n).enumerate() {
        let tx = x + i as f32 * (tile + 6.0 * f);
        let current = focused == Some(app.id.as_str());
        let running = m.windows.iter().any(|w| owner(w) == Some(app.id.as_str()));
        if current {
            c.fill(tx, ty, tile, th, p.surface2);
        }
        let icon = (24.0 * f).round();
        app_icon(
            c,
            cx,
            app.icon.as_deref(),
            &app.name,
            tx + 10.0 * f,
            ty + (th - icon) / 2.0,
            icon,
        );
        let color = if current { p.link } else { p.text };
        c.text(
            tx + 43.0 * f,
            ty + th / 2.0,
            tile - 51.0 * f,
            &app.name,
            body(cx, s.sm).color(color),
        );
        let line = y + h - 2.0 * f;
        if current {
            c.fill(tx + 8.0 * f, line, tile - 16.0 * f, 2.0 * f, p.link);
        } else if running {
            let mark = 14.0 * f;
            c.fill(tx + (tile - mark) / 2.0, line, mark, 2.0 * f, p.dim);
        }
        let launch = Target::Action(Action::LaunchApp(app.id.clone()));
        c.hit(tx, y, tile, h, launch);
    }
    let mx = x + w - more;
    c.fill(mx, ty, more, th, p.bg);
    c.frame(mx, ty, more, th, p.grid);
    let style = Style::new(Face::Mono, s.xs, p.signal).center();
    c.text(
        mx + more / 2.0,
        ty + th / 2.0,
        more - 8.0,
        "ALL APPS  ↗",
        style,
    );
    c.hit(
        mx,
        ty,
        more,
        th,
        Target::Action(Action::Panel(Panel::Launcher)),
    );
}

/// The approved composition, placed by shares of the output.
fn design(c: &mut Canvas, cx: &Ctx, g: &Geo, wallpaper: bool) {
    let (p, s, f) = (cx.p, cx.s, g.f);
    if !wallpaper {
        lit_segments(c, cx, g);
    }
    gauges(c, cx, g, wallpaper);
    header(c, cx, g, wallpaper);
    active(c, cx, g, wallpaper);
    stations(c, cx, g);
    if !g.compact {
        let style = Style::new(Face::Mono, s.xs, p.dim).tracked(0.08);
        let text = "WORKSPACES / CLICK TO SWITCH";
        let (x, y, w) = (g.w * 0.055, g.h * 0.846, g.w * 0.2);
        scrim(c, cx, wallpaper, x, y - 4.0 * f, w * 0.7, 8.0 * f);
        c.text(x, y, w, text, style);
        let (x, y) = (g.w * 0.69, g.h * 0.105);
        scrim(c, cx, wallpaper, x, y, g.column_width(), g.h * 0.085);
        cores(c, cx, g);
    }
    hatch(c, cx, g, wallpaper);
    let (x, y, w) = (g.w * 0.69, (g.h * 0.27).round(), g.column_width());
    let tall = if cx.m.media.is_some() { 250.0 } else { 128.0 };
    scrim(c, cx, wallpaper, x, y, w, tall * f);
    let used = now_playing(c, cx, x, y, w) + 24.0 * f;
    let used = used + quick_buttons(c, cx, x, y + used, w);
    if !g.compact {
        let top = (g.h * 0.66).round().max(y + used + 16.0 * f);
        let mut ww = g.w * 0.24;
        if g.w > g.h * 2.0 {
            ww = ww.min(420.0 * f);
        }
        let room = g.h * 0.79 - 8.0 * f - top;
        scrim(c, cx, wallpaper, g.w * 0.70, top, ww, room - 12.0 * f);
        open_windows(c, cx, g.w * 0.70, top, ww, room);
    }
    let (ax, ay, aw, ah) = g.apps();
    scrim(c, cx, wallpaper, ax, ay, aw, ah);
    app_row(c, cx, ax, ay, aw, ah);
}

/// One column for outputs too small for the composition; blocks that do not
/// fit are left out.
fn narrow(c: &mut Canvas, cx: &Ctx, g: &Geo, wallpaper: bool) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let row = s.row as f32;
    let margin = (g.w.min(g.h) * 0.045).clamp(12.0, 48.0).round();
    let w = (g.w - 2.0 * margin).clamp(1.0, 760.0 * s.factor);
    let x = (g.w - w) / 2.0;
    let top = if g.bar_top { g.bar } else { 0.0 } + margin;
    let mut bottom = g.h - if g.bar_top { 0.0 } else { g.bar } - margin;
    let app_h = (48.0 * s.factor).round();
    if bottom - top > app_h * 3.0 {
        bottom -= app_h;
        app_row(c, cx, x, bottom, w, app_h);
        bottom -= 12.0;
    }
    let mut y = top;
    if y + row * 2.0 <= bottom {
        scrim(c, cx, wallpaper, x, y, w, row * 2.0);
        let ws = current_workspace(cx).map_or_else(|| "--".into(), |ws| label(cx, ws));
        let big = Style::new(Face::Thin, row * 1.6, p.text);
        let used = c.text(x, y + row, w * 0.3, &ws, big);
        let title = focused_window(m).map_or("No windows here", |w| w.title.as_str());
        c.text(
            x + used + 16.0,
            y + row,
            w - used - 16.0,
            title,
            body(cx, s.lg),
        );
        y += row * 2.2;
    }
    let ids = workspace_ids(m);
    let per = ids.len().clamp(1, ((w / 64.0) as usize).max(1));
    let cw = ((w - 6.0 * (per as f32 - 1.0)) / per as f32).min(90.0);
    let ch = 52.0 * s.factor;
    let lines = ids.len().div_ceil(per).min(2);
    for (i, &ws) in ids.iter().take(per * lines).enumerate() {
        let bx = x + (i % per) as f32 * (cw + 6.0);
        let by = y + (i / per) as f32 * (ch + 10.0);
        if by + ch <= bottom {
            card(c, cx, ws, bx, by, cw, ch);
        }
    }
    y += lines as f32 * (ch + 10.0) + 12.0;
    let hatch_h = row * 1.6;
    if y + hatch_h <= bottom {
        c.fill(x, y, w, hatch_h, p.bg);
        c.frame(x, y, w, hatch_h, p.dim);
        corners(c, x, y, w, hatch_h, p.signal);
        let text = format!(
            "SCRATCH SPACE  ·  {} PARKED  ·  {}",
            parked(cx).len(),
            if m.hatch_open { "CLOSE" } else { "OPEN" }
        );
        let style = Style::new(Face::Mono, s.xs, p.text).center();
        c.text(x + w / 2.0, y + hatch_h / 2.0, w - 16.0, &text, style);
        c.hit(x, y, w, hatch_h, Target::Action(Action::ToggleHatch));
        y += hatch_h + 16.0;
    }
    let play_h = if m.media.is_some() { 140.0 } else { 28.0 } * s.factor;
    if y + play_h <= bottom {
        y += now_playing(c, cx, x, y, w) + 16.0;
    }
    if y + 73.0 * s.factor <= bottom {
        y += quick_buttons(c, cx, x, y, w) + 16.0;
    }
    open_windows(c, cx, x, y, w, bottom - y);
}
