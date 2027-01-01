//! Notification cards, on-screen feedback and the lock screen.

use super::{Ctx, body, button, caps, clock, corners, date};
use crate::canvas::{Canvas, Style};
use crate::metrics::{MAX_NOTICES, NOTICE_GAP, notice_height};
use crate::text::Face;
use crate::{Osd, Target};
use aerolith_types::{Action, Panel, Urgency};

fn cross(c: &mut Canvas, x: f32, y: f32, size: f32, color: crate::theme::Rgba) {
    c.line((x, y), (x + size, y + size), 1.5, color);
    c.line((x + size, y), (x, y + size), 1.5, color);
}

pub(super) fn notices(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    let mut y = 0.0;
    for n in m.notices.iter().take(MAX_NOTICES) {
        let nh = notice_height(n, s);
        if y + nh > h + 0.5 {
            break;
        }
        c.fill(0.0, y, w, nh, p.surface);
        c.frame(0.0, y, w, nh, p.grid);
        let edge = match n.urgency {
            Urgency::Critical => p.critical,
            Urgency::Normal => p.signal,
            Urgency::Low => p.dim,
        };
        c.fill(0.0, y, 4.0, nh, edge);
        c.hit(
            0.0,
            y,
            w,
            nh,
            Target::Action(Action::ActivateNotification(n.id)),
        );
        let x = 18.0;
        let tw = w - x - 16.0;
        let head = y + 10.0 + s.sm * 0.65;
        c.text(
            x,
            head,
            tw - 32.0,
            &n.app.to_uppercase(),
            caps(
                cx,
                if n.urgency == Urgency::Critical {
                    p.critical
                } else {
                    p.dim
                },
            ),
        );
        cross(c, w - 24.0, head - 5.0, 10.0, p.dim);
        c.hit(
            w - 36.0,
            y + 2.0,
            34.0,
            28.0,
            Target::Action(Action::DismissNotification(n.id)),
        );
        let mut ty = y + 10.0 + (s.sm * 1.3).round() + 6.0;
        c.text(
            x,
            ty + s.md * 0.65,
            tw,
            &n.summary,
            Style::new(Face::Strong, s.md, p.text),
        );
        ty += (s.md * 1.3).round();
        if !n.body.is_empty() {
            c.paragraph(x, ty + 4.0, tw, 2, &n.body, body(cx, s.sm).color(p.dim));
            ty += 4.0 + 2.0 * (s.sm * 1.3).round();
        }
        if !n.actions.is_empty() {
            let shown = n.actions.len().min(3);
            let bw = (tw - 8.0 * (shown as f32 - 1.0)) / shown as f32;
            for (i, (key, label)) in n.actions.iter().take(shown).enumerate() {
                button(
                    c,
                    cx,
                    x + i as f32 * (bw + 8.0),
                    ty + 8.0,
                    bw,
                    s.row as f32 - 2.0,
                    label,
                    false,
                    Some(Target::Action(Action::InvokeNotification {
                        id: n.id,
                        key: key.clone(),
                    })),
                );
            }
        }
        y += nh + NOTICE_GAP;
    }
    let more = m.notices.len().saturating_sub(MAX_NOTICES);
    if more > 0 && y + s.row as f32 <= h + 0.5 {
        button(
            c,
            cx,
            0.0,
            y,
            w,
            s.row as f32,
            &format!("+{more} more"),
            false,
            Some(Target::Action(Action::Panel(Panel::Notifications))),
        );
    }
}

