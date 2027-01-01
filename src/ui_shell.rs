//! The window frame around the screens: sidebar navigation, the Home screen and
//! the Appearance screen (skins, board settings, importing your own skin).

use super::*;
use crate::skins;
use board_view::{MoveInput, mini_board};
use gpui::{ExternalPaths, Image, ImageFormat, PathPromptOptions};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

pub(super) const SIDEBAR_W: f32 = 212.0;

// ----- icons -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Icon {
    Home,
    Games,
    Review,
    Play,
    Puzzles,
    Appearance,
    Analysis,
    Watch,
    Community,
    Events,
    Learn,
    Training,
    Offline,
}

fn icon_body(i: Icon) -> &'static str {
    match i {
        Icon::Home => r#"<path d="M4 11 12 4.5 20 11v8.5h-5.5v-5h-5v5H4z" stroke-linejoin="round"/>"#,
        Icon::Games => r#"<path d="M5 6h14M5 12h14M5 18h9" stroke-linecap="round"/>"#,
        Icon::Review => r#"<path d="M3.5 17 9 11l4 3.5 7.5-8" stroke-linecap="round" stroke-linejoin="round"/><path d="M15 6.5h5.5V12" stroke-linecap="round" stroke-linejoin="round"/>"#,
        Icon::Play => r#"<circle cx="12" cy="13.5" r="7"/><path d="M12 13.5V9.5M10 3h4M18.5 6.5l1.5-1.5" stroke-linecap="round"/>"#,
        Icon::Puzzles => r#"<path d="M5 5h4.2a2.3 2.3 0 1 1 4.6 0H18v4.2a2.3 2.3 0 1 1 0 4.6V19h-4.2a2.3 2.3 0 1 0-4.6 0H5v-4.2a2.3 2.3 0 1 0 0-4.6z" stroke-linejoin="round"/>"#,
        Icon::Analysis => r#"<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5" stroke-linecap="round"/><path d="M8 12.5 10 10l1.5 1.5L13.5 9" stroke-linecap="round" stroke-linejoin="round"/>"#,
        Icon::Watch => r#"<rect x="3.5" y="6" width="17" height="12" rx="2"/><path d="m8.5 3 3.5 3 3.5-3M10.5 10v4.5l4-2.25z" stroke-linejoin="round" stroke-linecap="round"/>"#,
        Icon::Community => r#"<circle cx="9" cy="9" r="3.2"/><path d="M3.5 19c.6-3.2 2.8-5 5.5-5s4.9 1.8 5.5 5" stroke-linecap="round"/><circle cx="16.5" cy="8.5" r="2.5"/><path d="M15.5 13.6c2.6-.4 4.5 1.2 5 4.4" stroke-linecap="round"/>"#,
        Icon::Events => r#"<path d="M7.5 4h9v4.5a4.5 4.5 0 0 1-9 0zM7.5 6H4.5a3 3 0 0 0 3 3.5M16.5 6h3a3 3 0 0 1-3 3.5M12 13v3.5M8.5 20h7M9.5 20l.8-3.5h3.4l.8 3.5" stroke-linejoin="round" stroke-linecap="round"/>"#,
        Icon::Learn => r#"<path d="M2.5 9.5 12 5l9.5 4.5L12 14z" stroke-linejoin="round"/><path d="M6.5 11.5v4.5c1.5 1.5 3.4 2.2 5.5 2.2s4-.7 5.5-2.2v-4.5M21.5 9.5v5" stroke-linecap="round" stroke-linejoin="round"/>"#,
        Icon::Training => r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3.6"/><path d="M12 2v3.5M12 18.5V22M2 12h3.5M18.5 12H22" stroke-linecap="round"/>"#,
        Icon::Offline => r#"<rect x="7" y="7" width="10" height="10" rx="1.5"/><path d="M10 3.5V7M14 3.5V7M10 17v3.5M14 17v3.5M3.5 10H7M3.5 14H7M17 10h3.5M17 14h3.5" stroke-linecap="round"/>"#,
        Icon::Appearance => r#"<path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.3 0 1.8-1 1.2-2-.7-1.3.2-2.7 1.7-2.7h2.1a3.5 3.5 0 0 0 3.5-3.5C20.5 7.2 16.7 3.5 12 3.5z"/><circle cx="8" cy="11" r="1.2" fill="currentColor"/><circle cx="11.5" cy="7.5" r="1.2" fill="currentColor"/><circle cx="16" cy="9" r="1.2" fill="currentColor"/>"#,
    }
}

