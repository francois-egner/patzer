// Release builds open no console window on Windows.
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod art;
mod badges;
mod chesscom;
mod drills;
mod engine;
mod games;
mod gaps;
mod lichess;
mod pixel_ui;
mod learn;
mod library;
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
mod os;
mod pgn_file;
mod play;
mod puzzle;
mod repertoire;
mod review;
mod scout;
mod skins;
mod setup;
mod storage;
mod today;
mod ui;
mod update;

use gpui::{App, KeyBinding, Menu, MenuItem, actions};
use gpui_platform::application;

actions!(patzer, [Quit, CheckForUpdates]);

/// Prints problems of the window system and the graphics driver to the terminal.
struct Problems;

impl log::Log for Problems {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("{} {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    // An update is tried with this before it replaces the app.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{}", update::CURRENT);
        return;
    }
    let _ = log::set_logger(&Problems).map(|()| log::set_max_level(log::LevelFilter::Warn));
    storage::move_old_data();
    application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        // Cmd+Q (Ctrl+Q on Windows), plus the standard app menu that shows it.
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new(if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" }, Quit, None)]);
        cx.set_menus(vec![Menu {
            name: "Patzer".into(),
            items: vec![
                MenuItem::action("Check for Updates…", CheckForUpdates),
                MenuItem::separator(),
                MenuItem::action("Quit Patzer", Quit),
            ],
            disabled: false,
        }]);
        ui::open_main_window(cx);
    });
}
