//! The desktop behind all windows: a start screen made of real state.

use super::{Ctx, action, app_icon, body, button, caps, corners, focused_window};
use crate::Target;
use crate::canvas::{Canvas, Op, Style};
use crate::launcher::app_for;
use crate::text::Face;
use crate::ui::workspace_ids;
use aerolith_config::BarEdge;
use aerolith_types::{Action, App, Panel, WindowInfo, WorkspaceId};

/// The part of the output that the bar leaves free.
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    c.fill(0.0, 0.0, w, h, p.bg);
    let pictured = m
        .config
        .desktop
        .wallpaper
        .as_deref()
        .and_then(|path| c.images.wallpaper(path, c.px(w) as u32, c.px(h) as u32));
    let wallpaper = pictured.is_some();
    if let Some(img) = pictured {
        c.ops.push(Op::Image { img, x: 0, y: 0 });
    }
    let bar = if m.config.bar.enabled {
        (s.bar as f32).min(h)
    } else {
        0.0
    };
    let top = if m.config.bar.edge == BarEdge::Top {
        bar
    } else {
        0.0
    };
    let margin = (w.min(h) * 0.045).clamp(12.0, 64.0).round();
    let area = Area {
        x: margin,
        y: top + margin,
        w: (w - 2.0 * margin).max(1.0),
        h: (h - bar - 2.0 * margin).max(1.0),
    };
    if area.w >= 1100.0 * s.factor && area.h >= 560.0 * s.factor && w > h {
        wide(c, cx, &area, wallpaper);
    } else {
        compact(c, cx, &area, wallpaper);
    }
}

/// Darkens the picture behind a block of text.
fn scrim(c: &mut Canvas, cx: &Ctx, wallpaper: bool, x: f32, y: f32, w: f32, h: f32) {
    if wallpaper {
        c.fill(x - 12.0, y - 12.0, w + 24.0, h + 24.0, cx.p.bg.alpha(214));
    }
}

