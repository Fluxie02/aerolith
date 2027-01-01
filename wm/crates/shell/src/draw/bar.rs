//! The bar: workspaces and focused window on the left, status on the right.

use super::{Ctx, body, caps, clock, date, focused_window};
use crate::canvas::{Canvas, Style};
use crate::launcher::app_for;
use crate::text::Face;
use crate::theme::Rgba;
use crate::ui::workspace_ids;
use crate::{Target, rows};
use aerolith_config::BarEdge;
use aerolith_types::{Action, Panel, WorkspaceId, WorkspaceInfo};

struct Item {
    /// Lower is dropped first when space runs out.
    keep: u8,
    label: String,
    value: String,
    /// Filled chip in this colour.
    chip: Option<Rgba>,
    color: Rgba,
    targets: Vec<Target>,
}

fn item(
    keep: u8,
    label: &str,
    value: impl Into<String>,
    color: Rgba,
    targets: Vec<Target>,
) -> Item {
    Item {
        keep,
        label: label.into(),
        value: value.into(),
        chip: None,
        color,
        targets,
    }
}

fn open(p: Panel) -> Vec<Target> {
    vec![Target::Action(Action::Panel(p))]
}

fn status(cx: &Ctx, date_shown: bool) -> Vec<Item> {
    let (m, p) = (cx.m, cx.p);
    let bar = &m.config.bar;
    let mut v = Vec::new();
    if !m.config_errors.is_empty() {
        let mut i = item(90, "", "Config problem", p.caution, open(Panel::Settings));
        i.chip = Some(p.caution);
        v.push(i);
    }
    if m.screen_shared {
        let mut i = item(95, "", "Screen shared", p.critical, Vec::new());
        i.chip = Some(p.critical);
        v.push(i);
    }
    if m.audio.as_ref().is_some_and(|a| a.mic_in_use) {
        let mut i = item(94, "", "Mic in use", p.caution, open(Panel::Controls));
        i.chip = Some(p.caution);
        v.push(i);
    }
    if bar.media
        && let Some(media) = &m.media
    {
        v.push(item(
            30,
            if media.playing { "PLAYING" } else { "PAUSED" },
            media.title.clone(),
            p.text,
            vec![Target::Action(Action::MediaPlayPause)],
        ));
    }
    if bar.telemetry {
        let text = m.telemetry.as_ref().map_or("N/A".into(), |t| {
            format!("{:.0}% · {}", t.cpu, rows::kib(t.mem_used_kib))
        });
        v.push(item(10, "CPU", text, p.text, open(Panel::System)));
    }
    if bar.network
        && let Some(n) = &m.network
    {
        let text = if n.wired {
            "Wired".into()
        } else if let Some(ssid) = &n.ssid {
            ssid.clone()
        } else if n.wifi_enabled == Some(false) {
            "Wi-Fi off".into()
        } else {
            "Offline".into()
        };
        let color = if n.wired || n.ssid.is_some() {
            p.text
        } else {
            p.caution
        };
        v.push(item(40, "NET", text, color, open(Panel::Controls)));
    }
    if bar.bluetooth
        && let Some(b) = &m.bluetooth
        && b.enabled
    {
        let connected: Vec<_> = b.devices.iter().filter(|d| d.connected).collect();
        let text = match connected.as_slice() {
            [] => "On".into(),
            [d] => d.name.clone(),
            more => format!("{} devices", more.len()),
        };
        v.push(item(20, "BT", text, p.text, open(Panel::Controls)));
    }
    if bar.audio
        && let Some(a) = &m.audio
    {
        let text = if a.muted {
            "Muted".into()
        } else {
            format!("{}%", a.volume)
        };
        v.push(item(
            80,
            "VOL",
            text,
            if a.muted { p.caution } else { p.text },
            vec![
                // Under the click target: the wheel changes the volume.
                Target::Scroll(Action::Volume(5), Action::Volume(-5)),
                Target::Action(Action::Panel(Panel::Controls)),
            ],
        ));
    }
    if bar.battery
        && let Some(b) = &m.battery
    {
        let color = if !b.charging && b.percent <= 10 {
            p.critical
        } else if !b.charging && b.percent <= 20 {
            p.caution
        } else {
            p.text
        };
        let text = format!("{}%{}", b.percent, if b.charging { " +" } else { "" });
        v.push(item(70, "BAT", text, color, open(Panel::Controls)));
    }
    if m.do_not_disturb {
        v.push(item(
            60,
            "",
            "Do not disturb",
            p.dim,
            open(Panel::Notifications),
        ));
    } else if !m.history.is_empty() {
        v.push(item(
            60,
            "NOTICES",
            m.history.len().to_string(),
            p.signal,
            open(Panel::Notifications),
        ));
    }
    let time = clock(&m.time, bar.clock_24h, bar.seconds);
    let label = if date_shown {
        date(&m.time, true).to_uppercase()
    } else {
        String::new()
    };
    v.push(item(100, &label, time, p.text, open(Panel::Notifications)));
    v
}