pub(super) fn icon(i: Icon, color: u32, size: f32) -> gpui::Img {
    let name = match i {
        Icon::Home => "home",
        Icon::Games => "games",
        Icon::Review => "review",
        Icon::Play => "play",
        Icon::Puzzles => "puzzles",
        Icon::Appearance => "appearance",
        Icon::Analysis => "analysis",
        Icon::Watch => "watch",
        Icon::Community => "community",
        Icon::Events => "events",
        Icon::Learn => "learn",
        Icon::Training => "training",
        Icon::Offline => "offline",
    };
    if let Some(art) = crate::art::ui(&format!("icon-{name}"), size) {
        return img(art).size(u(size)).when(color == th().faint, |d| d.opacity(0.4));
    }
    // Icons without a sprite use the drawn one in the pixel theme too.
    if crate::pixel_ui::active() && crate::pixel_ui::has_icon(i as usize) {
        // Coloured sprites: a disabled entry is shown faded instead of greyed.
        let faded = color == th().faint;
        return img(crate::pixel_ui::icon(i as usize, size)).size(u(size)).when(faded, |d| d.opacity(0.4));
    }
    static CACHE: OnceLock<Mutex<HashMap<(u8, u32, u32), Arc<Image>>>> = OnceLock::new();
    let px = badges::device_px(size);
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap();
    let image = map
        .entry((i as u8, color, px))
        .or_insert_with(|| {
            let body = icon_body(i).replace("currentColor", &format!("#{color:06x}"));
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="{px}" height="{px}" fill="none" stroke="#{color:06x}" stroke-width="1.8">{body}</svg>"##
            );
            Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
        })
        .clone();
    img(image).size(u(size))
}

// ----- small controls ----------------------------------------------------------

/// A segmented control: one button per option, `on` marks the chosen one.
pub(super) fn seg_button(id: SharedString, label: &'static str, on: bool) -> gpui::Stateful<gpui::Div> {
    let b = div()
        .id(id)
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .h(u(30.))
        .px(u(12.))
        .rounded(rad(7.))
        .text_size(u(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label);
    if on {
        b.bg(rgb(th().surface)).text_color(rgb(th().text)).shadow(soft_shadow(1., 3., 0.2))
    } else {
        b.text_color(rgb(th().muted)).hover(|s| s.text_color(rgb(th().text)))
    }
}

pub(super) fn seg_box() -> gpui::Div {
    div().flex().gap(u(2.)).p(u(3.)).rounded(rad(9.)).bg(rgb(th().raised))
}

pub(super) fn switch(id: &'static str, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w(u(38.))
        .h(u(22.))
        .flex_shrink_0()
        .rounded(round_r())
        .p(u(3.))
        .cursor_pointer()
        .bg(rgb(if on { th().brass } else { th().line }))
        .flex()
        .when(on, |d| d.justify_end())
        .child(div().size(u(16.)).rounded(round_r()).bg(rgb(0xffffff)))
}

pub(super) fn setting_row(title: &'static str, sub: &'static str, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(u(16.))
        .py(u(12.))
        .border_b_1()
        .border_color(rgb(th().line))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(u(2.))
                .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(sub)),
        )
        .child(control)
}

pub(super) fn page_title(title: &str, sub: &str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(u(4.))
        .child(div().font_family(title_font()).text_size(u(28.)).font_weight(FontWeight::BOLD).child(title.to_string()))
        .child(div().text_size(u(14.)).text_color(rgb(th().muted)).child(sub.to_string()))
}

// ----- skin import ---------------------------------------------------------------

#[derive(Default)]
pub(super) struct ImportDraft {
    pub(super) name: String,
    pub(super) naming: bool,
    board: Option<PathBuf>,
    tiles: Option<(PathBuf, PathBuf)>,
    pieces: Vec<((bool, Role), PathBuf)>,
    unknown: Vec<String>,
    preview: Option<Arc<skins::Skin>>,
    version: u32,
    message: Option<(bool, String)>,
}

impl ImportDraft {
    fn is_empty(&self) -> bool {
        self.board.is_none() && self.tiles.is_none() && self.pieces.is_empty()
    }
}

#[derive(Clone, Copy)]
enum Target {
    Board,
    Pieces,
}

/// Files in the given paths, opening folders one level deep (and their subfolders).
fn expand(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(p) {
                let mut inner: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
                inner.sort();
                out.extend(expand(&inner));
            }
        } else {
            out.push(p.clone());
        }
    }
    out
}

fn skins_dir() -> PathBuf {
    storage::data_dir().join("skins")
}

/// Loads the imported skins and selects the saved one.
pub(super) fn init_skins(look: &storage::Look) {
    skins::reload(&skins_dir());
    skins::set_current(&look.skin);
    skins::set_pieces(&look.pieces);
}

impl ChessApp {
    pub(super) fn save_look(&mut self) {
        storage::save_config(&self.cfg);
    }

    /// Switches the window theme and picks its matching board, which can still be changed after.
    fn set_app_theme(&mut self, id: &'static str, cx: &mut Context<Self>) {
        set_theme(id);
        self.cfg.look.app_theme = id.to_string();
        self.set_skin(theme().skin.to_string(), cx);
    }

