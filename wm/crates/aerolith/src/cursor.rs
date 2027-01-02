//! Pointer images from the Xcursor theme, first frame only: an animated
//! cursor would keep the compositor awake for decoration.

use std::collections::HashMap;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::input::pointer::CursorIcon;
use smithay::utils::{Physical, Point, Transform};
use xcursor::CursorTheme;
use xcursor::parser::parse_xcursor;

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
        Cursors {
            theme: CursorTheme::load(theme),
            size,
            cache: HashMap::new(),
        }
    }

    /// Reads the file once per icon and scale.
    pub fn get(&mut self, icon: CursorIcon, scale: f64) -> CursorImage {
        let pixels = (self.size as f64 * scale).round().clamp(8.0, 512.0) as u32;
        let theme = &self.theme;
        self.cache
            .entry((icon, pixels))
            .or_insert_with(|| load(theme, icon, pixels).unwrap_or_else(|| arrow(pixels)))
            .clone()
    }
}

fn load(theme: &CursorTheme, icon: CursorIcon, pixels: u32) -> Option<CursorImage> {
    let mut names = std::iter::once(icon.name())
        .chain(icon.alt_names().iter().copied())
        .chain(["default", "left_ptr"]);
    names.find_map(|name| {
        let data = std::fs::read(theme.load_icon(name)?).ok()?;
        let i = parse_xcursor(&data)?
            .into_iter()
            .filter(|i| i.width > 0 && i.height > 0)
            .min_by_key(|i| (i.size as i32 - pixels as i32).abs())?;
        // The file has premultiplied ARGB in little endian; `pixels_rgba` is
        // exactly those bytes.
        let size = (i.width as i32, i.height as i32);
        let hotspot = (i.xhot as i32, i.yhot as i32);
        Some(cursor(&i.pixels_rgba, size, hotspot))
    })
}

fn cursor(argb: &[u8], size: (i32, i32), hotspot: (i32, i32)) -> CursorImage {
    let format = Fourcc::Argb8888;
    CursorImage {
        buffer: MemoryRenderBuffer::from_slice(argb, format, size, 1, Transform::Normal, None),
        hotspot: hotspot.into(),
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
    cursor(&pixels, (n, n), (0, 0))
}
