//! Painted artwork from assets/gfx (embedded by build.rs). Anything missing falls back to the
//! drawn graphics, so a theme or skin may be only partly painted.

use gpui::{Image, ImageFormat};
use image::{ImageBuffer, Rgba, imageops};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, OnceLock};

include!(concat!(env!("OUT_DIR"), "/art.rs"));

/// The PNG at assets/gfx/`key`.png.
pub fn raw(key: &str) -> Option<&'static [u8]> {
    FILES.binary_search_by(|(k, _)| (*k).cmp(key)).ok().map(|i| FILES[i].1)
}

/// The art `key` shrunk to `px` device pixels wide, as PNG bytes. Never enlarged.
/// The GPU samples without mipmaps, so big pictures must be shrunk here or they turn jagged.
pub fn png_at(key: &str, px: u32) -> Option<Vec<u8>> {
    let src = image::load_from_memory(raw(key)?).ok()?.to_rgba8();
    let out = shrink(&src, px.clamp(1, src.width()));
    let mut bytes = Cursor::new(Vec::new());
    out.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}

/// `src` resized to `w` pixels wide, aspect kept.
fn shrink(src: &image::RgbaImage, w: u32) -> image::RgbaImage {
    let h = (src.height() as u64 * w as u64 / src.width() as u64).max(1) as u32;
    // Filter with premultiplied alpha, or transparent pixels leave dark fringes.
    // Channels stay within 0..1: `resize` clamps float pixels to that range.
    let mut pre: ImageBuffer<Rgba<f32>, Vec<f32>> = ImageBuffer::new(src.width(), src.height());
    for (o, i) in pre.pixels_mut().zip(src.pixels()) {
        let a = i[3] as f32 / 255.0;
        let p = |v: u8| v as f32 / 255.0 * a;
        *o = Rgba([p(i[0]), p(i[1]), p(i[2]), a]);
    }
    let small = imageops::resize(&pre, w, h, imageops::FilterType::Lanczos3);
    let mut out = image::RgbaImage::new(w, h);
    for (o, i) in out.pixels_mut().zip(small.pixels()) {
        let a = i[3].clamp(0.0, 1.0);
        let c = |v: f32| if a > 0.001 { (v / a * 255.0).clamp(0.0, 255.0).round() as u8 } else { 0 };
        *o = Rgba([c(i[0]), c(i[1]), c(i[2]), (a * 255.0).round() as u8]);
    }
    out
}

/// The art `key` for a slot `size` layout pixels wide.
pub fn sized(key: &str, size: f32) -> Option<Arc<Image>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, u32), Arc<Image>>>> = OnceLock::new();
    let px = crate::badges::device_px(size);
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap();
    if let Some(i) = map.get(&(key.to_string(), px)) {
        return Some(i.clone());
    }
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, png_at(key, px)?));
    // Resizing the window makes new sizes; drop old ones now and then.
    if map.len() > 600 {
        map.clear();
    }
    map.insert((key.to_string(), px), image.clone());
    Some(image)
}

/// Interface art of the chosen window theme, such as "icon-home".
pub fn ui(name: &str, size: f32) -> Option<Arc<Image>> {
    sized(&format!("ui/{}/{name}", crate::ui::theme_id()), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinking_keeps_the_colour() {
        for alpha in [255, 128] {
            let src = image::RgbaImage::from_pixel(64, 64, Rgba([200, 120, 40, alpha]));
            let got = shrink(&src, 16).get_pixel(8, 8).0;
            for (g, w) in got.iter().zip([200u8, 120, 40, alpha]) {
                assert!(g.abs_diff(w) <= 1, "{got:?}");
            }
        }
    }
}
