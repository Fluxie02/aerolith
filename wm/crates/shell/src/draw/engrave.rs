//! The engraved instrument behind the desktop. Nothing here carries state: it
//! is listed once per size and theme and drawn below the rest.
//! Numbers are those of the approved design (`shell/components`).

use super::Ctx;
use crate::canvas::Canvas;
use crate::theme::Rgba;
use aerolith_config::BarEdge;
use std::f32::consts::{FRAC_PI_2, PI};

/// Where the parts of the desktop are, in logical pixels of the whole output.
#[derive(Debug, Clone, Copy)]
pub(super) struct Geo {
    pub w: f32,
    pub h: f32,
    /// The design unit.
    pub f: f32,
    /// Centre and radius of the large instrument.
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    /// Small and tall outputs: workspaces in a row, fewer readouts.
    pub compact: bool,
    /// The proportional layout fits.
    pub design: bool,
    /// There is a picture behind everything.
    pub wallpaper: bool,
    /// The bar's height and whether it is at the top.
    pub bar: f32,
    pub bar_top: bool,
}

impl Geo {
    pub fn new(cx: &Ctx, w: f32, h: f32, wallpaper: bool) -> Self {
        let f = cx.s.factor;
        let bar = if cx.m.config.bar.enabled {
            (cx.s.bar as f32).min(h)
        } else {
            0.0
        };
        let r = if h > w {
            (h * 0.34).min(w * 0.24)
        } else {
            h * 0.34
        };
        Self {
            w,
            h,
            f,
            cx: w * 0.27,
            cy: h * 0.55,
            r,
            compact: w < 1500.0 * f || h - bar < 850.0 * f,
            design: w >= 1000.0 * f && h >= 640.0 * f,
            wallpaper,
            bar,
            bar_top: cx.m.config.bar.edge == BarEdge::Top,
        }
    }

    /// The row of applications: x, y, width, height.
    pub fn apps(&self) -> (f32, f32, f32, f32) {
        let height = 48.0 * self.f;
        let bottom = if self.bar_top { 0.0 } else { self.bar };
        (
            self.w * 0.055,
            self.h - height - 16.0 * self.f - bottom,
            self.capped(self.w * 0.885, 1120.0),
            height,
        )
    }

    /// `width`, at most `max` design units on very wide outputs.
    pub fn capped(&self, width: f32, max: f32) -> f32 {
        if self.w > self.h * 2.0 {
            width.min(max * self.f)
        } else {
            width
        }
    }

    pub fn column_width(&self) -> f32 {
        self.capped(self.w * 0.25, 420.0)
    }

    /// The two straight tracks: top left (processor), bottom right (memory).
    pub fn bearings(&self) -> [(f32, f32, f32); 2] {
        [
            (self.w * 0.055, self.h * 0.22, self.w * 0.16),
            (self.w * 0.72, self.h * 0.79, self.w * 0.16),
        ]
    }

    /// The right hand scale: x, y, height.
    pub fn vernier(&self) -> (f32, f32, f32) {
        (self.w * 0.968, self.h * 0.38, self.h * 0.37)
    }
}

/// Registration crosses at the four corners of the field.
pub(super) fn crosses(c: &mut Canvas, cx: &Ctx, g: &Geo) {
    for (xf, yf) in [(0.055, 0.10), (0.94, 0.10), (0.055, 0.87), (0.94, 0.87)] {
        let (x, y) = (g.w * xf, g.h * yf);
        c.hline(x - 5.0, y, 11.0, cx.p.dim);
        c.vline(x, y - 5.0, 11.0, cx.p.dim);
    }
}

fn polar(x: f32, y: f32, r: f32, a: f32) -> (f32, f32) {
    (x + r * a.cos(), y + r * a.sin())
}

/// An arc given as the design gives it: radians, clockwise from three o'clock.
fn arc(c: &mut Canvas, (x, y, r): (f32, f32, f32), width: f32, (a0, a1): (f32, f32), col: Rgba) {
    let deg = |a: f32| (a + FRAC_PI_2).to_degrees();
    c.arc(x, y, r, width, deg(a0), deg(a1), col);
}

/// Radial ticks outward from a circle.
fn ticks(
    c: &mut Canvas,
    (x, y, r): (f32, f32, f32),
    (from, step, n): (f32, f32, usize),
    length: impl Fn(usize) -> f32,
    color: impl Fn(usize) -> Rgba,
) {
    let fine = 1.0 / c.scale;
    for i in 0..n {
        let a = from + i as f32 * step;
        c.line(
            polar(x, y, r, a),
            polar(x, y, r + length(i), a),
            fine,
            color(i),
        );
    }
}

/// Tracks of the two bearings and of the right hand scale.
fn tracks(c: &mut Canvas, cx: &Ctx, g: &Geo) {
    let (p, f) = (cx.p, g.f);
    for (bx, by, bw) in g.bearings() {
        c.fill(bx, by, bw, 2.0 * f, p.grid);
        c.fill(bx, by, 3.0 * f, 11.0 * f, p.dim);
        c.fill(bx + bw - 3.0 * f, by, 3.0 * f, 11.0 * f, p.dim);
    }
    let (vx, vy, vh) = g.vernier();
    c.fill(vx, vy, 2.0 * f, vh, p.grid);
    for i in 0..7 {
        let len = f * if i % 3 == 0 { 12.0 } else { 7.0 };
        c.fill(vx - 3.0 * f, vy + i as f32 * vh / 6.0, len, 2.0 * f, p.dim);
    }
}