/// The same behind the ring, in its shape.
fn scrim_disc(c: &mut Canvas, cx: &Ctx, wallpaper: bool, x: f32, y: f32, r: f32) {
    if wallpaper {
        let r = r + 20.0;
        c.circle(x, y, r / 2.0, r, cx.p.bg.alpha(214));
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

fn station(c: &mut Canvas, cx: &Ctx, ws: WorkspaceId, x: f32, y: f32, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let info = cx.m.workspaces.iter().find(|i| i.id == ws);
    let count = windows_on(cx, ws);
    let active = current_workspace(cx) == Some(ws);
    let urgent = info.is_some_and(|i| i.urgent);
    let (fill, ink, sub) = if active {
        (p.signal, p.bg, p.bg)
    } else {
        (p.surface, p.text, p.dim)
    };
    c.fill(x, y, w, h, fill);
    let edge = if urgent {
        p.critical
    } else if count > 0 {
        p.dim
    } else {
        p.grid
    };
    c.frame(x, y, w, h, edge);
    if urgent {
        c.frame(x + 1.0, y + 1.0, w - 2.0, h - 2.0, p.critical);
    }
    let name = info.map_or_else(|| ws.to_string(), |i| i.name.clone());
    c.text(
        x + w / 2.0,
        y + h * 0.36,
        w - 8.0,
        &name,
        Style::new(Face::Strong, s.lg, ink).center(),
    );
    let text = match (urgent, count) {
        (true, _) => "urgent".to_string(),
        (false, 0) => "empty".to_string(),
        (false, 1) => "1 window".to_string(),
        (false, n) => format!("{n} windows"),
    };
    c.text(
        x + w / 2.0,
        y + h * 0.74,
        w - 4.0,
        &text,
        Style::new(Face::Mono, s.xs, sub).center(),
    );
    c.hit(x, y, w, h, Target::Action(Action::Workspace(ws)));
}

/// The ring: one segment and station per workspace.
fn ring(c: &mut Canvas, cx: &Ctx, ox: f32, oy: f32, r: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let ids = workspace_ids(m);
    let ids = &ids[..ids.len().min(12)];
    let n = ids.len().max(1) as f32;
    let step = 360.0 / n;
    let current = current_workspace(cx);
    c.circle(ox, oy, r, 1.0, p.grid);
    c.circle(ox, oy, r - 14.0, 1.0, p.grid.alpha(110));
    for (i, &ws) in ids.iter().enumerate() {
        let mid = i as f32 * step;
        let count = windows_on(cx, ws);
        // Occupancy is the weight of the segment.
        let width = 2.0 + (count.min(4) as f32) * 2.5;
        let urgent = m.workspaces.iter().any(|w| w.id == ws && w.urgent);
        let color = if urgent {
            p.critical
        } else if current == Some(ws) {
            p.signal
        } else if count > 0 {
            p.dim
        } else {
            p.grid
        };
        c.arc(
            ox,
            oy,
            r,
            width,
            mid - step / 2.0 + 2.0,
            mid + step / 2.0 - 2.0,
            color,
        );
    }
    let bw = (78.0 * s.factor)
        .min(std::f32::consts::TAU * r / n - 8.0)
        .max(40.0);
    let bh = 54.0 * s.factor;
    for (i, &ws) in ids.iter().enumerate() {
        let a = (i as f32 * step).to_radians();
        let (x, y) = (ox + r * a.sin(), oy - r * a.cos());
        station(c, cx, ws, x - bw / 2.0, y - bh / 2.0, bw, bh);
    }
}

fn centre(c: &mut Canvas, cx: &Ctx, ox: f32, oy: f32, r: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let current = current_workspace(cx);
    let name = current.map_or_else(
        || "-".to_string(),
        |ws| {
            m.workspaces
                .iter()
                .find(|w| w.id == ws)
                .map_or_else(|| ws.to_string(), |w| w.name.clone())
        },
    );
    c.text(
        ox,
        oy - r * 0.46,
        r,
        "WORKSPACE",
        caps(cx, p.signal).center(),
    );
    let numeric = name.chars().count() <= 2;
    let size = if numeric { r * 0.62 } else { r * 0.26 }.round();
    c.text(
        ox,
        oy - r * 0.13,
        r * 1.3,
        &name,
        Style::new(Face::Display, size, p.text).center(),
    );
    let focused = focused_window(m).filter(|w| w.workspace == current);
    let (app, title) = match focused {
        Some(w) => (
            app_for(&m.apps, &w.app_id)
                .map_or(w.app_id.as_str(), |a| a.name.as_str())
                .to_uppercase(),
            w.title.clone(),
        ),
        None => (String::new(), "No windows here".to_string()),
    };
    c.text(ox, oy + r * 0.27, r * 1.2, &app, caps(cx, p.link).center());
    let color = if focused.is_some() { p.text } else { p.dim };
    c.text(
        ox,
        oy + r * 0.27 + s.md * 1.7,
        r * 1.25,
        &title,
        body(cx, s.lg).color(color).center(),
    );
}

fn key_for(cx: &Ctx, action: &Action) -> Option<String> {
    cx.m.config
        .binds
        .iter()
        .find(|b| &b.action == action)
        .map(|b| b.label.clone())
}

fn parked<'a>(cx: &Ctx<'a>) -> Vec<&'a WindowInfo> {
    cx.m.windows
        .iter()
        .filter(|w| w.workspace.is_none())
        .collect()
}

/// A window's icon and title on one line; click focuses it.
fn window_row(c: &mut Canvas, cx: &Ctx, win: &WindowInfo, x: f32, y: f32, w: f32, h: f32) {
    let (p, s) = (cx.p, cx.s);
    let app = app_for(&cx.m.apps, &win.app_id);
    let name = app.map_or(win.app_id.as_str(), |a| a.name.as_str());
    let size = (h - 12.0).clamp(10.0, 24.0).round();
    if win.focused {
        c.fill(x, y, w, h, p.surface);
        c.fill(x, y, 3.0, h, p.signal);
    }
    app_icon(
        c,
        cx,
        app.and_then(|a| a.icon.as_deref()),
        name,
        x + 8.0,
        y + (h - size) / 2.0,
        size,
    );
    let place = win
        .workspace
        .map_or("parked".to_string(), |n| format!("ws {n}"));
    let used = c.text(
        x + w - 8.0,
        y + h / 2.0,
        w * 0.3,
        &place,
        Style::new(Face::Mono, s.xs, p.dim).right(),
    );
    let tx = x + 18.0 + size;
    let title = if win.title.is_empty() {
        name
    } else {
        &win.title
    };
    c.text(
        tx,
        y + h / 2.0,
        x + w - 18.0 - used - tx,
        title,
        body(cx, s.md),
    );
    c.hline(x, y + h - 1.0, w, p.grid.alpha(120));
    c.hit(x, y, w, h, Target::Action(Action::FocusWindow(win.id)));
}

