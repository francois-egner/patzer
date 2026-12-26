//! Play offline: games against Stockfish on this Mac, at eight strengths, from any position.

use super::shell::{page_title, seg_box, seg_button};
use super::training_view::{last_move_marks, side_prompt, verdict_box};
use super::*;
use crate::mistakes::parse_uci;
use crate::offline::{LEVELS, ME, OfflineGame, Shelf};
use shakmaty::Move;

pub(super) struct OfflineUi {
    shelf: Shelf,
    /// The board is in front, not the list of games.
    playing: bool,
    /// A position to start from, and whether you'd play White there.
    from: Option<Chess>,
    thinking: bool,
    error: Option<String>,
    /// Resigning asks once more.
    confirm: bool,
    /// Blindfold: the move being typed, whether the pieces are shown for now, and how often that was asked.
    typed: String,
    peek: bool,
    peeks: u32,
    /// What there is to say about the opponent's last move, or about yours as typed.
    said: Option<String>,
    generation: u64,
}

impl OfflineUi {
    pub(super) fn new() -> OfflineUi {
        OfflineUi { shelf: Shelf::load(), playing: false, from: None, thinking: false, error: None, confirm: false, typed: String::new(), peek: false, peeks: 0, said: None, generation: 0 }
    }
}

impl ChessApp {
    pub(super) fn open_offline(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        self.screen = Screen::Offline;
        // A running game goes on where it stopped.
        let running = self.offline.shelf.current.as_ref().is_some_and(|g| g.ending.is_none());
        if running && self.offline.from.is_none() {
            self.offline.playing = true;
            self.offline_reply(cx);
        }
        cx.notify();
    }

    /// Set up a game from a position of a review or the analysis board.
    pub(super) fn offline_from(&mut self, pos: Chess, white: bool, cx: &mut Context<Self>) {
        self.board.reset();
        self.screen = Screen::Offline;
        self.offline.playing = false;
        self.offline.from = (pos != Chess::default()).then_some(pos);
        self.set_pref("offline.color", if white { "white" } else { "black" });
        cx.notify();
    }

    /// From Training, Openings: play your lines against what people really play.
    pub(super) fn offline_spar(&mut self, color: Color, cx: &mut Context<Self>) {
        self.set_pref("offline.people", "on");
        self.offline_from(Chess::default(), color == Color::White, cx);
    }

    fn offline_hidden(&self) -> u8 {
        self.pref("offline.hidden").and_then(|v| v.parse().ok()).unwrap_or(0u8).min(2)
    }

    fn offline_level(&self) -> usize {
        self.pref("offline.level").and_then(|v| v.parse().ok()).unwrap_or(2usize).min(LEVELS.len() - 1)
    }

    fn offline_start(&mut self, cx: &mut Context<Self>) {
        let white = match self.pref("offline.color") {
            Some("black") => false,
            Some("random") => crate::learn::Rng::from_time().coin(),
            _ => true,
        };
        let mut game = OfflineGame::new(storage::now(), self.offline_level(), white, self.offline.from.take().as_ref());
        // What people play is only known from the normal start.
        game.people = self.pref("offline.people") == Some("on") && game.start.is_none();
        game.hidden = self.offline_hidden();
        let o = &mut self.offline;
        o.shelf.current = Some(game);
        o.shelf.save();
        o.playing = true;
        o.thinking = false;
        o.error = None;
        o.confirm = false;
        (o.typed, o.peek, o.peeks, o.said) = (String::new(), false, 0, None);
        o.generation += 1;
        self.board.reset();
        self.offline_reply(cx);
        cx.notify();
    }

