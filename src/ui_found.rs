//! "Have I had this before?": your games that reached the position on the board.

use super::shell::page_title;
use super::*;
use crate::library::{self, Matches};

/// Games listed.
const SHOWN: usize = 60;

pub(super) struct FoundUi {
    pos: Chess,
    flipped: bool,
    from_review: bool,
    matches: Option<Matches>,
    fetching: bool,
    note: Option<String>,
}

impl ChessApp {
    pub(super) fn found_open(&mut self, pos: Chess, flipped: bool, cx: &mut Context<Self>) {
        if self.play.in_running_game() {
            return;
        }
        let from_review = matches!(self.screen, Screen::Review);
        self.board.reset();
        self.screen = Screen::Found;
        self.found = Some(FoundUi { pos, flipped, from_review, matches: None, fetching: false, note: None });
        self.found_search(cx);
    }

    fn found_search(&mut self, cx: &mut Context<Self>) {
        let Some(pos) = self.found.as_ref().map(|f| f.pos.clone()) else { return };
        let games = self.library.games.clone();
        let asked = pos.clone();
        self.in_background(cx, move || library::find(&games, &pos), move |t, m, _| {
            if let Some(f) = t.found.as_mut().filter(|f| f.pos == asked) {
                f.matches = Some(m);
            }
        });
        cx.notify();
    }

    /// Asks the sites for more of your games than the Games screen lists.
    fn found_fetch(&mut self, cx: &mut Context<Self>) {
        let lichess_name = self.cfg.lichess_username.clone();
        let token = self.token.clone();
        let chesscom_name = self.pref("me.chesscom").unwrap_or("").to_string();
        let Some(f) = self.found.as_mut().filter(|f| !f.fetching) else { return };
        if (lichess_name.is_empty() || token.is_none()) && chesscom_name.is_empty() {
            f.note = Some("Sign in to Lichess, or press \"This is me\" on your chess.com name under Games.".into());
            cx.notify();
            return;
        }
        f.fetching = true;
        f.note = None;
        cx.notify();
        let work = move || {
            let lichess = (!lichess_name.is_empty() && token.is_some())
                .then(|| (lichess::fetch_recent_games(&lichess_name, crate::scout::GAMES, token.as_deref()), lichess_name));
            let chesscom = (!chesscom_name.is_empty())
                .then(|| (chesscom::fetch_recent_games(&chesscom_name, crate::scout::GAMES), chesscom_name));
            [lichess, chesscom]
        };
        self.in_background(cx, work, |t, answers, cx| {
            let mut errors = Vec::new();
            for (games, user) in answers.into_iter().flatten() {
                match games {
                    Ok(g) => {
                        t.library_add(&g, &user);
                    }
                    Err(e) => errors.push(e),
                }
            }
            if let Some(f) = t.found.as_mut() {
                f.fetching = false;
                f.note = (!errors.is_empty()).then(|| errors.join(" "));
            }
            t.found_search(cx);
        });
    }

    pub(super) fn library_add(&mut self, games: &[Game], user: &str) {
        if self.library.add(games, user) {
            self.library.save();
        }
    }

    pub(super) fn render_found(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let Some(f) = self.found.as_ref() else { return div() };
        let small = |t: String| div().text_size(u(13.)).line_height(u(19.)).text_color(rgb(th().muted)).child(t);
        let from_review = f.from_review;
        let side = if f.pos.turn() == Color::White { "White" } else { "Black" };
        let count = f.matches.as_ref().map(|m| m.hits.len());
        let head = card().p(u(18.)).flex().items_center().gap(u(18.)).child(
            board_view::mini_board(&crate::skins::current(), &f.pos, f.flipped, 176.).border(bw()).border_color(rgb(th().line)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_start()
                .gap(u(10.))
                .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child(match count {
                    None => "Looking…".to_string(),
                    Some(0) => "Not in your games yet".into(),
                    Some(1) => "1 game of yours was here".into(),
                    Some(n) => format!("{n} games of yours were here"),
                }))
                .child(small(format!("{side} to move. Searched {} games of yours.", self.library.games.len())))
                .child(
                    button("fd-more", if f.fetching { "Fetching your games…" } else { "Fetch my last 200 games" }, false)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.found_fetch(cx))),
                )
                .children(f.note.clone().map(|e| div().text_size(u(13.)).text_color(rgb(th().loss)).child(e))),
        );
        let mut body = div().flex().flex_col().gap(u(16.)).child(head);
        if let Some(m) = &f.matches {
            if !m.next.is_empty() {
                let mut moves = card().p(u(18.)).flex().flex_col().gap(u(6.)).child(
                    div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child("What was played from here"),
                );
                for (mv, t) in m.next.iter().take(8) {
                    moves = moves.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(12.))
                            .h(u(28.))
                            .child(div().w(u(70.)).text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(mv.clone()))
                            .child(div().flex_1().text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                                "{} won, {} drawn, {} lost",
                                t.wins,
                                t.draws,
                                t.losses()
                            )))
                            .child(div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("{:.0}%", t.score()))),
                    );
                }
                body = body.child(moves);
            }
            let mut list = div().flex().flex_col().gap(u(6.));
            for (i, h) in m.hits.iter().take(SHOWN).enumerate() {
                let g = &h.entry.game;
                let user = h.entry.user.clone();
                let white = g.user_is_white(&user);
                let opp = if white { &g.black } else { &g.white }.username.clone();
                let (game, me, ply) = (g.clone(), user.clone(), h.ply);
                let next = match &h.next {
                    Some(n) => format!("move {}, then {n}", h.ply / 2 + 1),
                    None => "the game ended here".into(),
                };
                list = list.child(
                    div()
                        .id(("fd-game", i))
                        .flex()
                        .items_center()
                        .gap(u(12.))
                        .px(u(14.))
                        .h(u(58.))
                        .flex_shrink_0()
                        .rounded(rad(10.))
                        .bg(rgb(th().surface))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(th().raised)))
                        .child(result_view::emblem(g.outcome_for(&user), 36.))
                        .child(div().flex_1().min_w_0().truncate().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(format!("vs {opp}")))
                        .child(small(next))
                        .child(small(format!("{} · {}", g.source.name(), chesscom::format_date(g.end_time))))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                            t.open_at = Some((game.id.clone(), ply));
                            t.review_game(game.clone(), me.clone(), cx)
                        })),
                );
            }
            body = body.child(list);
            if m.hits.len() > SHOWN {
                body = body.child(small(format!("And {} older ones.", m.hits.len() - SHOWN)));
            }
        }
        div().flex_1().min_h_0().flex().flex_col().child(
            div().id("found").flex_1().min_h_0().overflow_y_scroll().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(u(900.))
                    .px(u(36.))
                    .pb(u(32.))
                    .flex()
                    .flex_col()
                    .gap(u(18.))
                    .child(div().flex().child(button("fd-back", "← Back", false).h(u(30.)).on_click(cx.listener(
                        move |t, _: &ClickEvent, _, cx| {
                            t.screen = if from_review { Screen::Review } else { Screen::Analysis };
                            cx.notify()
                        },
                    ))))
                    .child(page_title("Have I had this before?", "Your games that reached this position, by any order of moves."))
                    .child(body),
            ),
        )
    }
}