pub(super) fn osd(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    c.fill(0.0, 0.0, w, h, p.surface);
    c.frame(0.0, 0.0, w, h, p.grid);
    corners(c, 0.0, 0.0, w, h, p.signal);
    let Some(osd) = &m.osd else { return };
    let x = 20.0;
    let width = w - 2.0 * x;
    let (title, value, level) = match osd {
        Osd::Volume { percent, muted } => (
            if *muted { "Sound muted" } else { "Volume" }.to_string(),
            format!("{percent}%"),
            Some((*percent, *muted)),
        ),
        Osd::Microphone { muted } => (
            if *muted {
                "Microphone muted"
            } else {
                "Microphone on"
            }
            .to_string(),
            String::new(),
            None,
        ),
        Osd::Brightness(v) => ("Brightness".into(), format!("{v}%"), Some((*v, false))),
        Osd::Message(t) => (t.clone(), String::new(), None),
    };
    let ty = if level.is_some() { h * 0.34 } else { h / 2.0 };
    let used = c.text(
        x + width,
        ty,
        width * 0.3,
        &value,
        Style::new(Face::Mono, s.lg, p.text).right(),
    );
    let style = Style::new(Face::Strong, s.lg, p.text);
    if level.is_some() {
        c.text(x, ty, width - used - 12.0, &title, style);
    } else {
        c.text(w / 2.0, ty, width, &title, style.center());
    }
    if let Some((v, muted)) = level {
        let by = h * 0.68;
        c.fill(x, by, width, 8.0, p.bg);
        let color = if muted { p.dim } else { p.signal };
        c.fill(x, by, width * v.min(100) as f32 / 100.0, 8.0, color);
        c.frame(x, by, width, 8.0, p.grid);
    }
}

pub(super) fn lock(c: &mut Canvas, cx: &Ctx, w: f32, h: f32) {
    let (m, p, s) = (cx.m, cx.p, cx.s);
    c.fill(0.0, 0.0, w, h, p.bg);
    let mid = w / 2.0;
    let size = (h * 0.17).min(w * 0.2).max(20.0).round();
    let time = clock(&m.time, m.config.bar.clock_24h, false);
    c.text(
        mid,
        h * 0.28,
        w - 32.0,
        &time,
        Style::new(Face::Display, size, p.text).center(),
    );
    c.text(
        mid,
        h * 0.28 + size * 0.75,
        w - 32.0,
        &date(&m.time, false),
        Style::new(Face::Sans, s.xl, p.dim).center(),
    );

    let bw = (420.0 * s.factor).min(w - 32.0);
    let bh = 56.0 * s.factor;
    let by = h * 0.58;
    let bx = mid - bw / 2.0;
    c.text(
        mid,
        by - 24.0,
        bw,
        &m.lock.user,
        Style::new(Face::Strong, s.lg, p.text).center(),
    );
    c.fill(bx, by, bw, bh, p.surface);
    c.frame(bx, by, bw, bh, p.grid);
    corners(c, bx, by, bw, bh, p.signal);
    if m.lock.checking {
        c.text(
            mid,
            by + bh / 2.0,
            bw - 24.0,
            "Checking...",
            body(cx, s.md).color(p.dim).center(),
        );
    } else if m.lock.typed == 0 {
        c.text(
            mid,
            by + bh / 2.0,
            bw - 24.0,
            "Type your password",
            body(cx, s.md).color(p.dim).center(),
        );
    } else {
        let dot = 10.0;
        let fit = ((bw - 32.0) / (dot * 1.8)).max(1.0) as usize;
        let n = m.lock.typed.min(fit);
        let total = n as f32 * dot * 1.8 - dot * 0.8;
        for i in 0..n {
            c.fill(
                mid - total / 2.0 + i as f32 * dot * 1.8,
                by + bh / 2.0 - dot / 2.0,
                dot,
                dot,
                p.text,
            );
        }
    }
    let mut y = by + bh + 28.0;
    if let Some(msg) = &m.lock.message {
        c.text(
            mid,
            y,
            w - 32.0,
            msg,
            body(cx, s.md).color(p.critical).center(),
        );
        y += s.md * 2.0;
    }
    if m.lock.caps_lock {
        c.text(
            mid,
            y,
            w - 32.0,
            "Caps Lock is on",
            body(cx, s.md).color(p.caution).center(),
        );
    }
}
