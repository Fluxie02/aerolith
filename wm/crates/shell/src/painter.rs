//! Turns a job into tiles of pixels, drawing only what differs from last time.
//!
//! Between pictures only the list of what was drawn is kept, not the pixels:
//! the one copy of those is the compositor's texture.

use crate::canvas::{Canvas, List, damage, replay};
use crate::media::Images;
use crate::text::Fonts;
use crate::theme::{Palette, Sizes};
use crate::{Job, Painted, Surface, Tile, draw};
use aerolith_config::BarEdge;
use aerolith_types::Rect;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tiny_skia::Pixmap;

struct Kept {
    size: (i32, i32),
    /// Drawn first; the unchanging part of the desktop.
    base: Arc<List>,
    list: List,
}

/// What the unchanging part of a desktop was made from.
#[derive(PartialEq)]
struct BaseKey {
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
    bases: HashMap<String, (BaseKey, Arc<List>)>,
    /// For the other surfaces.
    no_base: Arc<List>,
    kept: HashMap<(Surface, String), Kept>,
    threads: usize,
}

/// Largest buffer side; anything bigger is a mistake upstream.
const MAX_SIDE: i32 = 16384;
/// Tiles are not larger than this, in pixels: 2 MB, so that the compositor can
/// upload a large picture between frames.
const TILE: i32 = 1 << 19;
/// Drawn around each tile and not used: that is where thin lines are cut off.
const MARGIN: i32 = 6;
/// Below this many pixels another thread costs more than it saves.
const WORTH_THREADS: i64 = 3 << 19;

fn widened(r: Rect) -> Rect {
    let m = MARGIN;
    Rect::new(r.x - m, r.y - m, r.w + 2 * m, r.h + 2 * m)
}

/// Cuts large areas into bands.
fn bands(areas: &[Rect]) -> Vec<Rect> {
    let mut out = Vec::with_capacity(areas.len());
    for a in areas {
        let rows = (TILE / a.w.max(1)).max(1);
        let mut y = a.y;
        while y < a.bottom() {
            let h = rows.min(a.bottom() - y);
            out.push(Rect::new(a.x, y, a.w, h));
            y += h;
        }
    }
    out
}

impl Painter {
    /// Loads fonts; slow, call it on the painter thread.
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        Self {
            fonts: Fonts::new(),
            images: Images::default(),
            bases: HashMap::new(),
            no_base: Arc::default(),
            kept: HashMap::new(),
            threads: cores.div_ceil(2).min(4),
        }
    }

    /// The compositor no longer has this picture.
    pub fn forget(&mut self, surface: Surface, output: &str) {
        self.kept.remove(&(surface, output.to_string()));
        if surface == Surface::Ground {
            self.bases.remove(output);
        }
    }

    /// The desktop's unchanging part, listed only when size or theme change.
    fn base(
        &mut self,
        job: &Job,
        (size, physical, scale): ((i32, i32), (i32, i32), f64),
        palette: &Palette,
        sizes: &Sizes,
    ) -> Arc<List> {
        let config = &job.model.config;
        let key = BaseKey {
            size: physical,
            scale: scale.to_bits(),
            palette: *palette,
            factor: sizes.factor.to_bits(),
            bar: (config.bar.enabled, config.bar.edge == BarEdge::Top),
            wallpaper: config.desktop.wallpaper.clone(),
        };
        if let Some((k, list)) = self.bases.get(&job.output)
            && *k == key
        {
            return list.clone();
        }
        let mut canvas = Canvas {
            scale: scale as f32,
            ops: Vec::new(),
            hits: Vec::new(),
            fonts: &mut self.fonts,
            images: &mut self.images,
        };
        draw::layer(&mut canvas, job, size, palette, sizes);
        let list = Arc::new(List::new(canvas.ops));
        self.bases.insert(job.output.clone(), (key, list.clone()));
        list
    }

    /// Draws areas that do not overlap, on several threads if they are large.
    fn tiles(&mut self, lists: [&List; 2], areas: &[Rect]) -> Vec<Tile> {
        self.fonts.trim();
        for area in areas {
            for list in lists {
                list.prepare(&mut self.fonts, widened(*area));
            }
        }
        let fonts = &self.fonts;
        let draw = |rect: Rect| {
            let drawn = widened(rect);
            let mut tile = Pixmap::new(drawn.w as u32, drawn.h as u32)?;
            for list in lists {
                replay(list, fonts, &mut tile, drawn);
            }
            Some(Tile {
                rect,
                pixels: tile.take(),
                stride: drawn.w,
                skip: (MARGIN, MARGIN),
            })
        };
        let bands = bands(areas);
        let pixels: i64 = areas.iter().map(|a| a.w as i64 * a.h as i64).sum();
        let threads = self.threads.min(bands.len());
        if threads < 2 || pixels < WORTH_THREADS {
            return bands.into_iter().filter_map(draw).collect();
        }
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            while let Some(rect) = bands.get(next.fetch_add(1, Ordering::Relaxed)) {
                done.extend(draw(*rect));
            }
            done
        };
        std::thread::scope(|scope| {
            let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
            let mut tiles = work();
            for other in others {
                match other.join() {
                    Ok(more) => tiles.extend(more),
                    Err(panic) => std::panic::resume_unwind(panic),
                }
            }
            tiles
        })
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
        let base = if job.surface == Surface::Ground {
            self.base(job, (size, (w, h), scale), &palette, &sizes)
        } else {
            self.no_base.clone()
        };
        let mut canvas = Canvas {
            scale: scale as f32,
            ops: Vec::new(),
            hits: Vec::new(),
            fonts: &mut self.fonts,
            images: &mut self.images,
        };
        let opaque = draw::surface(&mut canvas, job, size, &palette, &sizes);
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

        let list = List::new(ops);
        let key = (job.surface, job.output.clone());
        let changed = self
            .kept
            .remove(&key)
            .filter(|k| k.size == (w, h) && Arc::ptr_eq(&k.base, &base))
            .and_then(|k| damage(&k.list, &list, w, h));
        let whole = changed.is_none();
        let areas = changed.unwrap_or_else(|| vec![Rect::new(0, 0, w, h)]);
        let tiles = self.tiles([&base, &list], &areas);
        let kept = Kept {
            size: (w, h),
            base,
            list,
        };
        self.kept.insert(key, kept);
        Painted {
            width: w as u32,
            height: h as u32,
            opaque,
            whole,
            tiles,
            hits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_the_area_once() {
        let areas = [Rect::new(3, 5, 3840, 2160), Rect::new(0, 3000, 10, 10)];
        let bands = bands(&areas);
        let size = |r: &Rect| r.w as i64 * r.h as i64;
        assert_eq!(
            bands.iter().map(size).sum::<i64>(),
            areas.iter().map(size).sum::<i64>()
        );
        for (i, a) in bands.iter().enumerate() {
            assert!(size(a) <= TILE as i64 && a.w > 0 && a.h > 0);
            assert!(bands[i + 1..].iter().all(|b| !a.intersects(b)));
        }
        // Wider than a tile has pixels: still one row at a time.
        assert_eq!(super::bands(&[Rect::new(0, 0, TILE + 1, 2)]).len(), 2);
    }
}
