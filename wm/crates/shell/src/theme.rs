//! Colour schemes (ported from `shell/lib/schemes.mjs`), sizes per density
//! (from `shell/lib/tokens.mjs`) and the text contrast rule.

use aerolith_config::{Config, Density};

/// Text must reach this against every plane it is drawn on.
pub const MIN_CONTRAST: f32 = 4.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn hex(v: u32) -> Self {
        Self {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
            a: 255,
        }
    }
    pub const fn alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
    /// `#rrggbb` or `#aarrggbb` (alpha is dropped).
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#')?;
        if !h.is_ascii() {
            return None;
        }
        let h = match h.len() {
            6 => h,
            8 => &h[2..],
            _ => return None,
        };
        u32::from_str_radix(h, 16).ok().map(Self::hex)
    }
    pub fn mix(self, to: Rgba, amount: f32) -> Rgba {
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
        Rgba {
            r: f(self.r, to.r),
            g: f(self.g, to.g),
            b: f(self.b, to.b),
            a: self.a,
        }
    }
    pub fn luminance(self) -> f32 {
        let lin = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }
    pub fn contrast(self, other: Rgba) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn to_f32(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a].map(|c| c as f32 / 255.0)
    }
}

pub struct Scheme {
    pub id: &'static str,
    pub name: &'static str,
    /// obsidian, surface, surface2, grid, text, textDim, signal, link
    pub colors: [u32; 8],
}

macro_rules! scheme {
    ($id:literal, $name:literal, $($c:literal),+) => {
        Scheme { id: $id, name: $name, colors: [$($c),+] }
    };
}

#[rustfmt::skip]
pub const SCHEMES: [Scheme; 12] = [
    scheme!("limb", "Limb", 0x0d1215, 0x1b282b, 0x25373a, 0x3b5253, 0xedf3f5, 0xabc0bd, 0xceebac, 0x81e6ed),
    scheme!("bathyal", "Bathyal", 0x091619, 0x122b30, 0x1d383e, 0x385b63, 0xe1f4f1, 0xacc8cc, 0x80e1cf, 0xa1c9ff),
    scheme!("corona", "Corona", 0x101222, 0x1e253c, 0x2a3450, 0x495a7b, 0xedf0ff, 0xb6c0df, 0xa7bcff, 0xedbaff),
    scheme!("cinder", "Cinder", 0x1a1210, 0x30241f, 0x40322b, 0x685144, 0xfff0e4, 0xd4baaa, 0xffc08a, 0xf6e2b3),
    scheme!("ferrite", "Ferrite", 0x1b1016, 0x33212b, 0x432e39, 0x6b4859, 0xffeaf0, 0xd7b4c3, 0xffa8ad, 0xffcc9c),
    scheme!("iris", "Iris", 0x161121, 0x292137, 0x372e46, 0x5c4b73, 0xf3ecff, 0xc8b8dc, 0xd7b7ff, 0xa9d9f6),
    scheme!("argent", "Argent", 0x121415, 0x25292b, 0x34393b, 0x545e62, 0xf3f5f5, 0xbec7ca, 0xe2e6e8, 0xbdced3),
    scheme!("lichen", "Lichen", 0x14170e, 0x282e1e, 0x353d29, 0x576343, 0xf0f3e3, 0xc1c9a9, 0xbddd84, 0x8dd9b2),
    scheme!("helios", "Helios", 0x11151c, 0x232c35, 0x303c46, 0x506373, 0xf5f2e7, 0xc2c8cb, 0xf4db83, 0xb9d8ed),
    scheme!("umbra", "Umbra", 0x1a101d, 0x302034, 0x3f2c43, 0x68476d, 0xfcecff, 0xd1b5d5, 0xf5abe2, 0xc5b9ff),
    scheme!("vellum", "Vellum", 0x181612, 0x2d2923, 0x3c372f, 0x625b4d, 0xf7f1e6, 0xcfc4b2, 0xe9ccb0, 0xc7d6ae),
    scheme!("glacial", "Glacial", 0x0d1620, 0x1b2b39, 0x273b4b, 0x425f73, 0xe9f5ff, 0xb1c9db, 0x9be1f2, 0xc1caff),
];

pub fn scheme(id: &str) -> &'static Scheme {
    SCHEMES.iter().find(|s| s.id == id).unwrap_or(&SCHEMES[0])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface2: Rgba,
    pub grid: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub signal: Rgba,
    pub link: Rgba,
    pub caution: Rgba,
    pub critical: Rgba,
    pub nominal: Rgba,
}

