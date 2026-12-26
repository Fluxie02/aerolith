//! Every workspace as a miniature of its output.

use super::{Ctx, app_icon, body, caps};
use crate::canvas::{Canvas, Style};
use crate::launcher::app_for;
use crate::text::Face;
use crate::ui::{id, workspace_ids};
use crate::{PanelView, Target, metrics};
use aerolith_types::{Rect, WindowInfo};

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, view: &PanelView, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let ids = workspace_ids(m);
    let top = metrics::header(s);
    let (x0, aw) = (28.0, w - 56.0);
    let ah = h - top - metrics::footer(s);
    let aspect = m
        .outputs
        .iter()
        .find(|o| o.focused)
        .or_else(|| m.outputs.first())
        .map_or(16.0 / 9.0, |o| o.rect.w as f32 / o.rect.h.max(1) as f32);
    let columns = metrics::overview_columns(ids.len(), aw, ah, aspect);
    let lines = ids.len().div_ceil(columns).max(1);
    let gap = 12.0;
    let tw = (aw - gap * (columns as f32 - 1.0)) / columns as f32;
    let title_h = (s.row as f32 * 0.9).round();
    // No taller than the miniature needs.
    let th = ((ah - 12.0 - gap * (lines as f32 - 1.0)) / lines as f32)
        .min((tw - 16.0) / aspect.max(0.2) + title_h + 12.0);
    let used = th * lines as f32 + gap * (lines as f32 - 1.0);
    let y0 = top + ((ah - used) / 2.0).max(4.0);

    for (i, &ws) in ids.iter().enumerate() {
        let x = x0 + (i % columns) as f32 * (tw + gap);
        let y = y0 + (i / columns) as f32 * (th + gap);
        if tw < 24.0 || th < title_h + 12.0 {
            continue;
        }
        let selected = view.ws == ws;
        let info = m.workspaces.iter().find(|w| w.id == ws);
        let windows: Vec<&WindowInfo> = m
            .windows
            .iter()
            .filter(|w| w.workspace == Some(ws))
            .collect();
        c.fill(x, y, tw, th, p.bg);
        c.frame(x, y, tw, th, if selected { p.signal } else { p.grid });
        if selected {
            c.frame(x + 1.0, y + 1.0, tw - 2.0, th - 2.0, p.signal);
        }
        c.hit(
            x,
            y,
            tw,
            th,
            Target::Ui(id::make(id::WORKSPACE, ws as usize, 0)),
        );
        let name = match info {
            Some(i) if i.name != ws.to_string() => format!("{ws}  {}", i.name.to_uppercase()),
            _ => format!("WORKSPACE {ws}"),
        };
        let count = match windows.len() {
            0 => "EMPTY".to_string(),
            1 => "1 WINDOW".to_string(),
            n => format!("{n} WINDOWS"),
        };
        let used = c.text(
            x + tw - 10.0,
            y + title_h / 2.0 + 2.0,
            tw * 0.4,
            &count,
            caps(cx, p.dim).right(),
        );
        let focused = info.is_some_and(|i| i.focused);
        c.text(
            x + 10.0,
            y + title_h / 2.0 + 2.0,
            tw - used - 30.0,
            &name,
            Style::new(Face::Mono, s.sm, if focused { p.signal } else { p.text }).tracked(0.08),
        );

        // The output, scaled into the tile.
        let output = info
            .and_then(|i| m.outputs.iter().find(|o| o.name == i.output))
            .or_else(|| m.outputs.iter().find(|o| o.focused))
            .or_else(|| m.outputs.first())
            .map_or(Rect::new(0, 0, 1920, 1080), |o| o.rect);
        let (ox, oy, ow, oh) = (
            output.x as f32,
            output.y as f32,
            output.w.max(1) as f32,
            output.h.max(1) as f32,
        );
        let inner = (x + 8.0, y + title_h + 4.0, tw - 16.0, th - title_h - 12.0);
        let k = (inner.2 / ow).min(inner.3 / oh).max(0.0);
        let sx = inner.0 + (inner.2 - ow * k) / 2.0;
        let sy = inner.1 + (inner.3 - oh * k) / 2.0;
        // The screen itself, so that positions can be read.
        c.frame(sx, sy, ow * k, oh * k, p.grid.alpha(120));
        for (n, win) in windows.iter().enumerate().take(24) {
            let (mut wx, mut wy, mut ww, mut wh) = if win.rect.w > 0 && win.rect.h > 0 {
                (
                    sx + (win.rect.x as f32 - ox) * k,
                    sy + (win.rect.y as f32 - oy) * k,
                    win.rect.w as f32 * k,
                    win.rect.h as f32 * k,
                )
            } else {
                // Not placed yet: cascade.
                let d = n as f32 * 10.0;
                (sx + d, sy + d, ow * k * 0.5, oh * k * 0.5)
            };
            // Keep it on the miniature.
            let (right, bottom) = (sx + ow * k, sy + oh * k);
            wx = wx.clamp(sx, (right - 8.0).max(sx));
            wy = wy.clamp(sy, (bottom - 8.0).max(sy));
            ww = ww.min(right - wx);
            wh = wh.min(bottom - wy);
            let (wx, wy, ww, wh) = (wx + 1.0, wy + 1.0, ww - 2.0, wh - 2.0);
            if ww < 4.0 || wh < 4.0 {
                continue;
            }
            let chosen = view.win == Some(win.id);
            c.fill(wx, wy, ww, wh, if chosen { p.surface2 } else { p.surface });
            let edge = if chosen {
                p.signal
            } else if win.focused {
                p.link
            } else {
                p.grid
            };
            c.frame(wx, wy, ww, wh, edge);
            if chosen {
                c.frame(wx + 1.0, wy + 1.0, ww - 2.0, wh - 2.0, edge);
            }
            c.hit(
                wx,
                wy,
                ww,
                wh,
                Target::Ui(id::make(id::WINDOW, ws as usize, n)),
            );
            let app = app_for(&m.apps, &win.app_id);
            let label = if win.title.is_empty() {
                &win.app_id
            } else {
                &win.title
            };
            let icon = 32.0_f32.min(ww - 8.0).min(wh - 8.0).floor();
            let with_title = wh > icon + s.sm * 2.0 + 12.0 && ww > 48.0;
            if icon >= 12.0 {
                let iy = if with_title {
                    wy + wh / 2.0 - icon / 2.0 - s.sm * 0.8
                } else {
                    wy + (wh - icon) / 2.0
                };
                app_icon(
                    c,
                    cx,
                    app.and_then(|a| a.icon.as_deref()),
                    app.map_or(win.app_id.as_str(), |a| a.name.as_str()),
                    wx + (ww - icon) / 2.0,
                    iy,
                    icon,
                );
                if with_title {
                    c.text(
                        wx + ww / 2.0,
                        iy + icon + s.sm,
                        ww - 10.0,
                        label,
                        body(cx, s.sm).center(),
                    );
                }
            }
            if chosen && ww > 40.0 && wh > 28.0 {
                let b = 20.0;
                let (bx, by) = (wx + ww - b - 3.0, wy + 3.0);
                c.fill(bx, by, b, b, p.bg);
                c.frame(bx, by, b, b, p.critical);
                c.line(
                    (bx + 6.0, by + 6.0),
                    (bx + b - 6.0, by + b - 6.0),
                    1.5,
                    p.critical,
                );
                c.line(
                    (bx + b - 6.0, by + 6.0),
                    (bx + 6.0, by + b - 6.0),
                    1.5,
                    p.critical,
                );
                c.hit(
                    bx,
                    by,
                    b,
                    b,
                    Target::Ui(id::make(id::CLOSE_WINDOW, ws as usize, n)),
                );
            }
        }
    }
}