    /// Picks a whole skin: its board and its own pieces.
    pub(super) fn set_skin(&mut self, id: String, cx: &mut Context<Self>) {
        skins::set_current(&id);
        skins::set_pieces("");
        self.cfg.look.skin = id;
        self.cfg.look.pieces.clear();
        self.save_look();
        cx.notify();
    }

    /// Changes only the board, keeping the pieces on screen.
    pub(super) fn set_board_only(&mut self, id: String, cx: &mut Context<Self>) {
        let pieces = skins::pieces_id();
        skins::set_current(&id);
        let pieces = if pieces == id { String::new() } else { pieces };
        skins::set_pieces(&pieces);
        self.cfg.look.skin = id;
        self.cfg.look.pieces = pieces;
        self.save_look();
        cx.notify();
    }

    /// Changes only the pieces, keeping the board.
    pub(super) fn set_pieces_only(&mut self, id: String, cx: &mut Context<Self>) {
        let id = if id == skins::board_id() { String::new() } else { id };
        skins::set_pieces(&id);
        self.cfg.look.pieces = id;
        self.save_look();
        cx.notify();
    }

    pub(super) fn toggle_animate(&mut self, cx: &mut Context<Self>) {
        self.board.animate = !self.board.animate;
        self.cfg.look.animate = self.board.animate;
        self.save_look();
        cx.notify();
    }

    /// Screens that show a big board, where the board-and-pieces picker is offered.
    pub(super) fn has_board(&self) -> bool {
        matches!(self.screen, Screen::Review | Screen::Play | Screen::Analysis | Screen::Puzzles | Screen::Watch)
            || (matches!(self.screen, Screen::Offline) && self.offline_has_board())
            || (matches!(self.screen, Screen::Training) && self.training_has_board())
            || (matches!(self.screen, Screen::Learn) && self.learn_has_board())
    }

