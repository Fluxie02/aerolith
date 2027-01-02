//! Icons and wallpapers, decoded once into BGRA pixmaps and cached with a bound.

use resvg::usvg;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia::{IntSize, Pixmap, Transform};

const MAX_ICONS: usize = 200;
const MAX_FILE: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub struct Images {
    icons: HashMap<(PathBuf, u32), Option<Arc<Pixmap>>>,
    wallpapers: HashMap<(PathBuf, u32, u32), Option<Arc<Pixmap>>>,
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read(path).ok()
}

fn decode_raster(data: &[u8]) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.into_rgba8())
}

/// Straight RGBA to a premultiplied BGRA pixmap.
fn to_pixmap(img: image::RgbaImage) -> Option<Pixmap> {
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        let m = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        let (r, g, b) = (m(p[0]), m(p[1]), m(p[2]));
        p[0] = b;
        p[1] = g;
        p[2] = r;
    }
    Pixmap::from_vec(data, IntSize::from_wh(w, h)?)
}

fn load_icon(path: &Path, size: u32) -> Option<Pixmap> {
    let data = read(path)?;
    let svg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"));
    if svg {
        let tree = usvg::Tree::from_data(
            &data,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .ok()?;
        let mut pm = Pixmap::new(size, size)?;
        let s = tree.size();
        let k = size as f32 / s.width().max(s.height()).max(1.0);
        let tx = (size as f32 - s.width() * k) / 2.0;
        let ty = (size as f32 - s.height() * k) / 2.0;
        resvg::render(
            &tree,
            Transform::from_row(k, 0.0, 0.0, k, tx, ty),
            &mut pm.as_mut(),
        );
        for p in pm.data_mut().as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        Some(pm)
    } else {
        let img = decode_raster(&data)?;
        let img = image::imageops::resize(&img, size, size, image::imageops::FilterType::Triangle);
        to_pixmap(img)
    }
}

fn load_wallpaper(path: &Path, w: u32, h: u32) -> Option<Pixmap> {
    let img = decode_raster(&read(path)?)?;
    let (iw, ih) = img.dimensions();
    // Cover: crop the source to the output's shape, then scale.
    let (cw, ch) = if iw as u64 * h as u64 > ih as u64 * w as u64 {
        ((ih as u64 * w as u64 / h as u64) as u32, ih)
    } else {
        (iw, (iw as u64 * h as u64 / w as u64) as u32)
    };
    let crop = image::imageops::crop_imm(&img, (iw - cw) / 2, (ih - ch) / 2, cw.max(1), ch.max(1));
    let scaled = image::imageops::resize(&*crop, w, h, image::imageops::FilterType::Triangle);
    let mut pm = to_pixmap(scaled)?;
    // The desktop is opaque.
    for p in pm.data_mut().as_chunks_mut::<4>().0 {
        p[3] = 255;
    }
    Some(pm)
}

impl Images {
    pub fn icon(&mut self, path: &Path, size: u32) -> Option<Arc<Pixmap>> {
        let size = size.clamp(1, 512);
        let key = (path.to_path_buf(), size);
        if let Some(v) = self.icons.get(&key) {
            return v.clone();
        }
        let v = load_icon(path, size).map(Arc::new);
        if self.icons.len() >= MAX_ICONS {
            self.icons.clear();
        }
        self.icons.insert(key, v.clone());
        v
    }

    /// The picture last asked for could be read.
    pub fn has_wallpaper(&self, path: &Path) -> bool {
        self.wallpapers
            .iter()
            .any(|(k, v)| k.0 == path && v.is_some())
    }

    pub fn wallpaper(&mut self, path: &Path, w: u32, h: u32) -> Option<Arc<Pixmap>> {
        let key = (path.to_path_buf(), w, h);
        if let Some(v) = self.wallpapers.get(&key) {
            return v.clone();
        }
        let v = load_wallpaper(path, w.max(1), h.max(1)).map(Arc::new);
        if v.is_none() {
            tracing::warn!("cannot read wallpaper {}", path.display());
        }
        // The one before is not needed again.
        self.wallpapers.retain(|k, _| k.0 == path);
        if self.wallpapers.len() >= 4 {
            self.wallpapers.clear();
        }
        self.wallpapers.insert(key, v.clone());
        v
    }
}