/// Moves `fg` toward white (or black, on light planes) until it is readable on all.
fn readable(fg: Rgba, planes: &[Rgba]) -> Rgba {
    let worst = |c: Rgba| {
        planes
            .iter()
            .map(|p| c.contrast(*p))
            .fold(f32::MAX, f32::min)
    };
    if worst(fg) >= MIN_CONTRAST {
        return fg;
    }
    let white = Rgba::hex(0xffffff);
    let black = Rgba::hex(0);
    let target = if worst(white) >= worst(black) {
        white
    } else {
        black
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if worst(fg.mix(target, mid)) >= MIN_CONTRAST {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    fg.mix(target, hi)
}

fn oled_plane(c: Rgba) -> Rgba {
    let t = c.mix(Rgba::hex(0), 0.45);
    let peak = t.r.max(t.g).max(t.b);
    if peak > 48 {
        t.mix(Rgba::hex(0), 1.0 - 48.0 / peak as f32)
    } else {
        t
    }
}

impl Palette {
    pub fn new(config: &Config, oled: bool) -> Self {
        let s = scheme(&config.theme.scheme);
        let c = s.colors.map(Rgba::hex);
        let mut p = Palette {
            bg: c[0],
            surface: c[1],
            surface2: c[2],
            grid: c[3],
            text: c[4],
            dim: c[5],
            signal: c[6],
            link: c[7],
            caution: Rgba::hex(0xffd071),
            critical: Rgba::hex(0xff9591),
            nominal: Rgba::hex(0xb3e6bd),
        };
        for (role, value) in &config.theme.palette {
            let Some(v) = Rgba::parse(value) else {
                continue;
            };
            match role.to_ascii_lowercase().as_str() {
                "obsidian" | "background" => p.bg = v,
                "surface" => p.surface = v,
                "surface2" => p.surface2 = v,
                "grid" => p.grid = v,
                "text" => p.text = v,
                "textdim" | "text_dim" | "text-dim" | "dim" => p.dim = v,
                "signal" => p.signal = v,
                "link" | "applink" => p.link = v,
                "caution" => p.caution = v,
                "critical" => p.critical = v,
                "nominal" => p.nominal = v,
                _ => {}
            }
        }
        if oled {
            p.bg = Rgba::hex(0);
            p.surface = oled_plane(p.surface);
            p.surface2 = oled_plane(p.surface2);
            if p.surface.luminance() < Rgba::hex(0x0d0d0d).luminance() {
                p.surface = Rgba::hex(0x0d0d0d);
            }
            if p.surface2.luminance() <= p.surface.luminance() {
                p.surface2 = p.surface.mix(Rgba::hex(0xffffff), 0.04);
            }
            p.grid = p.grid.mix(Rgba::hex(0), 0.45);
            for c in [
                &mut p.signal,
                &mut p.link,
                &mut p.caution,
                &mut p.critical,
                &mut p.nominal,
            ] {
                *c = c.mix(Rgba::hex(0), 0.2);
            }
        }
        let planes = [p.bg, p.surface, p.surface2];
        for c in [
            &mut p.text,
            &mut p.dim,
            &mut p.signal,
            &mut p.link,
            &mut p.caution,
            &mut p.critical,
            &mut p.nominal,
        ] {
            *c = readable(*c, &planes);
        }
        p
    }
}

/// Logical sizes for the configured density and text size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    /// Smallest label (mono capitals).
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub bar: i32,
    pub row: i32,
    pub pad: i32,
    pub gap: i32,
    /// Text size factor, 1.0 to 1.5.
    pub factor: f32,
}

impl Sizes {
    pub fn new(config: &Config) -> Self {
        let (strip, row, pad, gap, xs, sm, md, lg, xl) = match config.theme.density {
            Density::Compact => (24, 26, 6, 4, 10, 11, 12, 15, 22),
            Density::Standard => (28, 32, 10, 6, 11, 12, 13, 17, 26),
            Density::Comfortable => (34, 40, 14, 8, 12, 13, 15, 19, 30),
        };
        let factor = match config.theme.text_size {
            112 => 1.12,
            125 => 1.25,
            150 => 1.5,
            _ => 1.0,
        };
        let f = |v: i32| (v as f32 * factor).round();
        Sizes {
            xs: f(xs),
            sm: f(sm),
            md: f(md),
            lg: f(lg),
            xl: f(xl),
            bar: f(strip + 4) as i32,
            row: f(row) as i32,
            pad,
            gap,
            factor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_in_every_scheme() {
        for s in &SCHEMES {
            for oled in [false, true] {
                let mut config = Config::default();
                config.theme.scheme = s.id.into();
                let p = Palette::new(&config, oled);
                for fg in [
                    p.text, p.dim, p.signal, p.link, p.caution, p.critical, p.nominal,
                ] {
                    for bg in [p.bg, p.surface, p.surface2] {
                        assert!(fg.contrast(bg) >= MIN_CONTRAST, "{} oled={oled}", s.id);
                    }
                }
                // Text on a signal fill uses the background colour.
                assert!(p.bg.contrast(p.signal) >= MIN_CONTRAST, "{}", s.id);
            }
        }
    }

    #[test]
    fn bad_palette_overrides_are_repaired() {
        let mut config = Config::default();
        config.theme.palette.insert("text".into(), "#111111".into());
        config
            .theme
            .palette
            .insert("dim".into(), "not a colour".into());
        config.theme.palette.insert("signal".into(), "#ééé".into());
        let p = Palette::new(&config, false);
        assert!(p.text.contrast(p.surface2) >= MIN_CONTRAST);
    }
}