    /// Titlebar button that opens the board-and-pieces picker.
    pub(super) fn style_button(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let open = self.board.picker;
        button("style-picker", "Board & pieces", open).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.board.picker = !t.board.picker;
            cx.notify()
        }))
    }

    /// A panel under the titlebar to change the board and the pieces without
    /// leaving the game. Clicking outside closes it.
    pub(super) fn render_style_picker(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let board_id = skins::board_id();
        let pieces_id = skins::pieces_id();
        let label = |t: &'static str| div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(t);
        let tile = |id: String, on: bool| {
            div()
                .id(SharedString::from(id))
                .p(u(4.))
                .rounded(rad(8.))
                .border_2()
                .border_color(rgb(if on { th().brass } else { th().line }))
                .cursor_pointer()
                .when(!on, |d| d.hover(|s| s.border_color(rgb(th().muted))))
                .flex()
                .flex_col()
                .items_center()
                .gap(u(4.))
        };
        let name = |n: String| div().text_size(u(11.)).w(u(78.)).text_center().child(n);

        let mut boards = div().flex().flex_wrap().gap(u(8.));
        let mut pieces = div().flex().flex_wrap().gap(u(8.));
        for k in skins::all() {
            let id = k.id.clone();
            boards = boards.child(
                tile(format!("pick-board-{}", k.id), k.id == board_id)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.set_board_only(id.clone(), cx)))
                    .child(img(skins::board_image(&k, 78.)).size(u(78.)).rounded(rad(4.)))
                    .child(name(k.name.clone())),
            );
            let id = k.id.clone();
            let set = [Role::King, Role::Queen, Role::Knight]
                .into_iter()
                .fold(div().flex().p(u(2.)).rounded(rad(5.)).bg(rgb(th().raised)), |d, r| {
                    d.child(img(skins::piece_image(&k, r, Color::White, 26.)).size(u(26.)))
                })
                .child(img(skins::piece_image(&k, Role::Pawn, Color::Black, 26.)).size(u(26.)));
            pieces = pieces.child(
                tile(format!("pick-pieces-{}", k.id), k.id == pieces_id)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.set_pieces_only(id.clone(), cx)))
                    .child(set)
                    .child(name(k.name.clone())),
            );
        }

        let panel = card()
            .id("style-panel")
            .absolute()
            .top(px(TITLEBAR_H))
            .right(u(20.))
            .w(u(440.))
            .max_h(u(620.))
            .overflow_y_scroll()
            .p(u(16.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .shadow(soft_shadow(14., 40., 0.55))
            // Clicks inside the panel don't close it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(label("BOARD"))
            .child(boards)
            .child(label("PIECES"))
            .child(pieces)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .pt(u(4.))
                    .child(div().flex_1().text_size(u(13.)).child("Animate moves"))
                    .child(switch("pick-animate", self.board.animate).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.toggle_animate(cx)))),
            );

        div()
            .id("style-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_mouse_down(MouseButton::Left, cx.listener(|t, _: &MouseDownEvent, _, cx| {
                t.board.picker = false;
                cx.notify()
            }))
            .child(panel)
    }

    fn import_paths(&mut self, target: Target, paths: &[PathBuf], cx: &mut Context<Self>) {
        let files = expand(paths);
        let d = &mut self.import;
        match target {
            Target::Board => {
                let (board, tiles) = skins::board_from_files(&files);
                if board.is_none() && tiles.is_none() {
                    d.message = Some((false, "No pictures found. Use PNG, JPG, SVG, WebP or GIF files.".into()));
                } else {
                    d.message = Some((true, if board.is_some() { "Board picture added." } else { "Light and dark squares added." }.into()));
                    d.board = board;
                    d.tiles = tiles;
                }
            }
            Target::Pieces => {
                d.unknown.clear();
                for f in files {
                    let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    match skins::piece_from_name(&name).filter(|_| skins::is_image(&f)) {
                        Some(key) => {
                            d.pieces.retain(|(k, _)| *k != key);
                            d.pieces.push((key, f));
                        }
                        None => d.unknown.push(name),
                    }
                }
                let n = d.pieces.len();
                d.message = Some((
                    n > 0,
                    if n == 12 {
                        "All 12 pieces found.".into()
                    } else if n == 0 {
                        "No pieces recognised. Name files like wK.png, bN.png or white-king.png.".into()
                    } else {
                        format!("{n} of 12 pieces found. The others use Night Hall pieces.")
                    },
                ));
            }
        }
        self.refresh_preview();
        cx.notify();
    }

    fn refresh_preview(&mut self) {
        let d = &mut self.import;
        d.version += 1;
        d.preview = (!d.is_empty()).then(|| {
            Arc::new(skins::skin_from_files(
                format!("draft-{}", d.version),
                d.name.clone(),
                d.board.clone(),
                d.tiles.clone(),
                d.pieces.clone(),
                None,
            ))
        });
    }

    fn pick_files(&mut self, target: Target, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let Some(paths) = rx.await.ok().and_then(|r| r.ok()).flatten() else { return };
            let _ = this.update(cx, |t, cx| t.import_paths(target, &paths, cx));
        })
        .detach();
    }

    fn save_import(&mut self, cx: &mut Context<Self>) {
        let d = &self.import;
        if d.is_empty() {
            return;
        }
        let name = if d.name.trim().is_empty() { "My skin".to_string() } else { d.name.trim().to_string() };
        let dir = skins_dir();
        let _ = std::fs::create_dir_all(&dir);
        let result = skins::save_custom(
            &dir,
            &name,
            d.board.as_deref(),
            d.tiles.as_ref().map(|(l, k)| (l.as_path(), k.as_path())),
            &d.pieces,
        );
        match result {
            Ok(id) => {
                skins::reload(&dir);
                self.import = ImportDraft { version: self.import.version, ..ImportDraft::default() };
                self.import.message = Some((true, format!("Saved \"{name}\" and switched to it.")));
                self.set_skin(id, cx);
            }
            Err(e) => self.import.message = Some((false, e)),
        }
        cx.notify();
    }

    fn delete_skin(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(k) = skins::all().into_iter().find(|k| k.id == id) else { return };
        let Some(folder) = k.folder.clone() else { return };
        // Only folders inside our own skins folder are removed.
        if folder.starts_with(skins_dir()) {
            let _ = std::fs::remove_dir_all(&folder);
        }
        skins::reload(&skins_dir());
        if self.cfg.look.skin == id {
            self.set_skin("night".into(), cx);
        }
        cx.notify();
    }

    // ----- sidebar --------------------------------------------------------------

    pub(super) fn render_sidebar(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let accounts = self.render_sidebar_accounts(cx);
        let current = match self.screen {
            Screen::Home => Some(Icon::Home),
            Screen::Games => Some(Icon::Games),
            Screen::Review | Screen::Analyzing { .. } => Some(Icon::Review),
            Screen::Play => Some(Icon::Play),
            Screen::Puzzles => Some(Icon::Puzzles),
            Screen::Appearance => Some(Icon::Appearance),
            Screen::Analysis => Some(Icon::Analysis),
            Screen::Watch => Some(Icon::Watch),
            Screen::Community => Some(Icon::Community),
            Screen::Events => Some(Icon::Events),
            Screen::Learn => Some(Icon::Learn),
            Screen::Training => Some(Icon::Training),
            Screen::Offline => Some(Icon::Offline),
            Screen::Found => Some(Icon::Analysis),
            Screen::Login => None,
        };
        let count = self.games.len();
        let in_game = self.play.in_running_game();
        let nav = |i: Icon, label: &'static str, extra: Option<String>, enabled: bool| {
            let on = current == Some(i);
            let color = if on { th().brass } else if enabled { th().muted } else { th().faint };
            div()
                .id(SharedString::from(format!("nav-{label}")))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(u(11.))
                .h(u(36.))
                .px(u(10.))
                .rounded(rad(8.))
                .text_size(u(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if on { th().text } else if enabled { th().muted } else { th().faint }))
                .when(on, |d| d.bg(hex_alpha(th().brass, 0.14)))
                .when(!on && enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(th().raised)).text_color(rgb(th().text))))
                .child(icon(i, color, 18.))
                .child(div().flex_1().child(label))
                .children(extra.map(|e| div().text_size(u(12.)).text_color(rgb(th().faint)).child(e)))
        };
        let go = |screen: Icon| {
            cx.listener(move |t: &mut ChessApp, _: &ClickEvent, _, cx| {
                if t.play.in_running_game() && screen != Icon::Play {
                    // Leaving a running game is not allowed: the clock keeps going.
                    return;
                }
                t.board.reset();
                match screen {
                    Icon::Home => {
                        t.retry_daily();
                        t.screen = Screen::Home;
                    }
                    Icon::Games => t.screen = Screen::Games,
                    Icon::Review => {
                        // Without an open review, pick a game first.
                        t.screen = if t.review.is_some() { Screen::Review } else { Screen::Games };
                    }
                    Icon::Play => t.open_play(cx),
                    Icon::Puzzles => t.open_puzzles(cx),
                    Icon::Appearance => t.screen = Screen::Appearance,
                    Icon::Analysis => t.open_explore(cx),
                    Icon::Watch => t.open_watch(cx),
                    Icon::Community => t.open_social(cx),
                    Icon::Events => t.open_events(cx),
                    Icon::Learn => t.open_learn(cx),
                    Icon::Training => t.open_training(cx),
                    Icon::Offline => t.open_offline(cx),
                }
                cx.notify();
            })
        };
        let free = !in_game;
        let due = self.training_due();
        let light = self.cfg.look.light_theme;
        let theme_btn = |label: &'static str, want_light: bool| {
            seg_button(SharedString::from(format!("theme-{label}")), label, light == want_light).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    t.cfg.look.light_theme = want_light;
                    LIGHT_THEME.store(want_light, Ordering::Relaxed);
                    t.save_look();
                    cx.notify();
                },
            ))
        };
        div()
            .w(u(SIDEBAR_W))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(th().side))
            .border_r_1()
            .border_color(rgb(th().line))
            // Room for the window buttons, and a handle to move the window.
            .child(window_handle(div().h(px(TITLEBAR_H)).flex_shrink_0()))
            .child(
                div()
                    .id("nav")
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .px(u(12.))
                    .child(nav(Icon::Home, "Home", None, free).on_click(go(Icon::Home)))
                    .child(nav(Icon::Games, "Games", (count > 0).then(|| count.to_string()), free).on_click(go(Icon::Games)))
                    .child(nav(Icon::Review, "Review", None, free).on_click(go(Icon::Review)))
                    .child(nav(Icon::Play, "Play", in_game.then(|| "Live".to_string()), true).on_click(go(Icon::Play)))
                    .child(nav(Icon::Offline, "Play offline", None, free).on_click(go(Icon::Offline)))
                    .child(nav(Icon::Training, "Training", (due > 0).then(|| due.to_string()), free).on_click(go(Icon::Training)))
                    .child(nav(Icon::Puzzles, "Puzzles", None, free).on_click(go(Icon::Puzzles)))
                    .child(nav(Icon::Learn, "Learn", None, free).on_click(go(Icon::Learn)))
                    .child(nav(Icon::Analysis, "Analysis", None, free).on_click(go(Icon::Analysis)))
                    .child(nav(Icon::Watch, "Watch", None, free).on_click(go(Icon::Watch)))
                    .child(nav(Icon::Community, "Community", None, free).on_click(go(Icon::Community)))
                    .child(nav(Icon::Events, "Tournaments", None, free).on_click(go(Icon::Events)))
                    .child(nav(Icon::Appearance, "Appearance", None, free).on_click(go(Icon::Appearance))),
            )
            .child(div().flex_1())
            .child(accounts)
            .child(
                seg_box()
                    .mx(u(12.))
                    .mt(u(12.))
                    .mb(u(6.))
                    .child(theme_btn("Dark", false))
                    .child(theme_btn("Light", true)),
            )
            .child(self.update_link(cx))
    }

    // ----- home -------------------------------------------------------------------

    /// When the Lichess sign-in predates newer features, one card asks to sign in again.
    pub(super) fn signin_upgrade_banner(&mut self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        if self.missing_scopes().is_empty() {
            return None;
        }
        let waiting = self.signing_in.is_some();
        Some(
            card()
                .p(u(16.))
                .flex()
                .items_center()
                .gap(u(16.))
                .border(bw())
                .border_color(rgb(th().brass))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(u(4.))
                        .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child("Sign in to Lichess again"))
                        .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(
                            "Your sign-in is older than some features. Sign in again so puzzles count, and to use studies, messages, following, teams and tournaments.",
                        )),
                )
                .child(
                    button("upgrade-signin", if waiting { "Waiting for lichess.org…" } else { "Sign in again" }, true)
                        .h(u(36.))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            let me = t.cfg.lichess_username.clone();
                            t.start_sign_in(Some(me), cx)
                        })),
                ),
        )
    }

    pub(super) fn render_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let recent = self.games.clone();
        let name = self.cfg.lichess_username.clone();
        let last_card = match recent.first() {
            Some(g) => {
                let user = name.clone();
                let me_white = g.user_is_white(&user);
                let opp = if me_white { &g.black } else { &g.white };
                let (game, me) = (g.clone(), name.clone());
                let reviewed = storage::has_analysis(&g.id());
                card()
                    .flex_1()
                    .p(u(20.))
                    .flex()
                    .flex_col()
                    .gap(u(10.))
                    .child(div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child("Your last game"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(10.))
                            .child(result_view::emblem(g.outcome_for(&user), 56.))
                            .child(div().font_family(title_font()).text_size(u(22.)).font_weight(FontWeight::BOLD).child(format!("vs {}", opp.username)))
                            .children((opp.rating > 0).then(|| div().text_color(rgb(th().muted)).child(opp.rating.to_string()))),
                    )
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                        "{} · {} · {} · {}",
                        g.source.name(),
                        capitalize(&g.time_class),
                        chesscom::format_date(g.end_time),
                        g.end_reason()
                    )))
                    .child(div().flex_1())
                    .child(
                        div().flex().gap(u(8.)).child(
                            button("home-review", if reviewed { "Open the review" } else { "Review this game" }, true)
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.review_game(game.clone(), me.clone(), cx))),
                        ),
                    )
            }
            None => {
                let (title, text) = if self.games_loading {
                    ("Loading your games…", format!("Asking Lichess for {name}'s latest games."))
                } else if let Some(e) = &self.games_error {
                    ("Your games did not load", e.clone())
                } else if name.is_empty() {
                    ("No account yet", "Sign in to Lichess to see your games here, or look up any player under Games.".to_string())
                } else {
                    ("No games yet", format!("{name} has no recent games on Lichess."))
                };
                card()
                    .flex_1()
                    .p(u(20.))
                    .flex()
                    .flex_col()
                    .gap(u(10.))
                    .child(div().font_family(title_font()).text_size(u(22.)).font_weight(FontWeight::BOLD).child(title))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(text))
                    .children(name.is_empty().then(|| {
                        button("home-accounts", "Sign in to Lichess", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            t.screen = Screen::Login;
                            cx.notify()
                        }))
                    }))
            }
        };
        let daily = self.daily_card(cx).w(u(420.)).flex_shrink_0();
        let tile = |id: &'static str, i: Icon, title: &'static str, sub: &'static str| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .p(u(16.))
                .rounded(rad(12.))
                .bg(rgb(th().surface))
                .border(bw())
                .border_color(rgb(th().line))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(th().brass)))
                .flex()
                .flex_col()
                .gap(u(6.))
                .child(icon(i, th().brass, 22.))
                .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(sub))
        };
        let tiles = div()
            .flex()
            .gap(u(12.))
            .child(tile("q-games", Icon::Games, "Review games", "Yours, or any player's").on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.screen = Screen::Games;
                cx.notify()
            })))
            .child(tile("q-play", Icon::Play, "Play on Lichess", "Random, computer or a friend").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.open_play(cx))))
            .child(tile("q-puzzles", Icon::Puzzles, "Puzzles", "Train with Lichess puzzles").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.open_puzzles(cx))))
            .child(tile("q-learn", Icon::Learn, "Learn", "Coordinates, mates, endgames").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.open_learn(cx))))
            .child(tile("q-look", Icon::Appearance, "Appearance", "Boards, pieces and themes").on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.screen = Screen::Appearance;
                cx.notify()
            })));
        let mut list = div().flex().flex_col().gap(u(6.));
        for (i, g) in recent.iter().take(5).enumerate() {
            let user = name.clone();
            let opp = if g.user_is_white(&user) { &g.black } else { &g.white };
            let (game, me) = (g.clone(), name.clone());
            list = list.child(
                div()
                    .id(("recent", i))
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .px(u(14.))
                    .h(u(62.))
                    .flex_shrink_0()
                    .rounded(rad(10.))
                    .bg(rgb(th().surface))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(th().raised)))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.review_game(game.clone(), me.clone(), cx)))
                    .child(result_view::emblem(g.outcome_for(&user), 40.))
                    .child(div().flex_1().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(opp.username.clone()))
                    .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!(
                        "{} · {}",
                        capitalize(&g.time_class),
                        chesscom::format_date(g.end_time)
                    ))),
            );
        }
        div().flex_1().min_h_0().min_w_0().flex().flex_col().child(
        div()
            .id("home")
            .flex_1()
            .overflow_y_scroll()
            .px(u(36.))
            .py(u(8.))
            .flex()
            .flex_col()
            .gap(u(20.))
            .child(page_title(
                &if name.is_empty() { "Welcome".to_string() } else { format!("Hello, {name}") },
                "Review your games, train with puzzles, or play on Lichess.",
            ))
            .child(self.today_card(cx))
            .children(self.error.clone().map(|e| div().text_size(u(13.)).text_color(rgb(th().loss)).child(e)))
            .children(self.signin_upgrade_banner(cx))
            .children(self.auto_card(cx))
            .child(div().flex().gap(u(16.)).child(last_card).child(daily))
            .child(tiles)
            .children((!recent.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(u(10.))
                    .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child("Recent games"))
                    .child(list)
            })))
    }

    // ----- appearance ------------------------------------------------------------

    pub(super) fn render_appearance(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let current = skins::board_id();
        let start = Chess::default();
        let mut grid = div().flex().flex_wrap().gap(u(14.));
        for k in skins::all() {
            let on = k.id == current;
            let id = k.id.clone();
            let del_id = k.id.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("skin-{}", k.id)))
                    .w(u(196.))
                    .p(u(10.))
                    .rounded(rad(12.))
                    .bg(rgb(th().surface))
                    .border_2()
                    .border_color(rgb(if on { th().brass } else { th().line }))
                    .cursor_pointer()
                    .when(!on, |d| d.hover(|s| s.border_color(rgb(th().muted))))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.set_skin(id.clone(), cx)))
                    .flex()
                    .flex_col()
                    .gap(u(8.))
                    .child(mini_board(&k, &start, false, 174.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(k.name.clone()))
                                    .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(k.tag.clone())),
                            )
                            .children(k.custom().then(|| {
                                button(SharedString::from(format!("del-{}", k.id)), "Delete", false)
                                    .h(u(26.))
                                    .text_size(u(12.))
                                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                                        cx.stop_propagation();
                                        t.delete_skin(del_id.clone(), cx)
                                    }))
                            })),
                    ),
            );
        }

        // ----- window themes -----
        let mut looks = div().flex().flex_wrap().gap(u(14.));
        for t in THEMES.iter() {
            let on = t.id == theme().id;
            let id = t.id;
            let pal = if self.cfg.look.light_theme { &t.light } else { &t.dark };
            let swatch = [pal.bg, pal.surface, pal.brass, pal.text]
                .into_iter()
                .fold(div().flex().h(u(52.)).border(bw()).border_color(rgb(th().line)), |d, c| d.child(div().flex_1().bg(rgb(c))));
            looks = looks.child(
                div()
                    .id(SharedString::from(format!("look-{id}")))
                    .w(u(196.))
                    .p(u(10.))
                    .rounded(rad(12.))
                    .bg(rgb(th().surface))
                    .border_2()
                    .border_color(rgb(if on { th().brass } else { th().line }))
                    .cursor_pointer()
                    .when(!on, |d| d.hover(|s| s.border_color(rgb(th().muted))))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.set_app_theme(id, cx)))
                    .flex()
                    .flex_col()
                    .gap(u(8.))
                    .child(swatch)
                    .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(t.name))
                    .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(t.desc)),
            );
        }
        let section = |title: &'static str| div().font_family(title_font()).text_size(u(18.)).font_weight(FontWeight::BOLD).child(title);

        // ----- board settings -----
        let input = self.board.input;
        let mut moves = seg_box().w(u(250.));
        for (mode, label) in [(MoveInput::Both, "Both"), (MoveInput::Drag, "Drag"), (MoveInput::Click, "Click")] {
            moves = moves.child(seg_button(SharedString::from(format!("mi-{label}")), label, input == mode).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    t.board.input = mode;
                    t.cfg.look.move_input = mode.as_str().into();
                    t.save_look();
                    cx.notify();
                },
            )));
        }
        let dots = switch("sw-dots", self.board.dots).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.board.dots = !t.board.dots;
            t.cfg.look.legal_dots = t.board.dots;
            t.save_look();
            cx.notify();
        }));
        let coords = switch("sw-coords", self.board.coords).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.board.coords = !t.board.coords;
            t.cfg.look.coords = t.board.coords;
            t.save_look();
            cx.notify();
        }));
        let animate = switch("sw-animate", self.board.animate).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.toggle_animate(cx)));
        let sound_on = self.pref("board.sound") != Some("off");
        let sound = switch("sw-sound", sound_on).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
            t.set_pref("board.sound", if sound_on { "off" } else { "on" });
            cx.notify();
        }));
        let settings = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).pb(u(4.)).child("Board"))
            .child(setting_row("Moving pieces", "Drag a piece, or click it and then its square.", moves))
            .child(setting_row("Legal-move dots", "Mark where the picked-up piece can go.", dots))
            .child(setting_row("Coordinates", "Show files and ranks on the board edge.", coords))
            .child(setting_row("Animate moves", "Pieces slide to their new square.", animate))
            .child(setting_row("Move sounds", "In reviews, puzzles, lessons, training and offline games. Live games have their own switch.", sound))
            .child(setting_row(
                "Arrows",
                "Right-click and drag to draw an arrow, right-click a square to mark it. Shift, Option or Command change the colour. Left-click clears them.",
                div(),
            ));

        // ----- your own skin -----
        let d = &self.import;
        let name_field = text_field(&d.name, "Name, for example Teal tournament", d.naming)
            .on_mouse_down(MouseButton::Left, cx.listener(|t, _: &MouseDownEvent, _, cx| {
                t.import.naming = true;
                cx.notify()
            }));
        let drop_zone = |id: &'static str, target: Target, title: &'static str, sub: &'static str, status: String| {
            div()
                .id(id)
                .flex_1()
                .p(u(16.))
                .rounded(rad(12.))
                .border_2()
                .border_dashed()
                .border_color(rgb(th().line))
                .drag_over::<ExternalPaths>(|s, _, _, _| s.border_color(rgb(th().brass)).bg(hex_alpha(th().brass, 0.08)))
                .on_drop(cx.listener(move |t, paths: &ExternalPaths, _, cx| t.import_paths(target, paths.paths(), cx)))
                .flex()
                .flex_col()
                .gap(u(6.))
                .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(sub))
                .child(div().text_size(u(12.)).text_color(rgb(th().text)).child(status))
                .child(
                    button(SharedString::from(format!("{id}-pick")), "Choose files…", false)
                        .h(u(30.))
                        .w(u(130.))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.pick_files(target, cx))),
                )
        };
        let board_status = if d.board.is_some() {
            "One picture for the whole board.".to_string()
        } else if d.tiles.is_some() {
            "Light and dark squares.".to_string()
        } else {
            "Nothing yet: Night Hall squares.".to_string()
        };
        let pieces_status = match d.pieces.len() {
            0 => "Nothing yet: Night Hall pieces.".to_string(),
            12 => "All 12 pieces.".to_string(),
            n => format!("{n} of 12 pieces; the rest from Night Hall."),
        };
        let preview = d.preview.as_ref().map(|k| mini_board(k, &start, false, 220.));
        let unknown = (!d.unknown.is_empty()).then(|| {
            div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("Not recognised: {}", d.unknown.join(", ")))
        });
        let message = d.message.clone().map(|(ok, m)| div().text_size(u(13.)).text_color(rgb(if ok { th().win } else { th().loss })).child(m));
        let has_draft = !d.is_empty();
        let import = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(14.))
            .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child("Your own skin"))
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(
                "Drop pictures here or choose them. Board: one picture of the whole board, or two square pictures named light and dark. Pieces: files or a folder named like wK.png, bN.svg or white-king.png. Small PNGs keep sharp pixels.",
            ))
            .child(name_field)
            .child(
                div()
                    .flex()
                    .gap(u(16.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(u(12.))
                            .child(
                                div()
                                    .flex()
                                    .gap(u(12.))
                                    .child(drop_zone("drop-board", Target::Board, "Board", "1 picture, or light + dark squares", board_status))
                                    .child(drop_zone("drop-pieces", Target::Pieces, "Pieces", "Up to 12 pictures or a folder", pieces_status)),
                            )
                            .children(unknown)
                            .children(message)
                            .child(
                                div()
                                    .flex()
                                    .gap(u(8.))
                                    .child(button("imp-save", "Save skin", true).when(!has_draft, |b| b.opacity(0.5)).on_click(
                                        cx.listener(|t, _: &ClickEvent, _, cx| t.save_import(cx)),
                                    ))
                                    .child(button("imp-reset", "Start over", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                                        // The counter stays: preview pictures are cached by it.
                                        t.import = ImportDraft { version: t.import.version, ..ImportDraft::default() };
                                        cx.notify()
                                    }))),
                            ),
                    )
                    .children(preview),
            );

        div().flex_1().min_h_0().min_w_0().flex().flex_col().child(
        div()
            .id("appearance")
            .flex_1()
            .overflow_y_scroll()
            .px(u(36.))
            .py(u(8.))
            .flex()
            .flex_col()
            .gap(u(20.))
            .child(page_title("Appearance", "Pick a window theme, a board and pieces, or bring your own pictures."))
            .child(section("Window theme"))
            .child(looks)
            .child(section("Board and pieces"))
            .child(grid)
            .child(settings)
            .child(import)
            .child(div().h(u(24.))))
    }
}
