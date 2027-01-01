//! Shaping (cosmic-text) with a bounded cache, and glyph blitting.

use crate::theme::Rgba;
use cosmic_text::{
    Attrs, Buffer, CacheKey, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics, Shaping,
    SwashCache, SwashContent, Weight, Wrap,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Longest input that is shaped, in characters.
pub const MAX_CHARS: usize = 240;
const MAX_SHAPED: usize = 3000;
const MAX_GLYPHS: usize = 6000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Inter, for content.
    Sans,
    /// Inter, semi-bold.
    Strong,
    /// Inter, light, for huge numbers and clocks.
    Display,
    /// Inter, extra light, for the workspace number.
    Thin,
    /// JetBrains Mono, for labels.
    Mono,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextKey {
    text: Box<str>,
    face: Face,
    /// Font size in physical pixels, times 8.
    size: u32,
    /// Maximum width in physical pixels, 0 for unlimited.
    width: u32,
    lines: u8,
    /// Letter spacing in thousandths of the size.
    tracking: u16,
}

#[derive(Debug)]
pub struct Shaped {
    pub key: TextKey,
    /// Glyph and its offset from the block's top left.
    glyphs: Vec<(CacheKey, i32, i32)>,
    pub width: f32,
    pub height: f32,
}

/// Removes what has no business in a label: controls, newlines, bidi overrides.
pub fn sanitize(text: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max_chars * 4));
    let mut space = false;
    let mut count = 0;
    for c in text.chars().take(max_chars * 2) {
        let c = match c {
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' => continue,
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => ' ',
            c => c,
        };
        if c == ' ' {
            if space {
                continue;
            }
            space = true;
        } else {
            space = false;
        }
        out.push(c);
        count += 1;
        if count >= max_chars {
            break;
        }
    }
    out
}

pub struct Fonts {
    system: FontSystem,
    swash: SwashCache,
    shaped: HashMap<TextKey, Arc<Shaped>>,
    wanted: (String, String),
    sans: String,
    mono: String,
}

impl Fonts {
    pub fn new() -> Self {
        Self {
            system: FontSystem::new(),
            swash: SwashCache::new(),
            shaped: HashMap::new(),
            wanted: Default::default(),
            sans: "Inter".into(),
            mono: "JetBrains Mono".into(),
        }
    }

    /// Use the families from the config; unknown ones fall back.
    pub fn set_families(&mut self, sans: &str, mono: &str) {
        if self.wanted.0 == sans && self.wanted.1 == mono {
            return;
        }
        self.wanted = (sans.into(), mono.into());
        let system = &self.system;
        let pick = |wanted: &str, fallbacks: &[&str]| {
            std::iter::once(wanted)
                .chain(fallbacks.iter().copied())
                .find(|n| {
                    system.db().faces().any(|f| {
                        f.families
                            .iter()
                            .any(|(fam, _)| fam.eq_ignore_ascii_case(n))
                    })
                })
                .unwrap_or(wanted)
                .to_string()
        };
        self.sans = pick(
            sans,
            &["Inter", "Inter Variable", "Noto Sans", "DejaVu Sans"],
        );
        self.mono = pick(
            mono,
            &["JetBrains Mono", "Noto Sans Mono", "DejaVu Sans Mono"],
        );
        self.shaped.clear();
    }

    /// `size` and `width` in physical pixels.
    pub fn shape(
        &mut self,
        text: &str,
        face: Face,
        size: f32,
        width: Option<f32>,
        lines: u8,
        tracking: f32,
    ) -> Arc<Shaped> {
        let key = TextKey {
            text: sanitize(text, MAX_CHARS).into_boxed_str(),
            face,
            size: (size.clamp(4.0, 600.0) * 8.0) as u32,
            width: width.map_or(0, |w| w.max(1.0) as u32),
            lines: lines.max(1),
            tracking: (tracking * 1000.0) as u16,
        };
        if let Some(s) = self.shaped.get(&key) {
            return s.clone();
        }
        let shaped = Arc::new(self.shape_now(key.clone()));
        if self.shaped.len() >= MAX_SHAPED {
            self.shaped.clear();
        }
        self.shaped.insert(key, shaped.clone());
        shaped
    }

