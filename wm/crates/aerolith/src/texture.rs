//! Shell pictures on the GPU. Smithay can only update a texture from a copy of
//! the whole picture, which is exactly what we do not want to keep.

use aerolith_shell::Tile;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::Offscreen;
use smithay::backend::renderer::gles::{GlesError, GlesRenderer, GlesTexture, ffi};
use smithay::utils::{Buffer, Rectangle};

pub type Error = GlesError;

pub fn whole(size: (u32, u32)) -> Rectangle<i32, Buffer> {
    Rectangle::from_size((size.0 as i32, size.1 as i32).into())
}

pub fn area(tile: &Tile) -> Rectangle<i32, Buffer> {
    let r = tile.rect;
    Rectangle::new((r.x, r.y).into(), (r.w, r.h).into())
}

/// An empty texture for premultiplied BGRA pixels.
pub fn create(renderer: &mut GlesRenderer, size: (u32, u32)) -> Result<GlesTexture, Error> {
    renderer.create_buffer(Fourcc::Argb8888, whole(size).size)
}

/// Copies tiles into a texture made by [`create`].
pub fn upload(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
    tiles: &[Tile],
) -> Result<(), Error> {
    use smithay::backend::renderer::Texture;
    let size = texture.size();
    let fits = |t: &&Tile| {
        let (r, skip) = (t.rect, t.skip);
        let inside = r.x >= 0 && r.y >= 0 && r.w > 0 && r.h > 0;
        let rows = t.pixels.len() / (t.stride.max(1) as usize * 4);
        inside
            && r.right() <= size.w
            && r.bottom() <= size.h
            && skip.0 >= 0
            && skip.1 >= 0
            && skip.0 + r.w <= t.stride
            && (skip.1 + r.h) as usize <= rows
    };
    // SAFETY: the texture belongs to this renderer's context and was made with
    // this format. `fits` keeps every read inside `pixels` and every write
    // inside the texture. Bindings and unpack state are put back.
    renderer.with_context(|gl| unsafe {
        gl.BindTexture(ffi::TEXTURE_2D, texture.tex_id());
        for name in [ffi::TEXTURE_WRAP_S, ffi::TEXTURE_WRAP_T] {
            gl.TexParameteri(ffi::TEXTURE_2D, name, ffi::CLAMP_TO_EDGE as i32);
        }
        for tile in tiles.iter().filter(fits) {
            let r = tile.rect;
            gl.PixelStorei(ffi::UNPACK_ROW_LENGTH, tile.stride);
            gl.PixelStorei(ffi::UNPACK_SKIP_PIXELS, tile.skip.0);
            gl.PixelStorei(ffi::UNPACK_SKIP_ROWS, tile.skip.1);
            gl.TexSubImage2D(
                ffi::TEXTURE_2D,
                0,
                r.x,
                r.y,
                r.w,
                r.h,
                ffi::BGRA_EXT,
                ffi::UNSIGNED_BYTE,
                tile.pixels.as_ptr().cast(),
            );
        }
        for name in [
            ffi::UNPACK_ROW_LENGTH,
            ffi::UNPACK_SKIP_PIXELS,
            ffi::UNPACK_SKIP_ROWS,
        ] {
            gl.PixelStorei(name, 0);
        }
        gl.BindTexture(ffi::TEXTURE_2D, 0);
    })
}
