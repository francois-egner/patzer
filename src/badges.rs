//! Grade badges drawn as SVG, so every symbol sits exactly in the middle of its circle.

use crate::review::Class;
use gpui::{Image, ImageFormat};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Screen pixels per layout pixel (2 on Retina). Updated every frame by the window.
static SCALE: AtomicU32 = AtomicU32::new(0x4000_0000); // 2.0f32

pub fn set_scale(scale: f32) {
    SCALE.store(scale.to_bits(), Ordering::Relaxed);
}

/// Pixel size to rasterise an image shown `size` layout pixels wide.
/// GPUI draws an SVG at its own width/height, so drawing it at the exact
/// on-screen size avoids jagged (shrunk) or blurry (stretched) edges.
pub fn device_px(size: f32) -> u32 {
    (size * f32::from_bits(SCALE.load(Ordering::Relaxed))).round().max(1.0) as u32
}

/// Caches one rasterised SVG per (key, pixel size).
pub fn cached(key: u32, px: u32, make: impl FnOnce() -> String) -> Arc<Image> {
    static CACHE: OnceLock<Mutex<HashMap<(u32, u32), Arc<Image>>>> = OnceLock::new();
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap();
    map.entry((key, px))
        .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, make().into_bytes())))
        .clone()
}

/// "!" centred on x = `cx`, drawn in a 100x100 box.
fn excl(cx: f32) -> String {
    format!(r#"<rect x="{}" y="22" width="13" height="37" rx="6.5"/><circle cx="{cx}" cy="73" r="7"/>"#, cx - 6.5)
}

/// "?" centred on x = `cx`.
fn quest(cx: f32) -> String {
    let (l, r) = (cx - 13.0, cx + 13.0);
    format!(
        r#"<path d="M{l} 36 C{l} 20 {r} 20 {r} 36 C{r} 46 {cx} 47 {cx} 57" fill="none" stroke-width="12" stroke-linecap="round"/><circle cx="{cx}" cy="73" r="7"/>"#
    )
}

/// Shrinks a group around the centre so two-character symbols fit the circle.
fn shrink(inner: String, k: f32) -> String {
    format!(r#"<g transform="translate(50 50) scale({k}) translate(-50 -50)">{inner}</g>"#)
}

fn symbol(class: Class) -> String {
    match class {
        Class::Brilliant => shrink(format!("{}{}", excl(37.0), excl(63.0)), 0.95),
        Class::Great => excl(50.0),
        Class::Best => r#"<polygon points="50,20 58.8,39.9 80.4,42.1 64.2,56.6 68.8,77.9 50,67 31.2,77.9 35.8,56.6 19.6,42.1 41.2,39.9"/>"#.into(),
        Class::Excellent | Class::Good => {
            r#"<polyline points="29,52 43,66 71,36" fill="none" stroke-width="12" stroke-linecap="round" stroke-linejoin="round"/>"#.into()
        }
        Class::Book => r#"<path d="M23 31 Q36 25 48 33 V73 Q36 65 23 71 Z"/><path d="M77 31 Q64 25 52 33 V73 Q64 65 77 71 Z"/>"#.into(),
        Class::Inaccuracy => shrink(format!("{}{}", quest(36.0), excl(69.0)), 0.85),
        Class::Mistake => quest(50.0),
        Class::Miss => {
            r#"<path d="M34 34 L66 66 M66 34 L34 66" fill="none" stroke-width="12" stroke-linecap="round"/>"#.into()
        }
        Class::Blunder => shrink(format!("{}{}", quest(32.0), quest(68.0)), 0.8),
    }
}

/// Dark or light ink, whichever reads better on the badge colour.
fn ink(c: u32) -> u32 {
    let (r, g, b) = ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff);
    let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
    if lum > 0.6 { 0x0f1a2c } else { 0xffffff }
}

fn svg(class: Class, px: u32) -> String {
    let fill = class.color();
    let ink = ink(fill);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="{px}" height="{px}"><circle cx="50" cy="50" r="50" fill="#{fill:06x}"/><g fill="#{ink:06x}" stroke="#{ink:06x}" stroke-width="0">{}</g></svg>"##,
        symbol(class)
    )
}

/// The badge for `class`, drawn for a `size`-pixel-wide slot.
pub fn image(class: Class, size: f32) -> Arc<Image> {
    if let Some(i) = crate::art::ui(&format!("badge-{}", class.name().to_lowercase()), size) {
        return i;
    }
    if crate::pixel_ui::active() {
        return crate::pixel_ui::badge(class, size);
    }
    let i = Class::ALL.iter().position(|&c| c == class).unwrap_or(0) as u32;
    let px = device_px(size);
    cached(100 + i, px, || svg(class, px))
}

#[cfg(test)]
mod tests {
    /// Writes every badge as SVG so it can be looked at: BADGE_DIR=dir cargo test dump_badges -- --ignored
    #[test]
    #[ignore]
    fn dump_badges() {
        let dir = std::env::var("BADGE_DIR").expect("BADGE_DIR");
        for c in crate::review::Class::ALL {
            std::fs::write(format!("{dir}/{}.svg", c.name()), super::svg(c, 100)).unwrap();
        }
    }
}