/// The hatch: a door with the parked windows behind it.
fn hatch(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, h: f32, wallpaper: bool) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    scrim(c, cx, wallpaper, x, y, w, h);
    let inside = parked(cx);
    let head = s.row as f32;
    c.text(x, y + head / 2.0, w * 0.5, "HATCH", caps(cx, p.signal));
    let count = match inside.len() {
        0 => "nothing parked".to_string(),
        n => format!("{n} parked"),
    };
    c.text(
        x + w,
        y + head / 2.0,
        w * 0.5,
        &count,
        caps(cx, p.dim).right(),
    );
    let key = key_for(cx, &Action::ToggleHatch);
    let park = key_for(cx, &Action::ParkWindow);
    let hint_h = if key.is_some() || park.is_some() {
        s.row as f32
    } else {
        0.0
    };
    let door_y = y + head;
    let door_h = (h - head - hint_h).max(20.0);
    c.frame(x, door_y, w, door_h, p.grid);
    corners(c, x, door_y, w, door_h, p.signal);
    c.hit(x, door_y, w, door_h, Target::Action(Action::ToggleHatch));
    let (ix, iy, iw, ih) = (x + 8.0, door_y + 8.0, w - 16.0, door_h - 16.0);
    if m.hatch_open {
        // Open: the doors have slid into the frame.
        c.fill(ix, iy, 6.0, ih, p.surface2);
        c.fill(ix + iw - 6.0, iy, 6.0, ih, p.surface2);
        let rh = s.row as f32 + 4.0;
        let fit = ((ih - rh) / rh).max(0.0) as usize;
        for (i, win) in inside.iter().take(fit).enumerate() {
            window_row(c, cx, win, ix + 14.0, iy + i as f32 * rh, iw - 28.0, rh);
        }
        let more = inside.len().saturating_sub(fit);
        let text = if inside.is_empty() {
            "Open and empty".to_string()
        } else if more > 0 {
            format!("+{more} more")
        } else {
            String::new()
        };
        c.text(
            x + w / 2.0,
            iy + ih - rh / 2.0,
            iw - 32.0,
            &text,
            body(cx, s.sm).color(p.dim).center(),
        );
    } else {
        let half = (iw - 2.0) / 2.0;
        c.fill(ix, iy, half, ih, p.surface);
        c.fill(ix + half + 2.0, iy, half, ih, p.surface);
        c.fill(ix + half, iy, 2.0, ih, p.signal);
        for door in [ix, ix + half + 2.0] {
            c.frame(door + 10.0, iy + 10.0, half - 20.0, ih - 20.0, p.grid);
        }
        // Handles by the seam.
        let hy = iy + ih * 0.42;
        for hx in [ix + half - 14.0, ix + half + 12.0] {
            c.frame(hx, hy, 4.0, ih * 0.16, p.dim);
        }
        let label = match inside.len() {
            0 => "Empty".to_string(),
            n => n.to_string(),
        };
        let size = (ih * 0.14).clamp(s.lg, 56.0).round();
        let (bw, bh) = ((w * 0.5).max(60.0), size * 1.8);
        let by = iy + ih * 0.14;
        c.fill(x + (w - bw) / 2.0, by, bw, bh, p.bg);
        c.frame(x + (w - bw) / 2.0, by, bw, bh, p.grid);
        c.text(
            x + w / 2.0,
            by + bh / 2.0,
            bw - 8.0,
            &label,
            Style::new(Face::Display, size, p.text).center(),
        );
        let open_y = iy + ih - s.row as f32 * 1.2;
        let style = body(cx, s.sm);
        let lw = c.measure("Click to open", style, iw - 24.0) + 24.0;
        c.fill(x + (w - lw) / 2.0, open_y - s.sm, lw, 2.0 * s.sm, p.bg);
        c.text(
            x + w / 2.0,
            open_y,
            iw - 16.0,
            "Click to open",
            body(cx, s.sm).color(p.dim).center(),
        );
    }
    let mut hints = Vec::new();
    if let Some(k) = key {
        hints.push(format!(
            "{k} {}",
            if m.hatch_open { "closes" } else { "opens" }
        ));
    }
    if let Some(k) = park {
        hints.push(format!("{k} parks"));
    }
    if hint_h > 0.0 {
        // Where both do not fit, the first one alone is better than half of two.
        let style = Style::new(Face::Mono, s.xs, p.dim);
        let mut line = hints.join("  ·  ");
        if c.measure(&line, style, 4000.0) > w {
            hints.truncate(1);
            line = hints.join("");
        }
        c.text(
            x + w / 2.0,
            y + h - hint_h / 2.0 + 4.0,
            w,
            &line,
            Style::new(Face::Mono, s.xs, p.dim).center(),
        );
    }
}