/// Everything that only depends on size and theme. Over a wallpaper only
/// the marks that frame or carry readings, so that the picture stays visible.
pub(super) fn draw(c: &mut Canvas, cx: &Ctx, g: &Geo) {
    let p = cx.p;
    let (w, h, f) = (g.w, g.h, g.f);
    if !g.design || g.wallpaper {
        crosses(c, cx, g);
        if g.design {
            tracks(c, cx, g);
        }
        return;
    }
    let weak = p.bg.mix(p.grid, 0.28);
    let rule = p.bg.mix(p.grid, 0.72);
    let strong = p.dim;
    let (x, y, r) = (g.cx, g.cy, g.r);
    // One device pixel: crisp, and drawn by the fast hairline path.
    let fine = 1.0 / c.scale;
    let (sx, sy, sr) = (w * 0.82, h * 0.39, h * 0.56);

    // The second, larger plane behind the right column.
    let mut points = vec![(sx, sy)];
    let n = 72;
    for i in 0..=n {
        let a = -2.7 + 4.6 * i as f32 / n as f32;
        points.push(polar(sx, sy, sr * 0.84, a));
    }
    c.poly(&points, p.bg.mix(p.surface, 0.32));
    // The machined annulus.
    c.circle(x, y, r * 0.955, r * 0.09, p.bg.mix(p.surface, 0.45));

    // Datum lines across the whole field.
    for i in 0..8 {
        let yy = (h * (0.10 + i as f32 * 0.79 / 7.0)).round();
        c.hline(w * 0.025, yy, w * 0.02, rule);
        c.hline(w * 0.955, yy, w * 0.02, rule);
        c.hline(w * 0.047, yy, w * 0.906, weak);
    }
    for (k, scale) in [0.61, 0.69, 0.79, 0.86, 1.0, 1.055, 1.17, 1.27]
        .into_iter()
        .enumerate()
    {
        let col = if k % 3 == 0 { rule } else { weak };
        arc(c, (x, y, r * scale), fine, (-2.9, 2.8), col);
    }
    // Outer scale: long ticks at the main angles.
    ticks(
        c,
        (x, y, r * 1.05),
        (-FRAC_PI_2, PI / 90.0, 180),
        |i| {
            f * if i % 15 == 0 {
                20.0
            } else if i % 5 == 0 {
                11.0
            } else {
                4.0
            }
        },
        |i| if i % 15 == 0 { strong } else { rule },
    );
    // The segmented index band, unlit.
    for i in 0..SEGMENTS {
        segment(c, g, i, rule);
    }
    // Centre cross.
    c.hline(x - r * 0.18, y, r * 0.36, rule);
    c.vline(x, y - 18.0 * f, 36.0 * f, rule);

    // The graduated command datum and the lower one.
    let datum = (h * 0.22).round();
    c.hline(w * 0.055, datum, w * 0.885, rule);
    c.hline(w * 0.055, datum + 8.0 * f, w * 0.885, weak);
    c.hline(w * 0.055, (h * 0.87).round(), w * 0.885, rule);
    for i in 0..140 {
        let xx = w * 0.055 + i as f32 * (w * 0.885) / 140.0;
        let len = f * if i % 10 == 0 { 10.0 } else { 4.0 };
        let col = if i % 10 == 0 { strong } else { rule };
        c.vline(xx, datum - len, len, col);
    }

    // The second circle: rings and its scale.
    for k in 0..6 {
        let col = if k % 3 == 0 { rule } else { weak };
        let radius = sr * (0.72 + k as f32 * 0.045);
        arc(c, (sx, sy, radius), fine, (-2.8, 2.05), col);
    }
    ticks(
        c,
        (sx, sy, sr * 1.02),
        (-2.8, 0.044, 110),
        |i| f * if i % 5 == 0 { 13.0 } else { 5.0 },
        |_| rule,
    );
    // Its rays: straight joins that cross the circles.
    for k in 0..7 {
        let col = if k % 4 == 0 {
            rule.mix(p.signal, 0.25)
        } else {
            weak
        };
        let k = k as f32;
        let (ax, ay) = (w * (0.50 + k * 0.024), h * (0.08 + k * 0.016));
        let points = [
            (ax, ay),
            (ax, h * 0.18),
            (ax + w * 0.09, h * 0.31),
            (w * 0.965, h * 0.31 + k * 9.0 * f),
        ];
        for pair in points.windows(2) {
            c.line(pair[0], pair[1], fine, col);
        }
    }
    crosses(c, cx, g);
    tracks(c, cx, g);
}

pub(super) const SEGMENTS: usize = 64;

/// One segment of the index band.
pub(super) fn segment(c: &mut Canvas, g: &Geo, i: usize, col: Rgba) {
    let a = -2.65 + i as f32 * 5.3 / SEGMENTS as f32;
    let len = 3.9 / SEGMENTS as f32;
    arc(c, (g.cx, g.cy, g.r * 0.955), 8.0 * g.f, (a, a + len), col);
}
