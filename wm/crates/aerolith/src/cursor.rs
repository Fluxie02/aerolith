//! Pointer images from the Xcursor theme, first frame only: an animated
//! cursor would keep the compositor awake for decoration.

use std::collections::HashMap;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::input::pointer::CursorIcon;
use smithay::utils::{Physical, Point, Transform};
use xcursor::CursorTheme;
use xcursor::parser::{Image, parse_xcursor};

#[derive(Clone)]
pub struct CursorImage {
    pub buffer: MemoryRenderBuffer,
    pub hotspot: Point<i32, Physical>,
    /// Pixels.
    pub size: (i32, i32),
}

pub struct Cursors {
    theme: CursorTheme,
    size: u32,
    cache: HashMap<(CursorIcon, u32), CursorImage>,
}

impl Cursors {
    pub fn new(theme: &str, size: u32) -> Self {
        // Applications started from here use the same cursor.
        Cursors {
            theme: CursorTheme::load(theme),
            size,
            cache: HashMap::new(),
        }
    }

    /// Reads the file once per icon and scale.
    pub fn get(&mut self, icon: CursorIcon, scale: f64) -> CursorImage {
        let pixels = (self.size as f64 * scale).round().clamp(8.0, 512.0) as u32;
        if let Some(image) = self.cache.get(&(icon, pixels)) {
            return image.clone();
        }
        let image = self.load(icon, pixels).unwrap_or_else(|| arrow(pixels));
        self.cache.insert((icon, pixels), image.clone());
        image
    }

    fn load(&self, icon: CursorIcon, pixels: u32) -> Option<CursorImage> {
        let names = std::iter::once(icon.name())
            .chain(icon.alt_names().iter().copied())
            .chain(["default", "left_ptr"]);
        for name in names {
            let images = self
                .theme
                .load_icon(name)
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|data| parse_xcursor(&data));
            let best = images
                .into_iter()
                .flatten()
                .filter(|i| i.width > 0 && i.height > 0)
                .min_by_key(|i| (i.size as i32 - pixels as i32).abs());
            if let Some(image) = best {
                return Some(from_xcursor(&image));
            }
        }
        None
    }
}

fn from_xcursor(image: &Image) -> CursorImage {
    let size = (image.width as i32, image.height as i32);
    CursorImage {
        // The file has premultiplied ARGB in little endian; `pixels_rgba` is
        // exactly those bytes.
        buffer: MemoryRenderBuffer::from_slice(
            &image.pixels_rgba,
            Fourcc::Argb8888,
            size,
            1,
            Transform::Normal,
            None,
        ),
        hotspot: (image.xhot as i32, image.yhot as i32).into(),
        size,
    }
}

/// Without any theme installed: a plain arrow, white with a dark edge.
fn arrow(size: u32) -> CursorImage {
    let n = size as i32;
    let mut pixels = vec![0u8; (n * n * 4) as usize];
    let edge = (n / 16).max(1);
    for y in 0..n {
        for x in 0..n {
            // A right triangle with its tip at the origin.
            let inside = x <= y * 7 / 10 && y <= n * 9 / 10 - x * 3 / 10;
            let rim = x < edge || x > y * 7 / 10 - edge * 2 || y > n * 9 / 10 - x * 3 / 10 - edge;
            if inside {
                let at = ((y * n + x) * 4) as usize;
                let v = if rim { 16 } else { 240 };
                pixels[at..at + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
    }
    CursorImage {
        buffer: MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Argb8888,
            (n, n),
            1,
            Transform::Normal,
            None,
        ),
        hotspot: (0, 0).into(),
        size: (n, n),
    }
}