pub(super) fn draw(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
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
    let name_style = Style::new(Face::Mono, s.sm, p.dim).center();
    let mut boxes = Vec::new();
    for id in ids {
        let info = m.workspaces.iter().find(|w| w.id == id);
        let name = info.map_or_else(|| id.to_string(), |w| w.name.clone());
        let width = (c.measure(&name, name_style, 96.0 * s.factor) + 16.0).max(box_h + 2.0);
        boxes.push((id, info, name, width));
    }
    let total: f32 = boxes.iter().map(|b| b.3 + 2.0).sum();
    // The wheel over the group switches workspaces; boxes are on top of it.
    c.hit(
        x,
        0.0,
        total.min(w - x),
        h,
        Target::Scroll(Action::WorkspacePrevious, Action::WorkspaceNext),
    );
    for (id, info, name, bw) in boxes {
        if x + bw > w * 0.6 {
            break;
        }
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
    let value_style = Style::new(Face::Mono, s.sm, p.text);
    let clock_style = Style::new(Face::Mono, s.md, p.text);
    let max_value = 180.0 * s.factor;
    let gap = 18.0;
    let room = (w - x - 8.0).max(0.0);
    let mut dated = true;
    let mut items = status(cx, dated);
    let mut widths: Vec<(f32, f32)>;
    let mut minimum_keep = 0;
    loop {
        widths = items
            .iter()
            .map(|i| {
                let l = c.measure(&i.label, label_style, max_value);
                let style = if i.keep >= 100 {
                    clock_style
                } else {
                    value_style
                };
                let v = c.measure(&i.value, style, max_value);
                (l, v)
            })
            .collect();
        let total: f32 = widths
            .iter()
            .map(|&(l, v)| l + v + if l > 0.0 { 6.0 } else { 0.0 } + gap)
            .sum();
        // Leave room for a little of the title where the bar is wide.
        let title_room = if w >= 900.0 { 200.0 } else { 0.0 };
        if total + title_room <= room || items.len() <= 1 {
            break;
        }
        // The date goes after the extras, before what matters.
        let lowest = items
            .iter()
            .enumerate()
            .min_by_key(|(_, i)| i.keep)
            .map(|(n, i)| (n, i.keep));
        let Some((n, keep)) = lowest else { break };
        if keep <= minimum_keep || keep >= 100 {
            break;
        }
        if keep >= 50 && dated {
            dated = false;
            items = status(cx, dated);
            minimum_keep = keep - 1;
            items.retain(|i| i.keep >= keep);
            continue;
        }
        items.remove(n);
    }

    let mut right = w - 12.0;
    let mut drawn = Vec::new();
    for (i, (lw, vw)) in items.iter().zip(&widths).rev() {
        let inner = lw + vw + if *lw > 0.0 { 6.0 } else { 0.0 };
        let left = right - inner;
        if left < x {
            break;
        }
        drawn.push((i, left, inner, *lw));
        right = left - gap;
    }
    for &(i, left, inner, lw) in &drawn {
        let mut tx = left;
        if let Some(chip) = i.chip {
            c.fill(left - 6.0, 5.0, inner + 12.0, h - 10.0, chip);
        }
        if lw > 0.0 {
            c.text(tx, mid + 0.5, lw + 1.0, &i.label, label_style);
            tx += lw + 6.0;
        }
        let color = if i.chip.is_some() { p.bg } else { i.color };
        let style = if i.keep >= 100 {
            // A rule sets the date and time apart.
            c.vline(left - gap / 2.0, 7.0, h - 14.0, p.grid);
            clock_style
        } else {
            value_style
        };
        let room = inner - (tx - left) + 1.0;
        c.text(tx, mid, room, &i.value, style.color(color));
        for t in &i.targets {
            c.hit(left - 8.0, 0.0, inner + 16.0, h, t.clone());
        }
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
        let app = app_for(&m.apps, &win.app_id).map_or(win.app_id.as_str(), |a| a.name.as_str());
        let style = caps(cx, p.link);
        let used = c.text(
            x,
            mid + 0.5,
            (free * 0.35).min(160.0 * s.factor),
            &app.to_uppercase(),
            style,
        );
        let tx = x + used + 10.0;
        c.text(tx, mid, right - tx - 8.0, &win.title, body(cx, s.sm));
    }
    // Clicks and the wheel on empty bar do nothing to what is behind.
    c.hits.insert(
        0,
        crate::Hit {
            rect: aerolith_types::Rect::new(0, 0, w as i32, h as i32),
            target: Target::Block,
        },
    );
}
