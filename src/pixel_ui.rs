//! Pixel Arcade interface sprites: sidebar icons, grade badges and the knight mascot.
//!
//! The pictures were cut from mockups/pixel-sheets/ (see mockups/pixel-ui-prompt.md).
//! They are drawn through a tiny SVG at the exact on-screen pixel size with
//! nearest-neighbour sampling, so the pixels stay hard at any scale.

use crate::review::Class;
use gpui::Image;
use std::sync::Arc;

macro_rules! png {
    ($name:literal) => {
        include_bytes!(concat!("../assets/theme-pixel/", $name, ".png")) as &[u8]
    };
}

/// In the order of `ui_shell::Icon`.
const ICONS: [&[u8]; 10] = [
    png!("icon-home"),
    png!("icon-games"),
    png!("icon-review"),
    png!("icon-play"),
    png!("icon-puzzles"),
    png!("icon-appearance"),
    png!("icon-analysis"),
    png!("icon-watch"),
    png!("icon-community"),
    png!("icon-events"),
];

/// Whether icon number `i` has a sprite.
pub fn has_icon(i: usize) -> bool {
    i < ICONS.len()
}

/// In the order of `Class::ALL`.
const BADGES: [&[u8]; 10] = [
    png!("badge-brilliant"),
    png!("badge-great"),
    png!("badge-best"),
    png!("badge-excellent"),
    png!("badge-good"),
    png!("badge-book"),
    png!("badge-inaccuracy"),
    png!("badge-mistake"),
    png!("badge-miss"),
    png!("badge-blunder"),
];

const MASCOT: [&[u8]; 4] = [png!("mascot-idle"), png!("mascot-thinking"), png!("mascot-happy"), png!("mascot-sad")];

/// Whether the interface uses the pixel sprites: while the Pixel arcade window theme is chosen.
pub fn active() -> bool {
    crate::ui::pixel_sprites()
}

/// Whether there is a mascot to show: every painted theme has one, as does Pixel arcade.
pub fn has_mascot() -> bool {
    active() || crate::art::raw(&format!("ui/{}/mascot-idle", crate::ui::theme_id())).is_some()
}

#[derive(Clone, Copy)]
pub enum Mood {
    Idle = 0,
    Thinking = 1,
    Happy = 2,
    Sad = 3,
}

impl Mood {
    /// How the mascot reacts to a graded move.
    pub fn for_class(c: Class) -> Mood {
        match c {
            Class::Brilliant | Class::Great | Class::Best | Class::Excellent => Mood::Happy,
            Class::Good | Class::Book => Mood::Idle,
            Class::Inaccuracy | Class::Mistake | Class::Miss | Class::Blunder => Mood::Sad,
        }
    }
}

/// Width and height stored in a PNG header.
fn png_size(b: &[u8]) -> (u32, u32) {
    let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (be(16), be(20))
}

fn sprite(key: u32, bytes: &'static [u8], size: f32) -> Arc<Image> {
    let px = crate::badges::device_px(size);
    crate::badges::cached(key, px, || {
        let (w, h) = png_size(bytes);
        let url = crate::skins::data_url("image/png", bytes);
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{px}" height="{px}"><image href="{url}" width="{w}" height="{h}" image-rendering="optimizeSpeed"/></svg>"#
        )
    })
}

/// Sidebar icon number `i` (`Icon as usize`).
pub fn icon(i: usize, size: f32) -> Arc<Image> {
    sprite(1000 + i as u32, ICONS[i.min(ICONS.len() - 1)], size)
}

pub fn badge(class: Class, size: f32) -> Arc<Image> {
    let i = Class::ALL.iter().position(|&c| c == class).unwrap_or(0);
    sprite(1100 + i as u32, BADGES[i], size)
}

pub fn mascot(mood: Mood, size: f32) -> Arc<Image> {
    let name = ["idle", "thinking", "happy", "sad"][mood as usize];
    if let Some(i) = crate::art::ui(&format!("mascot-{name}"), size) {
        return i;
    }
    sprite(1200 + mood as u32, MASCOT[mood as usize], size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_are_square_pngs() {
        for b in ICONS.iter().chain(BADGES.iter()).chain(MASCOT.iter()) {
            assert_eq!(&b[1..4], b"PNG");
            let (w, h) = png_size(b);
            assert!(w == h && (16..=64).contains(&w), "{w}x{h}");
        }
    }
}