    /// Lets Stockfish move when it is its turn.
    fn offline_reply(&mut self, cx: &mut Context<Self>) {
        if self.offline.thinking {
            return;
        }
        let Some(g) = self.offline.shelf.current.as_ref().filter(|g| g.ending.is_none()) else { return };
        let Some(pos) = g.positions().pop() else { return };
        if pos.turn() == g.me() {
            return;
        }
        let level = g.level();
        let book = (g.people && !g.left_book).then(|| g.moves.clone());
        self.offline.thinking = true;
        self.offline.error = None;
        self.offline.generation += 1;
        let generation = self.offline.generation;
        if let Some(moves) = book {
            return self.offline_book(pos, moves, generation, cx);
        }
        let mut rng = crate::learn::Rng::from_time();
        let random = (rng.below(100) < level.random).then(|| {
            let moves = pos.legal_moves();
            crate::mistakes::uci(moves[rng.below(moves.len())])
        });
        let fen = review::fen_of(&pos);
        let asked = std::time::Instant::now();
        self.ask_engine(
            cx,
            move |e| {
                let r = match random {
                    Some(u) => Ok(u),
                    None => e.choose_move(&fen, level.elo, if level.elo.is_some() { 400 } else { 1000 }),
                };
                // A short pause, so the answer doesn't land in the same instant as your move.
                std::thread::sleep(Duration::from_millis(500).saturating_sub(asked.elapsed()));
                r
            },
            move |t, r, _| {
                if t.offline.generation != generation {
                    return;
                }
                t.offline.thinking = false;
                match r {
                    Ok(u) => {
                        if let Some(g) = t.offline.shelf.current.as_mut() {
                            if let Some(m) = parse_uci(&pos, &u) {
                                g.play(m);
                            }
                        }
                        t.offline_saved();
                    }
                    Err(e) => t.offline.error = Some(e),
                }
            },
        );
    }

    /// A move as people play it, while there are enough games to go by.
    fn offline_book(&mut self, pos: Chess, moves: Vec<String>, generation: u64, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else {
            self.offline.thinking = false;
            self.offline.error = Some("Sign in to Lichess to play against what people play, or choose Stockfish as the opponent.".into());
            return;
        };
        let groups = self.my_rating_groups();
        let asked = std::time::Instant::now();
        let work = move || {
            let r = crate::li_explore::fetch_replies(&moves, &groups, &token);
            std::thread::sleep(Duration::from_millis(500).saturating_sub(asked.elapsed()));
            r
        };
        self.in_background(cx, work, move |t, r, cx| {
            if t.offline.generation != generation {
                return;
            }
            t.offline.thinking = false;
            let played = match r {
                Ok(p) => p,
                Err(e) => return t.offline.error = Some(e),
            };
            let roll = crate::learn::Rng::from_time().below(1_000_000_000) as u64;
            let pick = crate::offline::people_move(&played, roll).and_then(|(u, share)| Some((parse_uci(&pos, u)?, share)));
            let Some(g) = t.offline.shelf.current.as_mut() else { return };
            match pick {
                Some((m, share)) => {
                    g.play(m);
                    t.offline.said = Some(format!("{share}% of players of your strength play this."));
                    t.offline_saved();
                }
                None => {
                    g.left_book = true;
                    t.offline.said = Some("Too few games go on from here: Stockfish has taken over.".into());
                    t.offline_reply(cx);
                }
            }
        });
    }

    fn offline_saved(&mut self) {
        self.offline.shelf.file_finished();
        self.offline.shelf.save();
        if let Some(game) = self.offline.shelf.current.as_ref().and_then(|g| g.to_game()) {
            self.library_add(std::slice::from_ref(&game), ME);
        }
    }

    /// Enter in the blindfold field.
    fn offline_typed(&mut self, cx: &mut Context<Self>) {
        let Some((pos, me)) = self.offline_board_source() else { return };
        if pos.turn() != me || self.offline.typed.is_empty() {
            return;
        }
        match crate::offline::typed_move(&pos, &self.offline.typed) {
            Some(m) => {
                self.offline.typed.clear();
                self.offline.said = None;
                self.offline_move(m, cx);
            }
            None => self.offline.said = Some(format!("{} is not a move here.", self.offline.typed)),
        }
        cx.notify();
    }

    pub(super) fn offline_move(&mut self, m: Move, cx: &mut Context<Self>) {
        if let Some(g) = self.offline.shelf.current.as_mut() {
            g.play(m);
        }
        self.offline.confirm = false;
        self.board.reset();
        self.offline_saved();
        self.offline_reply(cx);
    }

    fn offline_take_back(&mut self, cx: &mut Context<Self>) {
        // An answer on its way no longer fits.
        self.offline.generation += 1;
        self.offline.thinking = false;
        self.offline.confirm = false;
        if let Some(g) = self.offline.shelf.current.as_mut() {
            g.take_back();
        }
        self.board.reset();
        self.offline_saved();
        // When there was nothing of yours to take back, it is still Stockfish's turn.
        self.offline_reply(cx);
        cx.notify();
    }

    fn offline_resign(&mut self, cx: &mut Context<Self>) {
        if !self.offline.confirm {
            self.offline.confirm = true;
            cx.notify();
            return;
        }
        self.offline.confirm = false;
        self.offline.generation += 1;
        self.offline.thinking = false;
        if let Some(g) = self.offline.shelf.current.as_mut() {
            g.resign();
        }
        self.board.reset();
        self.offline_saved();
        cx.notify();
    }

