//! How a finished game is shown in lists: the pixel-art result badge and the final position.

use super::*;
use crate::games::Game;
use gpui::{Image, ImageFormat};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The result of a game as a picture `size` wide with its word underneath.
pub(super) fn emblem(outcome: &str, size: f32) -> gpui::Div {
    static ART: OnceLock<[Arc<Image>; 3]> = OnceLock::new();
    let [won, draw, lost] = ART.get_or_init(|| {
        [
            include_bytes!("../assets/badges/won.png").as_slice(),
            include_bytes!("../assets/badges/draw.png"),
            include_bytes!("../assets/badges/lost.png"),
        ]
        .map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec())))
    });
    let (art, name, color, word) = match outcome {
        "win" => (won, "result-won", th().win, "WON"),
        "draw" => (draw, "result-draw", th().draw, "DRAW"),
        _ => (lost, "result-lost", th().loss, "LOST"),
    };
    let k = size / 56.0;
    div()
        .w(u(size))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .child(img(crate::art::ui(name, size).unwrap_or_else(|| art.clone())).size(u(size)))
        .child(
            div()
                .text_size(u((11.0 * k).max(9.0)))
                .line_height(u((15.0 * k).max(12.0)))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(rgb(color))
                .child(word),
        )
}

/// The last position of a game and its length in moves. None if the PGN does not parse.
pub(super) fn ending(g: &Game) -> Option<(Chess, usize)> {
    thread_local! {
        static CACHE: RefCell<HashMap<String, Option<(Chess, usize)>>> = Default::default();
    }
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(g.id())
            .or_insert_with(|| {
                let p = review::parse_pgn(&g.pgn).ok()?;
                Some((p.positions.last()?.clone(), p.moves.len().div_ceil(2)))
            })
            .clone()
    })
}
