//! The bar: workspaces and focused window on the left, status on the right.

use super::{Ctx, app_name, body, caps, clock, date, focused_window, mono};
use crate::canvas::{Canvas, Style};
use crate::text::Face;
use crate::theme::Rgba;
use crate::ui::workspace_ids;
use crate::{Hit, Target, rows};
use aerolith_config::BarEdge;
use aerolith_types::{Action, Panel, Rect, WorkspaceId, WorkspaceInfo};
use std::borrow::Cow;

struct Item<'a> {
    /// Lower is dropped first when space runs out; the clock is 100.
    keep: u8,
    label: Cow<'a, str>,
    value: Cow<'a, str>,
    color: Rgba,
    /// Filled with `color`, the text in the background colour.
    chip: bool,
    click: Option<Action>,
    /// What the scroll wheel does here.
    wheel: Option<Target>,
}

fn item<'a>(
    keep: u8,
    label: &'a str,
    value: impl Into<Cow<'a, str>>,
    color: Rgba,
    click: Option<Panel>,
) -> Item<'a> {
    Item {
        keep,
        label: label.into(),
        value: value.into(),
        color,
        chip: false,
        click: click.map(Action::Panel),
        wheel: None,
    }
}

/// A warning that must catch the eye.
fn chip(keep: u8, value: &str, color: Rgba, click: Option<Panel>) -> Item<'_> {
    Item {
        chip: true,
        ..item(keep, "", value, color, click)
    }
}

