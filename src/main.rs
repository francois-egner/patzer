mod art;
mod badges;
mod chesscom;
mod engine;
mod games;
mod lichess;
mod pixel_ui;
mod learn;
mod lessons;
mod li_events;
mod li_explore;
mod li_play;
mod li_puzzle;
mod li_social;
mod li_watch;
mod insights;
mod mistakes;
mod offline;
mod pgn_file;
mod play;
mod puzzle;
mod repertoire;
mod review;
mod skins;
mod storage;
mod ui;

use gpui::{App, KeyBinding, Menu, MenuItem, actions};
use gpui_platform::application;

actions!(patzer, [Quit]);

fn main() {
    storage::move_old_data();
    application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        // Cmd+Q, plus the standard app menu that shows it.
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus(vec![Menu {
            name: "Patzer".into(),
            items: vec![MenuItem::action("Quit Patzer", Quit)],
            disabled: false,
        }]);
        ui::open_main_window(cx);
    });
}
