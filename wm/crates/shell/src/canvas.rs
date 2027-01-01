//! A display list in physical pixels. Comparing two lists gives the damage;
//! only the damaged parts are drawn again.

use crate::media::Images;
use crate::text::{Face, Fonts, Shaped};
use crate::theme::Rgba;
use crate::{Hit, Target};
use aerolith_types::Rect;
use std::path::Path;
use std::sync::Arc;
use tiny_skia::{BlendMode, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

#[derive(Debug, Clone)]
pub enum Op {
    Fill {
        r: Rect,
        c: Rgba,
    },
    /// Arc from `a0` to `a1` tenths of a degree, clockwise, 0 at the top.
    Ring {
        cx: i32,
        cy: i32,
        radius: i32,
        width: i32,
        a0: i32,
        a1: i32,
        c: Rgba,
    },
    Poly {
        points: Vec<(i32, i32)>,
        c: Rgba,
    },
    Line {
        a: (i32, i32),
        b: (i32, i32),
        width: i32,
        c: Rgba,
    },
    Text {
        t: Arc<Shaped>,
        x: i32,
        y: i32,
        c: Rgba,
    },
    Image {
        img: Arc<Pixmap>,
        x: i32,
        y: i32,
    },
}

impl PartialEq for Op {
    fn eq(&self, other: &Self) -> bool {
        use Op::*;
        match (self, other) {
            (Fill { r: a, c: b }, Fill { r, c }) => a == r && b == c,
            (
                Ring {
                    cx,
                    cy,
                    radius,
                    width,
                    a0,
                    a1,
                    c,
                },
                Ring {
                    cx: x2,
                    cy: y2,
                    radius: r2,
                    width: w2,
                    a0: b0,
                    a1: b1,
                    c: c2,
                },
            ) => (cx, cy, radius, width, a0, a1, c) == (x2, y2, r2, w2, b0, b1, c2),
            (Poly { points, c }, Poly { points: p2, c: c2 }) => points == p2 && c == c2,
            (
                Line { a, b, width, c },
                Line {
                    a: a2,
                    b: b2,
                    width: w2,
                    c: c2,
                },
            ) => (a, b, width, c) == (a2, b2, w2, c2),
            (
                Text { t, x, y, c },
                Text {
                    t: t2,
                    x: x2,
                    y: y2,
                    c: c2,
                },
            ) => x == x2 && y == y2 && c == c2 && t.key == t2.key,
            (
                Image { img, x, y },
                Image {
                    img: i2,
                    x: x2,
                    y: y2,
                },
            ) => x == x2 && y == y2 && std::sync::Arc::ptr_eq(img, i2),
            _ => false,
        }
    }
}

impl Op {
    /// Everything the op can touch.
    pub fn bounds(&self) -> Rect {
        match self {
            Op::Fill { r, .. } => *r,
            Op::Ring {
                cx,
                cy,
                radius,
                width,
                a0,
                a1,
                ..
            } => arc_bounds((*cx, *cy), *radius, *width, *a0, *a1),
            Op::Poly { points, .. } => {
                let x0 = points.iter().map(|p| p.0).min().unwrap_or(0);
                let x1 = points.iter().map(|p| p.0).max().unwrap_or(0);
                let y0 = points.iter().map(|p| p.1).min().unwrap_or(0);
                let y1 = points.iter().map(|p| p.1).max().unwrap_or(0);
                Rect::new(x0 - 1, y0 - 1, x1 - x0 + 2, y1 - y0 + 2)
            }
            Op::Line { a, b, width, .. } => Rect::new(
                a.0.min(b.0) - width - 1,
                a.1.min(b.1) - width - 1,
                (a.0 - b.0).abs() + 2 * width + 2,
                (a.1 - b.1).abs() + 2 * width + 2,
            ),
            Op::Text { t, x, y, .. } => {
                // Room for italics, accents and emoji that overhang their box.
                let m = (t.height / 3.0) as i32 + 2;
                Rect::new(
                    x - m,
                    y - m,
                    t.width.ceil() as i32 + 2 * m,
                    t.height.ceil() as i32 + 2 * m,
                )
            }
            Op::Image { img, x, y } => Rect::new(*x, *y, img.width() as i32, img.height() as i32),
        }
    }
}

/// What to draw, with the area each op can touch worked out once.
#[derive(Debug, Default)]
pub struct List {
    ops: Vec<Op>,
    bounds: Vec<Rect>,
}

impl List {
    pub fn new(ops: Vec<Op>) -> Self {
        let bounds = ops.iter().map(Op::bounds).collect();
        Self { ops, bounds }
    }

    /// Rasterises the glyphs that [`replay`] will need for `area`.
    pub fn prepare(&self, fonts: &mut Fonts, area: Rect) {
        for op in self.touching(area) {
            if let Op::Text { t, .. } = op {
                fonts.prepare(t);
            }
        }
    }

    /// The ops that touch `area`, bottom first.
    fn touching(&self, area: Rect) -> impl Iterator<Item = &Op> {
        self.ops
            .iter()
            .zip(&self.bounds)
            .filter(move |(_, b)| b.intersects(&area))
            .map(|(op, _)| op)
    }
}

/// The box of an arc only: a short one must not damage its whole circle.
fn arc_bounds((cx, cy): (i32, i32), radius: i32, width: i32, a0: i32, a1: i32) -> Rect {
    let pad = width / 2 + 2;
    let sweep = (a1 - a0).clamp(0, 3600);
    let point = |a: i32| {
        let a = (a as f32 / 10.0).to_radians();
        (radius as f32 * a.sin(), -(radius as f32) * a.cos())
    };
    let mut xs = (f32::MAX, f32::MIN);
    let mut ys = (f32::MAX, f32::MIN);
    // The ends, and every quarter turn that lies between them.
    let first = a0.div_euclid(900) + 1;
    let quarters = (first..first + 4)
        .map(|q| q * 900)
        .filter(|&q| q < a0 + sweep);
    for a in [a0, a0 + sweep].into_iter().chain(quarters) {
        let (x, y) = point(a);
        xs = (xs.0.min(x), xs.1.max(x));
        ys = (ys.0.min(y), ys.1.max(y));
    }
    let (x0, y0) = (xs.0.floor() as i32 - pad, ys.0.floor() as i32 - pad);
    let (x1, y1) = (xs.1.ceil() as i32 + pad, ys.1.ceil() as i32 + pad);
    Rect::new(cx + x0, cy + y0, x1 - x0, y1 - y0)
}

fn paint_for(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    // Red and blue are swapped so the pixmap is BGRA as it stands.
    p.set_color_rgba8(c.b, c.g, c.r, c.a);
    p.anti_alias = true;
    p
}

/// Draws what touches `area` into `target`, whose origin is `area`'s. Glyphs
/// must have been prepared (`Fonts::prepare`), so that threads can share them.
pub fn replay(list: &List, fonts: &Fonts, target: &mut Pixmap, area: Rect) {
    let (ox, oy) = (area.x, area.y);
    let shift = Transform::from_translate(-ox as f32, -oy as f32);
    let (w, h) = (target.width() as i32, target.height() as i32);
    for op in list.touching(area) {
        match op {
            Op::Fill { r, c } => {
                let x0 = (r.x - ox).max(0);
                let y0 = (r.y - oy).max(0);
                let x1 = (r.right() - ox).min(w);
                let y1 = (r.bottom() - oy).min(h);
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                let Some(rect) =
                    tiny_skia::Rect::from_ltrb(x0 as f32, y0 as f32, x1 as f32, y1 as f32)
                else {
                    continue;
                };
                let mut p = paint_for(*c);
                p.anti_alias = false;
                if c.a == 255 {
                    p.blend_mode = BlendMode::Source;
                }
                target.fill_rect(rect, &p, Transform::identity(), None);
            }
            Op::Ring {
                cx,
                cy,
                radius,
                width,
                a0,
                a1,
                c,
            } => {
                let sweep = (a1 - a0).clamp(0, 3600);
                let steps = ((sweep as f32 * *radius as f32 / 12000.0) as i32).clamp(2, 720);
                let points = (0..=steps).map(|i| {
                    let a = *a0 as f32 + sweep as f32 * i as f32 / steps as f32;
                    let a = (a / 10.0).to_radians();
                    let x = *cx as f32 + *radius as f32 * a.sin();
                    (x, *cy as f32 - *radius as f32 * a.cos())
                });
                if *width <= 1 {
                    thin_line(points, target, area, *c);
                    continue;
                }
                let mut pb = PathBuilder::new();
                if sweep >= 3600 {
                    pb.push_circle(*cx as f32, *cy as f32, *radius as f32);
                } else {
                    for (i, (x, y)) in points.enumerate() {
                        if i == 0 {
                            pb.move_to(x, y);
                        } else {
                            pb.line_to(x, y);
                        }
                    }
                }
                let Some(path) = pb.finish() else { continue };
                let stroke = Stroke {
                    width: *width as f32,
                    ..Stroke::default()
                };
                target.stroke_path(&path, &paint_for(*c), &stroke, shift, None);
            }
            Op::Poly { points, c } => {
                let mut pb = PathBuilder::new();
                for (i, p) in points.iter().enumerate() {
                    if i == 0 {
                        pb.move_to(p.0 as f32, p.1 as f32);
                    } else {
                        pb.line_to(p.0 as f32, p.1 as f32);
                    }
                }
                pb.close();
                let Some(path) = pb.finish() else { continue };
                target.fill_path(&path, &paint_for(*c), FillRule::Winding, shift, None);
            }
            Op::Line { a, b, width, c } => {
                if *width <= 1 {
                    let points = [*a, *b].map(|p| (p.0 as f32, p.1 as f32));
                    thin_line(points.into_iter(), target, area, *c);
                    continue;
                }
                let mut pb = PathBuilder::new();
                pb.move_to(a.0 as f32, a.1 as f32);
                pb.line_to(b.0 as f32, b.1 as f32);
                let Some(path) = pb.finish() else { continue };
                let stroke = Stroke {
                    width: *width as f32,
                    ..Stroke::default()
                };
                target.stroke_path(&path, &paint_for(*c), &stroke, shift, None);
            }
            Op::Text { t, x, y, c } => {
                fonts.draw(target.data_mut(), w, h, t, x - ox, y - oy, *c);
            }
            Op::Image { img, x, y } => {
                let (dx, dy) = (x - ox, y - oy);
                // Opaque full pictures are copied row by row.
                if img.width() >= 256 && img.pixels().first().is_some_and(|p| p.alpha() == 255) {
                    copy_opaque(img, target, dx, dy);
                } else {
                    target.draw_pixmap(
                        dx,
                        dy,
                        img.as_ref().as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
    }
}

/// A line of one pixel through `points`. Cut to just inside of `target`:
/// tiny-skia moves a thin line that starts above or left of its picture by up
/// to half a pixel (it clamps the start of the line, not its first pixel).
fn thin_line(points: impl Iterator<Item = (f32, f32)>, target: &mut Pixmap, area: Rect, c: Rgba) {
    const INSET: f32 = 2.0;
    let (right, bottom) = (area.w as f32 - INSET, area.h as f32 - INSET);
    let mut pb = PathBuilder::new();
    let mut last: Option<(f32, f32)> = None;
    for (x, y) in points {
        let to = (x - area.x as f32, y - area.y as f32);
        let Some(from) = last.replace(to) else {
            continue;
        };
        // Liang-Barsky: the part of the line between t0 and t1 is inside.
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
        for (step, room) in [
            (-dx, from.0 - INSET),
            (dx, right - from.0),
            (-dy, from.1 - INSET),
            (dy, bottom - from.1),
        ] {
            if step == 0.0 {
                if room < 0.0 {
                    t1 = -1.0;
                }
            } else if step < 0.0 {
                t0 = t0.max(room / step);
            } else {
                t1 = t1.min(room / step);
            }
        }
        if t0 >= t1 {
            continue;
        }
        let at = |t: f32| (from.0 + dx * t, from.1 + dy * t);
        let start = if t0 > 0.0 { at(t0) } else { from };
        let end = if t1 < 1.0 { at(t1) } else { to };
        // Each part by itself; a path that goes on looks the same.
        pb.move_to(start.0, start.1);
        pb.line_to(end.0, end.1);
    }
    if let Some(path) = pb.finish() {
        let stroke = Stroke::default();
        target.stroke_path(&path, &paint_for(c), &stroke, Transform::identity(), None);
    }
}

/// Copies `src` over `dst` with its top left at (`x`, `y`).
fn copy_opaque(src: &Pixmap, dst: &mut Pixmap, x: i32, y: i32) {
    let (dw, dh) = (dst.width() as i32, dst.height() as i32);
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let x0 = x.max(0);
    let x1 = (x + sw).min(dw);
    if x1 <= x0 {
        return;
    }
    let len = ((x1 - x0) * 4) as usize;
    for row in y.max(0)..(y + sh).min(dh) {
        let s = (((row - y) * sw + (x0 - x)) * 4) as usize;
        let d = ((row * dw + x0) * 4) as usize;
        if let (Some(from), Some(to)) = (
            src.data().get(s..s + len),
            dst.data_mut().get_mut(d..d + len),
        ) {
            to.copy_from_slice(from);
        }
    }
}

/// Changed areas between two lists, clipped to the surface. `None`: too much
/// changed, draw everything.
pub fn damage(old: &List, new: &List, w: i32, h: i32) -> Option<Vec<Rect>> {
    let (ops_a, ops_b) = (&old.ops, &new.ops);
    let same = |(a, b): &(&Op, &Op)| a == b;
    let pre = ops_a.iter().zip(ops_b).take_while(same).count();
    let suf = ops_a[pre..]
        .iter()
        .rev()
        .zip(ops_b[pre..].iter().rev())
        .take_while(same)
        .count();
    let (end_a, end_b) = (ops_a.len() - suf, ops_b.len() - suf);
    let (a, bounds_a) = (&ops_a[pre..end_a], &old.bounds[pre..end_a]);
    let (b, bounds_b) = (&ops_b[pre..end_b], &new.bounds[pre..end_b]);
    if a.is_empty() && b.is_empty() {
        return Some(Vec::new());
    }
    if a.len().saturating_mul(b.len()) > 1_000_000 {
        return None;
    }
    let mut matched = vec![false; b.len()];
    let mut changed: Vec<Rect> = Vec::new();
    // Matches must keep their order, so that a change of z-order is redrawn.
    let mut from = 0;
    for (op, bounds) in a.iter().zip(bounds_a) {
        match (from..b.len()).find(|&j| b[j] == *op) {
            Some(j) => {
                matched[j] = true;
                from = j + 1;
            }
            None => changed.push(*bounds),
        }
    }
    changed.extend(
        bounds_b
            .iter()
            .zip(&matched)
            .filter(|(_, m)| !**m)
            .map(|(bounds, _)| *bounds),
    );

    let mut rects: Vec<Rect> = Vec::new();
    for r in changed {
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = r.right().min(w);
        let y1 = r.bottom().min(h);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let mut r = Rect::new(x0, y0, x1 - x0, y1 - y0);
        // Merge overlapping areas so nothing is drawn (or blended) twice.
        while let Some(i) = rects.iter().position(|o| o.intersects(&r)) {
            r = union(r, rects.swap_remove(i));
        }
        rects.push(r);
        if rects.len() > 12 {
            let all = rects.iter().copied().reduce(union).unwrap_or_default();
            rects = vec![all];
        }
    }
    let area: i64 = rects.iter().map(|r| r.w as i64 * r.h as i64).sum();
    if area * 10 > w as i64 * h as i64 * 7 {
        None
    } else {
        Some(rects)
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub face: Face,
    /// Logical font size.
    pub size: f32,
    pub color: Rgba,
    pub align: Align,
    pub tracking: f32,
}

impl Style {
    pub fn new(face: Face, size: f32, color: Rgba) -> Self {
        Self {
            face,
            size,
            color,
            align: Align::Left,
            tracking: 0.0,
        }
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }
    pub fn tracked(mut self, t: f32) -> Self {
        self.tracking = t;
        self
    }
    pub fn color(mut self, c: Rgba) -> Self {
        self.color = c;
        self
    }
}

/// Collects ops and hit areas. All coordinates given to it are logical.
pub struct Canvas<'a> {
    pub scale: f32,
    pub ops: Vec<Op>,
    pub hits: Vec<Hit>,
    pub fonts: &'a mut Fonts,
    pub images: &'a mut Images,
}

impl Canvas<'_> {
    /// Logical to physical, on a pixel boundary.
    pub fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }
    /// A hairline in physical pixels.
    pub fn hair(&self) -> i32 {
        (self.scale.floor() as i32).max(1)
    }
    fn prect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let (x0, y0) = (self.px(x), self.px(y));
        Rect::new(x0, y0, self.px(x + w) - x0, self.px(y + h) - y0)
    }

    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        let r = self.prect(x, y, w, h);
        if r.w > 0 && r.h > 0 {
            self.ops.push(Op::Fill { r, c });
        }
    }

    /// A hairline border inside the rectangle.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        let t = self.hair();
        let r = self.prect(x, y, w, h);
        if r.w < 2 * t || r.h < 2 * t {
            return;
        }
        for r in [
            Rect::new(r.x, r.y, r.w, t),
            Rect::new(r.x, r.bottom() - t, r.w, t),
            Rect::new(r.x, r.y + t, t, r.h - 2 * t),
            Rect::new(r.right() - t, r.y + t, t, r.h - 2 * t),
        ] {
            self.ops.push(Op::Fill { r, c });
        }
    }

    pub fn hline(&mut self, x: f32, y: f32, w: f32, c: Rgba) {
        let r = Rect::new(
            self.px(x),
            self.px(y),
            self.px(x + w) - self.px(x),
            self.hair(),
        );
        if r.w > 0 {
            self.ops.push(Op::Fill { r, c });
        }
    }

    pub fn vline(&mut self, x: f32, y: f32, h: f32, c: Rgba) {
        let r = Rect::new(
            self.px(x),
            self.px(y),
            self.hair(),
            self.px(y + h) - self.px(y),
        );
        if r.h > 0 {
            self.ops.push(Op::Fill { r, c });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, cx: f32, cy: f32, radius: f32, width: f32, a0: f32, a1: f32, c: Rgba) {
        let op = Op::Ring {
            cx: self.px(cx),
            cy: self.px(cy),
            radius: self.px(radius).max(1),
            width: self.px(width).max(1),
            a0: (a0 * 10.0).round() as i32,
            a1: (a1 * 10.0).round() as i32,
            c,
        };
        self.ops.push(op);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, width: f32, c: Rgba) {
        self.arc(cx, cy, radius, width, 0.0, 360.0, c);
    }

    pub fn poly(&mut self, points: &[(f32, f32)], c: Rgba) {
        let points = points
            .iter()
            .map(|p| (self.px(p.0), self.px(p.1)))
            .collect();
        self.ops.push(Op::Poly { points, c });
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Rgba) {
        let op = Op::Line {
            a: (self.px(a.0), self.px(a.1)),
            b: (self.px(b.0), self.px(b.1)),
            width: self.px(width).max(1),
            c,
        };
        self.ops.push(op);
    }

    pub fn shape(
        &mut self,
        text: &str,
        style: Style,
        max_w: Option<f32>,
        lines: u8,
    ) -> Arc<Shaped> {
        self.fonts.shape(
            text,
            style.face,
            style.size * self.scale,
            max_w.map(|w| (w * self.scale).floor()),
            lines,
            style.tracking,
        )
    }

    /// Logical width the text would take.
    pub fn measure(&mut self, text: &str, style: Style, max_w: f32) -> f32 {
        if max_w < 4.0 || text.is_empty() {
            return 0.0;
        }
        self.shape(text, style, Some(max_w), 1).width / self.scale
    }

    /// One line, vertically centred on `cy`. `x` is the left, centre or right
    /// edge by the style's alignment. Returns the logical width used.
    pub fn text(&mut self, x: f32, cy: f32, max_w: f32, text: &str, style: Style) -> f32 {
        if max_w < 4.0 || text.is_empty() {
            return 0.0;
        }
        let t = self.shape(text, style, Some(max_w), 1);
        let w = t.width;
        let left = match style.align {
            Align::Left => self.px(x),
            Align::Center => (x * self.scale - w / 2.0).round() as i32,
            Align::Right => (x * self.scale - w).round() as i32,
        };
        let y = (cy * self.scale - t.height / 2.0).round() as i32;
        self.ops.push(Op::Text {
            t,
            x: left,
            y,
            c: style.color,
        });
        w / self.scale
    }

    /// Wrapped text with its top at `y`; returns the logical height.
    pub fn paragraph(
        &mut self,
        x: f32,
        y: f32,
        max_w: f32,
        lines: u8,
        text: &str,
        style: Style,
    ) -> f32 {
        if max_w < 4.0 || text.is_empty() {
            return 0.0;
        }
        let t = self.shape(text, style, Some(max_w), lines);
        let h = t.height / self.scale;
        let op = Op::Text {
            x: self.px(x),
            y: self.px(y),
            c: style.color,
            t,
        };
        self.ops.push(op);
        h
    }

    /// Draws the icon file; false when it cannot be read.
    pub fn icon(&mut self, path: Option<&Path>, x: f32, y: f32, size: f32) -> bool {
        let Some(img) = path.and_then(|p| self.images.icon(p, self.px(size).max(1) as u32)) else {
            return false;
        };
        let op = Op::Image {
            img,
            x: self.px(x),
            y: self.px(y),
        };
        self.ops.push(op);
        true
    }

    pub fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, target: Target) {
        let rect = Rect::new(
            x.round() as i32,
            y.round() as i32,
            ((x + w).round() - x.round()) as i32,
            ((y + h).round() - y.round()) as i32,
        );
        if rect.w > 0 && rect.h > 0 {
            self.hits.push(Hit { rect, target });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(x: i32, c: u32) -> Op {
        Op::Fill {
            r: Rect::new(x, 0, 10, 10),
            c: Rgba::hex(c),
        }
    }

    /// Every part of a picture looks the same, whatever tile it is drawn in.
    #[test]
    fn thin_lines_do_not_depend_on_the_tile() {
        let c = Rgba::hex(0xffffff);
        let list = List::new(vec![
            Op::Line {
                a: (20, 10),
                b: (290, 226),
                width: 1,
                c,
            },
            Op::Line {
                a: (280, 20),
                b: (30, 240),
                width: 1,
                c,
            },
            Op::Line {
                a: (10, 200),
                b: (290, 190),
                width: 1,
                c,
            },
            Op::Ring {
                cx: 150,
                cy: 120,
                radius: 100,
                width: 1,
                a0: 0,
                a1: 3600,
                c,
            },
            Op::Ring {
                cx: 140,
                cy: 130,
                radius: 90,
                width: 1,
                a0: 300,
                a1: 2000,
                c,
            },
        ]);
        let fonts = Fonts::new();
        let draw = |x: i32, y: i32, w: i32, h: i32| {
            let mut pm = Pixmap::new(w as u32, h as u32).unwrap();
            replay(&list, &fonts, &mut pm, Rect::new(x, y, w, h));
            pm
        };
        let whole = draw(0, 0, 300, 250);
        for (x, y) in [(40, 31), (97, 102), (150, 60)] {
            let tile = draw(x, y, 120, 110);
            for py in 6..104 {
                for px in 6..114 {
                    let a = whole.pixel((x + px) as u32, (y + py) as u32).unwrap();
                    let b = tile.pixel(px as u32, py as u32).unwrap();
                    assert!(
                        a.alpha().abs_diff(b.alpha()) <= 12,
                        "({px}, {py}) in ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn unchanged_lists_have_no_damage() {
        let a = List::new(vec![fill(0, 1), fill(20, 2)]);
        assert_eq!(damage(&a, &a, 100, 100), Some(vec![]));
    }

    #[test]
    fn only_the_changed_area_is_damaged() {
        let a = List::new(vec![fill(0, 1), fill(20, 2), fill(40, 3)]);
        let b = List::new(vec![fill(0, 1), fill(20, 9), fill(40, 3)]);
        assert_eq!(
            damage(&a, &b, 100, 100),
            Some(vec![Rect::new(20, 0, 10, 10)])
        );
    }

    #[test]
    fn damage_is_clipped_and_merged() {
        let a = List::new(vec![fill(95, 1)]);
        let b = List::new(vec![fill(92, 1)]);
        assert_eq!(
            damage(&a, &b, 100, 100),
            Some(vec![Rect::new(92, 0, 8, 10)])
        );
    }
}
