//! Turns a job into pixels, redrawing only what differs from last time.

use crate::canvas::{Canvas, Op, copy_opaque, damage, replay};
use crate::media::Images;
use crate::text::Fonts;
use crate::theme::{Palette, Sizes};
use crate::{Job, Painted, Surface, draw};
use aerolith_config::BarEdge;
use aerolith_types::Rect;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tiny_skia::Pixmap;

struct Kept {
    ops: Vec<Op>,
    pixmap: Pixmap,
}

/// What the unchanging layer of a desktop was drawn from.
#[derive(PartialEq)]
struct LayerKey {
    size: (i32, i32),
    scale: u64,
    palette: Palette,
    factor: u32,
    bar: (bool, bool),
    wallpaper: Option<PathBuf>,
}

pub struct Painter {
    fonts: Fonts,
    images: Images,
    /// Per output.
    layers: HashMap<String, (LayerKey, Arc<Pixmap>)>,
    kept: HashMap<(Surface, String), Kept>,
}

/// Largest buffer side; anything bigger is a mistake upstream.
const MAX_SIDE: i32 = 16384;

impl Painter {
    /// Loads fonts; slow, call it on the painter thread.
    pub fn new() -> Self {
        Self {
            fonts: Fonts::new(),
            images: Images::default(),
            layers: HashMap::new(),
            kept: HashMap::new(),
        }
    }

    /// Drop caches kept for this output and surface.
    pub fn forget(&mut self, surface: Surface, output: &str) {
        self.kept.remove(&(surface, output.to_string()));
        if surface == Surface::Ground {
            self.layers.remove(output);
        }
    }

    /// The desktop's unchanging layer, drawn only when size or theme change.
    fn layer(
        &mut self,
        job: &Job,
        (size, physical, scale): ((i32, i32), (i32, i32), f64),
        palette: &Palette,
        sizes: &Sizes,
    ) -> Option<Arc<Pixmap>> {
        let config = &job.model.config;
        let key = LayerKey {
            size: physical,
            scale: scale.to_bits(),
            palette: *palette,
            factor: sizes.factor.to_bits(),
            bar: (config.bar.enabled, config.bar.edge == BarEdge::Top),
            wallpaper: config.desktop.wallpaper.clone(),
        };
        if let Some((k, picture)) = self.layers.get(&job.output)
            && *k == key
        {
            return Some(picture.clone());
        }
        let mut canvas = Canvas {
            scale: scale as f32,
            ops: Vec::new(),
            hits: Vec::new(),
            fonts: &mut self.fonts,
            images: &mut self.images,
        };
        draw::layer(&mut canvas, job, size, palette, sizes);
        let ops = canvas.ops;
        let mut picture = Pixmap::new(physical.0 as u32, physical.1 as u32)?;
        let full = Rect::new(0, 0, physical.0, physical.1);
        replay(&ops, &mut self.fonts, &mut picture, full);
        let picture = Arc::new(picture);
        self.layers
            .insert(job.output.clone(), (key, picture.clone()));
        Some(picture)
    }

    pub fn paint(&mut self, job: &Job) -> Painted {
        let scale = if job.scale.is_finite() {
            job.scale.clamp(0.25, 8.0)
        } else {
            1.0
        };
        let size = (job.size.0.max(1), job.size.1.max(1));
        let w = ((size.0 as f64 * scale).round() as i32).clamp(1, MAX_SIDE);
        let h = ((size.1 as f64 * scale).round() as i32).clamp(1, MAX_SIDE);

        let theme = &job.model.config.theme;
        self.fonts.set_families(&theme.font_sans, &theme.font_mono);
        let palette = Palette::new(&job.model.config, job.oled);
        let sizes = Sizes::new(&job.model.config);
        let layer = if job.surface == Surface::Ground {
            self.layer(job, (size, (w, h), scale), &palette, &sizes)
        } else {
            None
        };
        let mut canvas = Canvas {
            scale: scale as f32,
            ops: Vec::new(),
            hits: Vec::new(),
            fonts: &mut self.fonts,
            images: &mut self.images,
        };
        let opaque = draw::surface(&mut canvas, job, layer, size, &palette, &sizes);
        let Canvas { ops, mut hits, .. } = canvas;
        // Nothing can be clicked outside the surface.
        hits.retain_mut(|hit| {
            let r = hit.rect;
            let (x, y) = (r.x.max(0), r.y.max(0));
            let w = r.right().min(size.0) - x;
            let h = r.bottom().min(size.1) - y;
            hit.rect = Rect::new(x, y, w, h);
            w > 0 && h > 0
        });

        let key = (job.surface, job.output.clone());
        let previous = self
            .kept
            .remove(&key)
            .filter(|k| k.pixmap.width() == w as u32 && k.pixmap.height() == h as u32);
        let full = Rect::new(0, 0, w, h);
        let (pixmap, changed) = match previous {
            Some(mut k) => match damage(&k.ops, &ops, w, h) {
                Some(rects) => {
                    for r in &rects {
                        let Some(mut tile) = Pixmap::new(r.w as u32, r.h as u32) else {
                            continue;
                        };
                        replay(&ops, &mut self.fonts, &mut tile, *r);
                        copy_opaque(&tile, &mut k.pixmap, r.x, r.y);
                    }
                    (k.pixmap, Some(rects))
                }
                None => {
                    k.pixmap.data_mut().fill(0);
                    replay(&ops, &mut self.fonts, &mut k.pixmap, full);
                    (k.pixmap, None)
                }
            },
            None => {
                // A picture that covers everything is the start, not a
                // second copy over a cleared buffer.
                let (start, rest) = match ops.first() {
                    Some(Op::Image { img, x: 0, y: 0 })
                        if (img.width(), img.height()) == (w as u32, h as u32) =>
                    {
                        (Some(img.as_ref().clone()), &ops[1..])
                    }
                    _ => (Pixmap::new(w as u32, h as u32), &ops[..]),
                };
                let Some(mut pm) = start else {
                    return Painted {
                        width: 0,
                        height: 0,
                        pixels: Vec::new(),
                        opaque: false,
                        damage: None,
                        hits: Vec::new(),
                    };
                };
                replay(rest, &mut self.fonts, &mut pm, full);
                (pm, None)
            }
        };
        let painted = Painted {
            width: w as u32,
            height: h as u32,
            pixels: pixmap.data().to_vec(),
            opaque,
            damage: changed,
            hits,
        };
        self.kept.insert(key, Kept { ops, pixmap });
        painted
    }
}