/// Returns the height used.
fn now_playing(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, wallpaper: bool) -> f32 {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let row = s.row as f32;
    let h = if m.media.is_some() {
        row * 3.6
    } else {
        row * 1.8
    };
    scrim(c, cx, wallpaper, x, y, w, h);
    c.text(x, y + row * 0.35, w, "NOW PLAYING", caps(cx, p.signal));
    let Some(media) = &m.media else {
        c.text(
            x,
            y + row * 1.2,
            w,
            "Nothing playing",
            body(cx, s.md).color(p.dim),
        );
        return h;
    };
    c.text(
        x,
        y + row * 1.1,
        w,
        &media.title,
        Style::new(Face::Strong, s.lg, p.text),
    );
    let by_line = if media.artist.is_empty() {
        &media.player
    } else {
        &media.artist
    };
    c.text(x, y + row * 1.85, w, by_line, body(cx, s.md).color(p.dim));
    let gap = 6.0;
    let bw = (w - 2.0 * gap) / 3.0;
    let by = y + row * 2.5;
    let play = if media.playing { "Pause" } else { "Play" };
    let buttons = [
        ("Previous", Action::MediaPrevious, media.can_previous),
        (play, Action::MediaPlayPause, true),
        ("Next", Action::MediaNext, media.can_next),
    ];
    for (i, (label, act, can)) in buttons.into_iter().enumerate() {
        if can {
            button(
                c,
                cx,
                x + i as f32 * (bw + gap),
                by,
                bw,
                row,
                label,
                i == 1,
                action(act),
            );
        }
    }
    h
}