/// The right side, in the order shown.
fn status<'a>(cx: &Ctx<'a>) -> Vec<Item<'a>> {
    let (m, p) = (cx.m, cx.p);
    let bar = &m.config.bar;
    let mut v = Vec::new();
    if !m.config_errors.is_empty() {
        let open = Some(Panel::Settings);
        v.push(chip(90, "Config problem", p.caution, open));
    }
    if m.screen_shared {
        v.push(chip(95, "Screen shared", p.critical, None));
    }
    if m.audio.as_ref().is_some_and(|a| a.mic_in_use) {
        let open = Some(Panel::Controls);
        v.push(chip(94, "Mic in use", p.caution, open));
    }
    if bar.media
        && let Some(media) = &m.media
    {
        let label = if media.playing { "PLAYING" } else { "PAUSED" };
        v.push(Item {
            click: Some(Action::MediaPlayPause),
            ..item(30, label, &media.title, p.text, None)
        });
    }
    if bar.telemetry {
        let text = m.telemetry.as_ref().map_or("N/A".into(), |t| {
            format!("{:.0}% · {}", t.cpu, rows::kib(t.mem_used_kib))
        });
        v.push(item(10, "CPU", text, p.text, Some(Panel::System)));
    }
    if bar.network
        && let Some(n) = &m.network
    {
        let (text, color) = match &n.ssid {
            _ if n.wired => ("Wired", p.text),
            Some(ssid) => (ssid.as_str(), p.text),
            None if n.wifi_enabled == Some(false) => ("Wi-Fi off", p.caution),
            None => ("Offline", p.caution),
        };
        v.push(item(40, "NET", text, color, Some(Panel::Controls)));
    }
    if bar.bluetooth
        && let Some(b) = &m.bluetooth
        && b.enabled
    {
        let connected: Vec<_> = b.devices.iter().filter(|d| d.connected).collect();
        let text: Cow<str> = match connected.as_slice() {
            [] => "On".into(),
            [d] => d.name.as_str().into(),
            more => format!("{} devices", more.len()).into(),
        };
        v.push(item(20, "BT", text, p.text, Some(Panel::Controls)));
    }
    if bar.audio
        && let Some(a) = &m.audio
    {
        let (text, color) = if a.muted {
            ("Muted".into(), p.caution)
        } else {
            (format!("{}%", a.volume), p.text)
        };
        v.push(Item {
            wheel: Some(Target::Scroll(Action::Volume(5), Action::Volume(-5))),
            ..item(80, "VOL", text, color, Some(Panel::Controls))
        });
    }
    if bar.battery
        && let Some(b) = &m.battery
    {
        let color = match b.percent {
            ..=10 if !b.charging => p.critical,
            ..=20 if !b.charging => p.caution,
            _ => p.text,
        };
        let text = format!("{}%{}", b.percent, if b.charging { " +" } else { "" });
        v.push(item(70, "BAT", text, color, Some(Panel::Controls)));
    }
    let open = Some(Panel::Notifications);
    if m.do_not_disturb {
        v.push(item(60, "", "Do not disturb", p.dim, open));
    } else if !m.history.is_empty() {
        let n = m.history.len().to_string();
        v.push(item(60, "NOTICES", n, p.signal, open));
    }
    let time = clock(&m.time, bar.clock_24h, bar.seconds);
    v.push(Item {
        label: date(&m.time, true).to_uppercase().into(),
        ..item(100, "", time, p.text, open)
    });
    v
}

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    // Clicks and the wheel on empty bar do nothing to what is behind.
    c.hits.push(Hit {
        rect: Rect::new(0, 0, w as i32, h as i32),
        target: Target::Block,
    });
    c.fill(0.0, 0.0, w, h, p.bg);
    let edge = if m.config.bar.edge == BarEdge::Top {
        h - 1.0
    } else {
        0.0
    };
    c.hline(0.0, edge, w, p.grid);
    let mid = h / 2.0;

    // The mark opens search: a diamond outline, and the name where it fits.
    let (mx, r) = (18.0, 6.0);
    let points = [(mx, mid - r), (mx + r, mid), (mx, mid + r), (mx - r, mid)];
    for i in 0..4 {
        c.line(points[i], points[(i + 1) % 4], 2.0, p.dim);
    }
    let mut mark = 32.0;
    if w >= 1500.0 * s.factor {
        let style = Style::new(Face::Strong, s.xs, p.text).tracked(0.2);
        mark += c.text(mx + 11.0, mid, 140.0 * s.factor, "AEROLITH", style) + 8.0;
    }
    let search = Target::Action(Action::Panel(Panel::Launcher));
    c.hit(0.0, 0.0, mark, h, search);
    c.vline(mark + 4.0, 7.0, h - 14.0, p.grid);

    let mut x = mark + 12.0;
    let here: Vec<&WorkspaceInfo> = m
        .workspaces
        .iter()
        .filter(|ws| ws.output == cx.job.output)
        .collect();
    let ids: Vec<WorkspaceId> = if here.is_empty() {
        workspace_ids(m)
    } else {
        here.iter().map(|w| w.id).collect()
    };
    let box_h = h - 6.0;
    let name_style = mono(s.sm, p.dim).center();
    // Boxes that leave too little for the rest are left out.
    let mut boxes = Vec::new();
    let mut end = x;
    for id in ids {
        let info = m.workspaces.iter().find(|w| w.id == id);
        let name = info.map_or_else(|| id.to_string(), |w| w.name.clone());
        let width = (c.measure(&name, name_style, 96.0 * s.factor) + 16.0).max(box_h + 2.0);
        if end + width > w * 0.6 {
            break;
        }
        end += width + 2.0;
        boxes.push((id, info, name, width));
    }
    // The wheel over the group switches workspaces; boxes are on top of it.
    c.hit(
        x,
        0.0,
        end - x,
        h,
        Target::Scroll(Action::WorkspacePrevious, Action::WorkspaceNext),
    );
    for (id, info, name, bw) in boxes {
        let count = info.map_or_else(
            || m.windows.iter().filter(|w| w.workspace == Some(id)).count(),
            |w| w.windows,
        );
        let (focused, visible, urgent) =
            info.map_or((false, false, false), |w| (w.focused, w.visible, w.urgent));
        let y = 3.0;
        let ink = if focused {
            c.fill(x, y, bw, box_h, p.surface2);
            c.frame(x, y, bw, box_h, if urgent { p.critical } else { p.signal });
            p.signal
        } else if urgent {
            c.frame(x, y, bw, box_h, p.critical);
            p.critical
        } else {
            if visible {
                c.frame(x, y, bw, box_h, p.grid);
            }
            if count > 0 { p.text } else { p.dim }
        };
        let text_mid = y + box_h / 2.0 - if count > 0 { 2.0 } else { 0.0 };
        c.text(
            x + bw / 2.0,
            text_mid,
            bw - 4.0,
            &name,
            name_style.color(ink),
        );
        let dots = count.min(4);
        let dw = dots as f32 * 5.0 - 2.0;
        for d in 0..dots {
            let dx = x + (bw - dw) / 2.0 + d as f32 * 5.0;
            c.fill(dx, y + box_h - 5.0, 3.0, 2.0, ink);
        }
        c.hit(x, 0.0, bw, h, Target::Action(Action::Workspace(id)));
        x += bw + 2.0;
    }
    x += 6.0;
    c.vline(x, 8.0, h - 16.0, p.grid);
    x += 10.0;

    // Right side: drop the least important until it fits.
    let label_style = caps(cx, p.dim);
    // Mono capitals and figures, as on an instrument; titles stay readable.
    let value_style = mono(s.sm, p.text);
    let clock_style = mono(s.md, p.text);
    let style_of = |i: &Item| {
        if i.keep >= 100 {
            clock_style
        } else {
            value_style
        }
    };
    let max_value = 180.0 * s.factor;
    let gap = 18.0;
    let room = (w - x - 8.0).max(0.0);
    // Leave room for a little of the title where the bar is wide.
    let title_room = if w >= 900.0 { 200.0 } else { 0.0 };
    let span = |label: f32, value: f32| label + value + if label > 0.0 { 6.0 } else { 0.0 };
    // Each item with the widths of its label and value.
    let mut items: Vec<(Item, f32, f32)> = status(cx)
        .into_iter()
        .map(|i| {
            let label = c.measure(&i.label, label_style, max_value);
            let value = c.measure(&i.value, style_of(&i), max_value);
            (i, label, value)
        })
        .collect();
    while items.len() > 1
        && items.iter().map(|i| span(i.1, i.2) + gap).sum::<f32>() + title_room > room
    {
        let Some((n, keep)) = (items.iter().map(|i| i.0.keep).enumerate()).min_by_key(|i| i.1)
        else {
            break;
        };
        // The date goes after the extras, before what matters.
        match items.last_mut() {
            Some((clock, width, _)) if keep >= 50 && !clock.label.is_empty() => {
                clock.label = "".into();
                *width = 0.0;
            }
            _ => {
                items.remove(n);
            }
        }
    }

    let mut right = w - 12.0;
    for (i, lw, vw) in items.iter().rev() {
        let (lw, inner) = (*lw, span(*lw, *vw));
        let left = right - inner;
        if left < x {
            break;
        }
        let mut tx = left;
        if i.chip {
            c.fill(left - 6.0, 5.0, inner + 12.0, h - 10.0, i.color);
        }
        if lw > 0.0 {
            c.text(tx, mid + 0.5, lw + 1.0, &i.label, label_style);
            tx += lw + 6.0;
        }
        if i.keep >= 100 {
            // A rule sets the date and time apart.
            c.vline(left - gap / 2.0, 7.0, h - 14.0, p.grid);
        }
        let color = if i.chip { p.bg } else { i.color };
        let room = inner - (tx - left) + 1.0;
        c.text(tx, mid, room, &i.value, style_of(i).color(color));
        // The click target lies over the wheel's.
        let click = i.click.clone().map(Target::Action);
        for t in i.wheel.clone().into_iter().chain(click) {
            c.hit(left - 8.0, 0.0, inner + 16.0, h, t);
        }
        right = left - gap;
    }

    // What is left is for the focused window.
    let free = right - x - 8.0;
    let on_this_output = focused_window(m).filter(|win| {
        m.workspaces
            .iter()
            .find(|ws| Some(ws.id) == win.workspace)
            .is_none_or(|ws| ws.output == cx.job.output || here.is_empty())
    });
    if m.config.bar.window_title
        && free > 60.0
        && let Some(win) = on_this_output
    {
        let app = app_name(m, win).to_uppercase();
        let width = (free * 0.35).min(160.0 * s.factor);
        let used = c.text(x, mid + 0.5, width, &app, caps(cx, p.link));
        let tx = x + used + 10.0;
        c.text(tx, mid, right - tx - 8.0, &win.title, body(cx, s.sm));
    }
}