    /// Reviews a finished game, or opens it on the analysis board when it began elsewhere.
    fn offline_review(&mut self, g: &OfflineGame, cx: &mut Context<Self>) {
        if let Some(game) = g.to_game() {
            self.review_game(game, ME.into(), cx);
        }
    }

    fn offline_leave(&mut self, cx: &mut Context<Self>) {
        self.offline.playing = false;
        self.offline.confirm = false;
        self.board.reset();
        cx.notify();
    }

    // ----- hooks for the board and keys -----------------------------------------------

    pub(super) fn offline_has_board(&self) -> bool {
        self.offline.playing && self.offline.shelf.current.is_some()
    }

    pub(super) fn offline_board_source(&self) -> Option<(Chess, Color)> {
        let g = self.offline.shelf.current.as_ref().filter(|g| g.ending.is_none())?;
        Some((g.positions().pop()?, g.me()))
    }

    pub(super) fn offline_flipped(&self) -> bool {
        self.offline.shelf.current.as_ref().is_some_and(|g| !g.me_white)
    }

    pub(super) fn offline_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        let blind = self.offline.playing && self.offline.shelf.current.as_ref().is_some_and(|g| g.hidden > 0 && g.ending.is_none());
        if blind && ks.key != "escape" && !os::shortcut(&ks.modifiers) {
            match ks.key.as_str() {
                "enter" => self.offline_typed(cx),
                "backspace" => {
                    self.offline.typed.pop();
                }
                _ => {
                    let typed = ks.key_char.as_deref().unwrap_or(&ks.key);
                    if typed.len() == 1 && typed.chars().all(|c| c.is_ascii_alphanumeric() || "-=+#".contains(c)) && self.offline.typed.len() < 8 {
                        self.offline.typed.push_str(typed);
                        self.offline.said = None;
                    }
                }
            }
            cx.notify();
            return;
        }
        if ks.key == "escape" {
            self.offline.typed.clear();
            self.offline.confirm = false;
            self.board.reset();
            cx.notify();
        }
    }

    // ----- views -----------------------------------------------------------------------

    pub(super) fn render_offline(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        if self.offline_has_board() { self.offline_game(sq, cx) } else { self.offline_setup(cx) }
    }

    fn offline_setup(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let level = self.offline_level();
        let mut levels = div().flex().flex_wrap().gap(u(8.));
        for (i, l) in LEVELS.iter().enumerate() {
            levels = levels.child(chip(format!("off-l{i}"), l.name, i == level).h(u(36.)).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    t.set_pref("offline.level", i.to_string());
                    cx.notify();
                },
            )));
        }
        let color = self.pref("offline.color").unwrap_or("white").to_string();
        let colors = seg_box().w(u(300.)).children([("white", "White"), ("random", "Random"), ("black", "Black")].map(|(k, label)| {
            seg_button(SharedString::from(format!("off-c-{k}")), label, color == k).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.set_pref("offline.color", k);
                cx.notify();
            }))
        }));
        let label = |t: &'static str| div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(t);
        let from = self.offline.from.clone();
        let people = self.pref("offline.people") == Some("on");
        let opponents = seg_box().w(u(360.)).children([("off", "Stockfish"), ("on", "Players like you")].map(|(k, text)| {
            seg_button(SharedString::from(format!("off-o-{k}")), text, people == (k == "on")).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.set_pref("offline.people", k);
                cx.notify();
            }))
        }));
        let hidden = self.offline_hidden();
        let sight = seg_box().w(u(360.)).children([(0u8, "All pieces"), (1, "Only yours"), (2, "None")].map(|(k, text)| {
            seg_button(SharedString::from(format!("off-h-{k}")), text, hidden == k).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.set_pref("offline.hidden", k.to_string());
                cx.notify();
            }))
        }));
        let explain = |t: &'static str| div().text_size(u(13.)).line_height(u(19.)).text_color(rgb(th().muted)).child(t);
        let start = div()
            .flex()
            .items_center()
            .gap(u(16.))
            .child(board_view::mini_board(&crate::skins::current(), &from.clone().unwrap_or_default(), color == "black", 150.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(u(8.))
                    .child(div().max_w(u(420.)).text_size(u(13.)).line_height(u(19.)).text_color(rgb(th().muted)).child(if let Some(p) = &from {
                        format!("Your chosen position, {} to move.", if p.turn() == Color::White { "White" } else { "Black" })
                    } else {
                        "The normal start. For another position, press \"Play on from here\" in a review or on the analysis board.".to_string()
                    }))
                    .children(from.is_some().then(|| {
                        button("off-normal", "Use the normal start", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            t.offline.from = None;
                            cx.notify()
                        }))
                    })),
            );
        let running = self.offline.shelf.current.as_ref().is_some_and(|g| g.ending.is_none());
        let setup = card()
            .p(u(24.))
            .flex()
            .flex_col()
            .gap(u(14.))
            .child(label("Opponent"))
            .child(opponents)
            .children(people.then(|| {
                explain("Opens with moves as often as players of your rating play them on Lichess, then Stockfish takes over. Needs a Lichess sign-in and the normal start.")
            }))
            .child(label(if people { "Strength afterwards" } else { "Strength" }))
            .child(levels)
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                "{} The numbers are Stockfish's own scale, not a Lichess rating.",
                LEVELS[level].about
            )))
            .child(label("You play"))
            .child(colors)
            .child(label("You see"))
            .child(sight)
            .children((hidden > 0).then(|| explain("Blindfold practice: keep the position in your head. You type your moves, and can peek when you lose track.")))
            .child(label("Start position"))
            .child(start)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .pt(u(4.))
                    .child(button("off-start", "Start the game", true).h(u(42.)).px(u(22.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.offline_start(cx))))
                    .children(running.then(|| {
                        button("off-resume", "Back to the running game", false).h(u(42.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            t.offline.from = None;
                            t.open_offline(cx)
                        }))
                    }))
                    .children(running.then(|| {
                        div().text_size(u(12.)).text_color(rgb(th().muted)).child("A new game replaces the running one.")
                    })),
            );
        let mut list = div().flex().flex_col().gap(u(8.));
        for (i, g) in self.offline.shelf.finished.iter().enumerate() {
            let can_review = g.to_game().is_some();
            let game = g.clone();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(14.))
                    .px(u(14.))
                    .h(u(62.))
                    .rounded(rad(10.))
                    .bg(rgb(th().surface))
                    .child(result_view::emblem(g.outcome(), 40.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(format!("Stockfish, {}", g.level().name)))
                            .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!(
                                "{} · {} · {}",
                                g.result_text(),
                                match g.moves.len().div_ceil(2) {
                                    1 => "1 move".to_string(),
                                    n => format!("{n} moves"),
                                },
                                chesscom::format_date(g.id)
                            ))),
                    )
                    .children(can_review.then(|| {
                        button(SharedString::from(format!("off-rev-{i}")), "Review", false)
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.offline_review(&game, cx)))
                    })),
            );
        }
        let finished = (!self.offline.shelf.finished.is_empty()).then(|| {
            div().flex().flex_col().gap(u(10.)).child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child("Finished games")).child(list)
        });
        div().flex_1().min_h_0().flex().flex_col().child(
            div().id("offline").flex_1().min_h_0().overflow_y_scroll().child(
                div()
                    .px(u(36.))
                    .pt(u(8.))
                    .pb(u(32.))
                    .max_w(u(900.))
                    .flex()
                    .flex_col()
                    .gap(u(20.))
                    .child(page_title("Play offline", &format!("Stockfish on {}. No account, no internet, no clock.", os::HERE)))
                    .children(self.error.clone().map(|e| div().text_size(u(13.)).text_color(rgb(th().loss)).child(e)))
                    .child(setup)
                    .children(finished),
            ),
        )
    }

    fn offline_game(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let g = self.offline.shelf.current.clone().expect("offline game");
        let positions = g.positions();
        let pos = positions.last().cloned().unwrap_or_default();
        let last = positions.len().checked_sub(2).and_then(|i| parse_uci(&positions[i], g.moves.last()?));
        let over = g.ending.is_some();
        let thinking = self.offline.thinking;
        // Blindfold: nothing on the board that gives the hidden pieces away.
        let blind = !over && g.hidden > 0;
        let peek = self.offline.peek;
        let shown = (blind && !peek).then(|| crate::offline::visible(pos.board(), g.me(), g.hidden));
        let their_last = last.is_some() && pos.turn() == g.me();
        let last_marks = if blind && !peek && (g.hidden == 2 || their_last) { None } else { last };
        let board = self.board_el(
            BoardSpec {
                pos: &pos,
                flipped: !g.me_white,
                s: sq,
                highlights: last_move_marks(last_marks.map(|m| (m.from(), m.to()))),
                badge_at: None,
                arrows: Vec::new(),
                input: (!(blind && !peek && g.hidden == 2)).then_some(BoardKind::Offline),
                coords: None,
                pieces: shown,
            },
            cx,
        );
        let me = g.me();
        let prompt = side_prompt(
            me,
            format!("You play {}", if g.me_white { "White" } else { "Black" }),
            if over {
                "Game over"
            } else if thinking {
                "Stockfish is thinking…"
            } else if pos.is_check() {
                "Your move: you are in check"
            } else {
                "Your move"
            }
            .into(),
        );
        // The moves, numbered from the start position.
        let mut text = Vec::new();
        for (i, s) in g.sans().into_iter().enumerate() {
            if let Some(n) = crate::li_explore::move_number(&positions[i], i == 0) {
                text.push(n);
            }
            text.push(s);
        }
        let ready = !over && !thinking;
        let can_back = g.moves.len() > usize::from(g.start_pos().turn() != me);
        let (again, open) = (g.clone(), g.clone());
        let panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(button("off-back", "←", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.offline_leave(cx))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child(if g.people && !g.left_book {
                                "Players like you".to_string()
                            } else {
                                format!("Stockfish, {}", g.level().name)
                            }))
                            .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(if g.people && !g.left_book {
                                "Opening moves as people play them."
                            } else {
                                g.level().about
                            })),
                    ),
            )
            .children(over.then(|| verdict_box(g.outcome() != "loss", g.result_text())))
            .children(self.offline.said.clone().map(|t| div().text_size(u(13.)).text_color(rgb(th().brass)).child(t)))
            .children(blind.then(|| {
                let theirs = g.sans().pop().filter(|_| pos.turn() == me);
                div()
                    .flex()
                    .flex_col()
                    .gap(u(8.))
                    .child(div().text_size(u(18.)).font_weight(FontWeight::BOLD).child(match theirs {
                        Some(s) => format!("They played {s}"),
                        None => "Your move".into(),
                    }))
                    .child(text_field(&self.offline.typed, "Type your move (Nf3, exd5, o-o), then Enter", true).h(u(38.)).text_size(u(15.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(10.))
                            .child(button("off-peek", if peek { "Hide the pieces" } else { "Peek" }, false).on_click(cx.listener(
                                |t, _: &ClickEvent, _, cx| {
                                    t.offline.peek = !t.offline.peek;
                                    t.offline.peeks += t.offline.peek as u32;
                                    t.board.reset();
                                    cx.notify();
                                },
                            )))
                            .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(match self.offline.peeks {
                                0 => "Not peeked yet".to_string(),
                                1 => "Peeked once".into(),
                                n => format!("Peeked {n} times"),
                            })),
                    )
            }))
            .children(self.offline.error.clone().map(|e| {
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(u(8.))
                    .child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(e))
                    .child(button("off-retry", "Try again", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.offline_reply(cx);
                        cx.notify()
                    })))
            }))
            .child(div().text_size(u(14.)).line_height(u(22.)).child(if text.is_empty() { "No moves yet.".to_string() } else { text.join(" ") }))
            .when(over, |p| {
                p.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(u(8.))
                        .child(if g.to_game().is_some() {
                            button("off-review", "Review this game", true)
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.offline_review(&open, cx)))
                        } else {
                            // The review reads games from the normal start only.
                            button("off-analyse", "Look at it on the analysis board", true).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                                t.explore_position_line(open.start_pos(), &open.moves, !open.me_white, cx)
                            }))
                        })
                        .child(button("off-again", "Play again", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                            t.offline.from = again.start.is_some().then(|| again.start_pos());
                            t.offline_start(cx);
                        }))),
                )
            })
            .child(
                div()
                    .flex()
                    .gap(u(8.))
                    .child(
                        button("off-take", "Take back", false)
                            .flex_1()
                            .when(!can_back, |b| b.opacity(0.5))
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.offline_take_back(cx))),
                    )
                    .children((!over).then(|| {
                        button("off-resign", if self.offline.confirm { "Really resign?" } else { "Resign" }, false)
                            .flex_1()
                            .when(!ready && !self.offline.confirm, |b| b.opacity(0.7))
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.offline_resign(cx)))
                    })),
            );
        self.drill_layout(prompt, board, panel)
    }
}