fn quick_buttons(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32) -> f32 {
    let h = cx.s.row as f32 + 4.0;
    let gap = 6.0;
    let bw = (w - gap) / 2.0;
    for (i, (label, panel)) in [
        ("Search", Panel::Launcher),
        ("All windows", Panel::Overview),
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

fn open_windows(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, h: f32, wallpaper: bool) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let row = s.row as f32 + 6.0;
    if h < row * 2.0 {
        return;
    }
    let windows: Vec<&WindowInfo> = m.windows.iter().filter(|w| w.workspace.is_some()).collect();
    let mut fit = ((h - row) / row) as usize;
    if windows.len() > fit {
        fit = fit.saturating_sub(1);
    }
    let used = row * (1 + windows.len().min(fit).max(1)) as f32;
    scrim(c, cx, wallpaper, x, y, w, used);
    c.text(
        x,
        y + row / 2.0,
        w * 0.6,
        "OPEN WINDOWS",
        caps(cx, p.signal),
    );
    c.text(
        x + w,
        y + row / 2.0,
        w * 0.4,
        &windows.len().to_string(),
        caps(cx, p.dim).right(),
    );
    c.hline(x, y + row - 1.0, w, p.grid);
    let mut ry = y + row;
    if windows.is_empty() {
        c.text(
            x,
            ry + row / 2.0,
            w,
            "No windows are open",
            body(cx, s.md).color(p.dim),
        );
    }
    for win in windows.iter().take(fit) {
        window_row(c, cx, win, x, ry, w, row);
        ry += row;
    }
    let more = windows.len().saturating_sub(fit);
    if more > 0 {
        button(
            c,
            cx,
            x,
            ry + 4.0,
            w,
            row - 8.0,
            &format!("+{more} more"),
            false,
            action(Action::Panel(Panel::Overview)),
        );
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
fn app_row(c: &mut Canvas, cx: &Ctx, x: f32, y: f32, w: f32, h: f32, wallpaper: bool) {
    let (p, s) = (cx.p, cx.s);
    scrim(c, cx, wallpaper, x, y, w, h);
    c.hline(x, y, w, p.grid);
    let all_w = (110.0 * s.factor).min(w * 0.3);
    let apps = row_apps(cx);
    let icon = (h - 30.0).clamp(20.0, 40.0).round();
    // Names need width; on narrow screens fewer apps are shown.
    let min_tile = 108.0 * s.factor;
    let fit = ((w - all_w - 8.0) / min_tile).max(0.0) as usize;
    let n = apps.len().min(fit);
    let tile = if n > 0 {
        ((w - all_w - 8.0) / n as f32).min(190.0 * s.factor)
    } else {
        0.0
    };
    for (i, app) in apps.iter().take(n).enumerate() {
        let tx = x + i as f32 * tile;
        let running =
            cx.m.windows
                .iter()
                .any(|win| app_for(&cx.m.apps, &win.app_id).is_some_and(|a| a.id == app.id));
        app_icon(
            c,
            cx,
            app.icon.as_deref(),
            &app.name,
            tx + 10.0,
            y + (h - icon) / 2.0,
            icon,
        );
        c.text(
            tx + 18.0 + icon,
            y + h / 2.0,
            tile - icon - 26.0,
            &app.name,
            body(cx, s.md),
        );
        if running {
            c.fill(tx + 10.0, y + h - 5.0, icon, 3.0, p.signal);
        }
        c.hit(
            tx,
            y,
            tile,
            h,
            Target::Action(Action::LaunchApp(app.id.clone())),
        );
    }
    button(
        c,
        cx,
        x + w - all_w,
        y + 10.0,
        all_w,
        h - 20.0,
        "All apps",
        false,
        action(Action::Panel(Panel::Launcher)),
    );
}

fn wide(c: &mut Canvas, cx: &Ctx, a: &Area, wallpaper: bool) {
    let s = cx.s;
    let app_h = (s.row as f32 * 2.0).round();
    let app_y = a.y + a.h - app_h;
    let content_h = app_y - a.y - 24.0;
    let gap = (a.w * 0.035).round();

    let left = (a.w * 0.46).round();
    let station_h = 54.0 * s.factor;
    let r = (left / 2.0 - 48.0 * s.factor)
        .min((content_h - station_h) / 2.0 - 4.0)
        .round();
    let ox = a.x + left / 2.0;
    let oy = a.y + content_h / 2.0;
    scrim_disc(c, cx, wallpaper, ox, oy, r);
    ring(c, cx, ox, oy, r);
    centre(c, cx, ox, oy, r);

    let hw = (a.w * 0.22).round();
    let hx = a.x + left + gap;
    let hh = (content_h * 0.7).min(hw * 1.6).round();
    hatch(c, cx, hx, a.y + (content_h - hh) / 2.0, hw, hh, wallpaper);

    let rx = hx + hw + gap;
    let rw = (a.x + a.w - rx).min(520.0 * s.factor);
    let rx = a.x + a.w - rw;
    let mut y = a.y + 8.0;
    y += now_playing(c, cx, rx, y, rw, wallpaper) + 20.0;
    y += quick_buttons(c, cx, rx, y, rw) + 28.0;
    open_windows(c, cx, rx, y, rw, a.y + content_h - y, wallpaper);

    app_row(c, cx, a.x, app_y, a.w, app_h, wallpaper);
}

/// One column for small and portrait outputs; blocks that do not fit are left out.
fn compact(c: &mut Canvas, cx: &Ctx, a: &Area, wallpaper: bool) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let row = s.row as f32;
    let w = a.w.min(760.0 * s.factor);
    let x = a.x + (a.w - w) / 2.0;
    let app_h = (row * 2.0).round();
    let bottom = if a.h > app_h * 3.0 {
        let y = a.y + a.h - app_h;
        app_row(c, cx, x, y, w, app_h, wallpaper);
        y - 16.0
    } else {
        a.y + a.h
    };
    let mut y = a.y;

    let ring_r = (w / 2.0 - 48.0 * s.factor)
        .min((bottom - a.y) * 0.24)
        .round();
    if ring_r >= 130.0 {
        let (ox, oy) = (x + w / 2.0, y + ring_r + 30.0);
        scrim_disc(c, cx, wallpaper, ox, oy, ring_r);
        ring(c, cx, ox, oy, ring_r);
        centre(c, cx, ox, oy, ring_r);
        y += 2.0 * ring_r + 80.0;
    } else {
        // A strip of stations instead of the ring.
        let ids = workspace_ids(m);
        let per = ids.len().clamp(1, ((w / 64.0) as usize).max(1));
        let bw = ((w - 6.0 * (per as f32 - 1.0)) / per as f32).min(110.0);
        let bh = 50.0 * s.factor;
        let lines = ids.len().div_ceil(per).min(2);
        scrim(c, cx, wallpaper, x, y, w, lines as f32 * (bh + 6.0));
        for (i, &ws) in ids.iter().take(per * lines).enumerate() {
            let (bx, by) = (
                x + (i % per) as f32 * (bw + 6.0),
                y + (i / per) as f32 * (bh + 6.0),
            );
            if by + bh <= bottom {
                station(c, cx, ws, bx, by, bw, bh);
            }
        }
        y += lines as f32 * (bh + 6.0) + 10.0;
        if y + row * 2.0 <= bottom {
            let title = focused_window(m).map_or("No windows here", |w| w.title.as_str());
            scrim(c, cx, wallpaper, x, y, w, row * 1.4);
            c.text(
                x,
                y + row * 0.7,
                w,
                title,
                Style::new(Face::Strong, s.lg, p.text),
            );
            y += row * 1.8;
        }
    }

    let hatch_h = row * 1.8;
    if y + hatch_h <= bottom {
        scrim(c, cx, wallpaper, x, y, w, hatch_h);
        c.fill(x, y, w, hatch_h, p.surface);
        c.frame(x, y, w, hatch_h, p.grid);
        corners(c, x, y, w, hatch_h, p.signal);
        c.text(
            x + 16.0,
            y + hatch_h / 2.0,
            w * 0.2,
            "HATCH",
            caps(cx, p.signal),
        );
        let text = format!(
            "{} parked, {}",
            parked(cx).len(),
            if m.hatch_open { "open" } else { "closed" }
        );
        c.text(
            x + 24.0 + w * 0.2,
            y + hatch_h / 2.0,
            w * 0.5,
            &text,
            body(cx, s.md),
        );
        let key = key_for(cx, &Action::ToggleHatch).unwrap_or_default();
        c.text(
            x + w - 16.0,
            y + hatch_h / 2.0,
            w * 0.25,
            &key,
            Style::new(Face::Mono, s.xs, p.dim).right(),
        );
        c.hit(x, y, w, hatch_h, Target::Action(Action::ToggleHatch));
        y += hatch_h + 20.0;
    }
    let play_h = if m.media.is_some() {
        row * 3.6
    } else {
        row * 1.8
    };
    if y + play_h <= bottom {
        y += now_playing(c, cx, x, y, w, wallpaper) + 16.0;
    }
    if y + (row + 4.0) * 2.0 + 6.0 <= bottom {
        y += quick_buttons(c, cx, x, y, w) + 16.0;
    }
    open_windows(c, cx, x, y, w, bottom - y, wallpaper);
}