    fn shape_now(&mut self, key: TextKey) -> Shaped {
        let size = key.size as f32 / 8.0;
        let line = (size * 1.3).round();
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, line));
        let attrs = match key.face {
            Face::Sans => Attrs::new().family(Family::Name(&self.sans)),
            Face::Strong => Attrs::new()
                .family(Family::Name(&self.sans))
                .weight(Weight::SEMIBOLD),
            Face::Display => Attrs::new()
                .family(Family::Name(&self.sans))
                .weight(Weight::LIGHT),
            Face::Thin => Attrs::new()
                .family(Family::Name(&self.sans))
                .weight(Weight::EXTRA_LIGHT),
            Face::Mono => Attrs::new().family(Family::Name(&self.mono)),
        };
        let attrs = if key.tracking > 0 {
            attrs.letter_spacing(key.tracking as f32 / 1000.0)
        } else {
            attrs
        };
        if key.width > 0 && key.lines > 1 {
            buffer.set_wrap(Wrap::WordOrGlyph);
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(
                key.lines as usize,
            )));
        } else if key.width > 0 {
            buffer.set_wrap(Wrap::None);
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        } else {
            buffer.set_wrap(Wrap::None);
        }
        buffer.set_size((key.width > 0).then_some(key.width as f32), None);
        buffer.set_text(&key.text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);

        let mut glyphs = Vec::new();
        let mut w = 0.0_f32;
        let mut h = 0.0_f32;
        for (i, run) in buffer.layout_runs().enumerate() {
            if i >= key.lines as usize {
                break;
            }
            let baseline = run.line_y.round();
            // Right-to-left runs are laid out against the right edge; bring
            // them back so that every block starts at its own left.
            let min_x = run.glyphs.iter().map(|g| g.x).fold(f32::MAX, f32::min);
            let mut shift = if run.rtl && min_x.is_finite() {
                -min_x
            } else {
                0.0
            };
            // A wrapped line does not start with the space it broke at.
            if i > 0
                && !run.rtl
                && let Some(g) = run.glyphs.first()
                && run.text.get(g.start..g.end) == Some(" ")
            {
                shift = -g.w;
            }
            for g in run.glyphs {
                let p = g.physical((shift, 0.0), 1.0);
                glyphs.push((p.cache_key, p.x, p.y + baseline as i32));
            }
            w = w.max(run.line_w);
            h = run.line_top + run.line_height;
        }
        if key.width > 0 {
            w = w.min(key.width as f32);
        }
        Shaped {
            glyphs,
            width: w,
            height: if h > 0.0 { h } else { line },
            key,
        }
    }

    /// Makes room for the glyphs of a picture. Only between pictures.
    pub fn trim(&mut self) {
        if self.swash.image_cache.len() > MAX_GLYPHS {
            self.swash.image_cache.clear();
        }
    }

    /// Rasterises what [`Fonts::draw`] will need.
    pub fn prepare(&mut self, shaped: &Shaped) {
        for (cache_key, ..) in &shaped.glyphs {
            self.swash.get_image(&mut self.system, *cache_key);
        }
    }

    /// Draws into premultiplied BGRA pixels of `w` x `h`. Glyphs that were not
    /// prepared are left out.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        pixels: &mut [u8],
        w: i32,
        h: i32,
        shaped: &Shaped,
        x: i32,
        y: i32,
        color: Rgba,
    ) {
        // Keep glyphs inside their width: a single cluster wider than the
        // limit must not run over its neighbours.
        let right = if shaped.key.width > 0 {
            (x + shaped.key.width as i32 + 1).min(w)
        } else {
            w
        };
        for &(cache_key, gx, gy) in &shaped.glyphs {
            let Some(Some(image)) = self.swash.image_cache.get(&cache_key) else {
                continue;
            };
            let iw = image.placement.width as i32;
            let ih = image.placement.height as i32;
            let left = x + gx + image.placement.left;
            let top = y + gy - image.placement.top;
            let x0 = left.max(0);
            let x1 = (left + iw).min(right);
            let y0 = top.max(0);
            let y1 = (top + ih).min(h);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            match image.content {
                SwashContent::Mask => {
                    let len = (x1 - x0) as usize;
                    for py in y0..y1 {
                        let src_row = ((py - top) * iw + (x0 - left)) as usize;
                        let dst_row = ((py * w + x0) * 4) as usize;
                        let Some(src) = image.data.get(src_row..src_row + len) else {
                            continue;
                        };
                        let Some(dst) = pixels.get_mut(dst_row..dst_row + len * 4) else {
                            continue;
                        };
                        for (cov, d) in src.iter().zip(dst.as_chunks_mut::<4>().0) {
                            if *cov == 0 {
                                continue;
                            }
                            let a = mul(*cov, color.a);
                            blend(d, [mul(color.b, a), mul(color.g, a), mul(color.r, a), a]);
                        }
                    }
                }
                SwashContent::Color => {
                    for py in y0..y1 {
                        for px in x0..x1 {
                            let s = (((py - top) * iw + (px - left)) * 4) as usize;
                            let d = ((py * w + px) * 4) as usize;
                            let (Some(src), Some(dst)) =
                                (image.data.get(s..s + 4), pixels.get_mut(d..d + 4))
                            else {
                                continue;
                            };
                            let a = mul(src[3], color.a);
                            blend(dst, [mul(src[2], a), mul(src[1], a), mul(src[0], a), a]);
                        }
                    }
                }
                SwashContent::SubpixelMask => {}
            }
        }
    }
}

#[inline]
fn mul(a: u8, b: u8) -> u8 {
    let v = a as u32 * b as u32 + 127;
    ((v + (v >> 8)) >> 8) as u8
}

#[inline]
fn blend(dst: &mut [u8], src: [u8; 4]) {
    let inv = 255 - src[3];
    for (d, s) in dst.iter_mut().zip(src) {
        *d = s.saturating_add(mul(*d, inv));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_hostile_characters() {
        let s = sanitize("a\nb\t\tc\u{202e}d\u{0}e", 100);
        assert_eq!(s, "a b cd e");
        assert_eq!(sanitize(&"x".repeat(10_000), 50).chars().count(), 50);
    }

    #[test]
    fn long_text_is_elided_to_the_width() {
        let mut fonts = Fonts::new();
        fonts.set_families("Inter", "JetBrains Mono");
        for text in [
            "A very long window title that cannot possibly fit ".repeat(4),
            "עברית ארוכה מאוד שלא נכנסת בשום אופן לרוחב הזה ".repeat(4),
            "👩‍👩‍👧‍👦".repeat(60),
        ] {
            let s = fonts.shape(&text, Face::Sans, 14.0, Some(120.0), 1, 0.0);
            assert!(s.width <= 120.0, "{}", s.width);
            assert!(
                s.glyphs.iter().all(|g| g.1 > -20 && g.1 < 140),
                "{:?}",
                s.glyphs.iter().map(|g| g.1).collect::<Vec<_>>()
            );
        }
        let two = fonts.shape(&"word ".repeat(80), Face::Sans, 14.0, Some(120.0), 2, 0.0);
        assert!(two.height <= 2.0 * 19.0 + 1.0, "{}", two.height);
    }
}
