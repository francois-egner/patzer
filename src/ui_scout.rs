//! Games screen, "Openings" of a player: what they play, how they score with it, and where they
//! lose most.

use super::shell::{seg_box, seg_button};
use super::*;
use crate::scout::{self, Filter, Report, Tally, line_text};
use shakmaty::Move;
use shakmaty::san::San;

pub(super) struct Scout {
    source: Source,
    user: String,
    /// `None` while loading.
    report: Option<Result<Report, String>>,
    filter: Filter,
    /// Moves gone into, in SAN.
    path: Vec<String>,
}

/// The position after these moves, and the moves themselves.
fn walk(path: &[String]) -> (Chess, Vec<Move>) {
    let mut pos = Chess::default();
    let mut moves = Vec::new();
    for s in path {
        let Some(m) = s.parse::<San>().ok().and_then(|s| s.to_move(&pos).ok()) else { break };
        pos.play_unchecked(m);
        moves.push(m);
    }
    (pos, moves)
}

fn games(n: u32) -> String {
    if n == 1 { "1 game".into() } else { format!("{n} games") }
}

fn small(t: String) -> gpui::Div {
    div().text_size(u(13.)).line_height(u(19.)).text_color(rgb(th().muted)).child(t)
}

fn heading(t: &str) -> gpui::Div {
    div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(t.to_string())
}

/// Wins, draws and losses as one bar, with the points at its end.
fn score_bar(t: &Tally) -> gpui::Div {
    let part = |n: u32, c: u32| (n > 0).then(|| div().h_full().w(gpui::relative(n as f32 / t.games.max(1) as f32)).bg(rgb(c)));
    div()
        .flex()
        .items_center()
        .gap(u(12.))
        .child(
            div()
                .flex()
                .w(u(150.))
                .h(u(10.))
                .rounded(rad(4.))
                .overflow_hidden()
                .children(part(t.wins, th().win))
                .children(part(t.draws, th().muted))
                .children(part(t.losses(), th().loss)),
        )
        .child(div().w(u(44.)).text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("{:.0}%", t.score())))
}

impl ChessApp {
    /// Whether the openings of this player are shown instead of their games.
    pub(super) fn scout_shown(&self, source: Source, user: &str) -> bool {
        !self.play.in_running_game() && self.scout.as_ref().is_some_and(|s| s.source == source && s.user == user)
    }

    pub(super) fn scout_close(&mut self, cx: &mut Context<Self>) {
        self.scout = None;
        self.scout_gen += 1;
        self.lookup_resume(cx);
        cx.notify();
    }

    /// Looks through a player's recent games. Not during a live game: that would be help.
    pub(super) fn scout_open(&mut self, source: Source, user: String, cx: &mut Context<Self>) {
        if self.play.in_running_game() {
            return;
        }
        self.scout_gen += 1;
        let generation = self.scout_gen;
        self.scout = Some(Scout {
            source,
            user: user.clone(),
            report: None,
            filter: Filter { white: true, class: String::new() },
            path: Vec::new(),
        });
        cx.notify();
        let token = self.token.clone();
        let work = move || {
            let games = match source {
                Source::ChessCom => chesscom::fetch_recent_games(&user, scout::GAMES),
                _ => lichess::fetch_recent_games(&user, scout::GAMES, token.as_deref()),
            }?;
            let report = Report::new(&games, &user);
            Ok((games, report))
        };
        self.in_background(cx, work, move |t, r: Result<_, String>, _| {
            if t.scout_gen != generation {
                return;
            }
            let Some(s) = t.scout.as_mut() else { return };
            let (source, user) = (s.source, s.user.clone());
            let (games, report) = match r {
                Ok((g, rep)) => (Ok(g), Ok(rep)),
                Err(e) => (Err(e.clone()), Err(e)),
            };
            s.report = Some(report);
            t.lookup_fill(source, &user, games);
        });
    }

    fn scout_go(&mut self, path: Vec<String>, cx: &mut Context<Self>) {
        if let Some(s) = self.scout.as_mut() {
            s.path = path;
            cx.notify();
        }
    }

    pub(super) fn render_scout(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let col = div().id("scout").flex().flex_col().gap(u(16.)).flex_1().min_h_0().overflow_y_scroll().pb_6();
        let Some(s) = self.scout.as_ref() else { return col };
        let site = s.source.name();
        let r = match &s.report {
            None => return col.child(small(format!("Loading up to {} games of {} from {site}…", scout::GAMES, s.user))),
            Some(Err(e)) => return col.child(div().text_size(u(14.)).text_color(rgb(th().loss)).child(e.clone())),
            Some(Ok(r)) => r,
        };
        let own = self.is_me(s.source, &s.user);
        let who = if own { "You".to_string() } else { s.user.clone() };
        let f = &s.filter;
        let sides = seg_box().w(u(240.)).children([(true, "As White"), (false, "As Black")].map(|(w, label)| {
            seg_button(SharedString::from(format!("sc-{w}")), label, f.white == w).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                if let Some(s) = t.scout.as_mut() {
                    s.filter.white = w;
                    s.path.clear();
                }
                cx.notify();
            }))
        }));
        let classes = r.classes();
        let speeds = (classes.len() > 1).then(|| {
            div().flex().gap(u(6.)).children([String::new()].into_iter().chain(classes).map(|c| {
                let label = if c.is_empty() { "All".to_string() } else { capitalize(&c) };
                chip(format!("sc-c-{c}"), label, f.class == c).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    if let Some(s) = t.scout.as_mut() {
                        s.filter.class = c.clone();
                        s.path.clear();
                    }
                    cx.notify();
                }))
            }))
        });
        let col = col.child(div().flex().flex_wrap().items_center().gap(u(12.)).child(sides).children(speeds));
        let here = r.at(f, &s.path);
        if r.at(f, &[]).games == 0 {
            return col.child(small("No games with this colour and speed.".into()));
        }

        // Where they do clearly worse than usual.
        let weak = r.weak_spot(f).map(|(line, t)| {
            let go = line.clone();
            card()
                .p(u(18.))
                .flex()
                .items_center()
                .gap(u(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(u(4.))
                        .child(heading(if own { "Your weak spot" } else { "Weak spot" }))
                        .child(div().text_size(u(15.)).child(line_text(&line)))
                        .child(small(format!(
                            "{who} scored {:.0}% in {} here, and {:.0}% overall.",
                            t.score(),
                            games(t.games),
                            r.at(f, &[]).score()
                        ))),
                )
                .child(button("sc-weak", "Show it", true).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.scout_go(go.clone(), cx))))
        });

        // The moves, one step at a time.
        let (pos, moves) = walk(&s.path);
        // Your view: an opponent playing White is seen from Black's side.
        let flipped = f.white != own;
        let mut crumbs = div().flex().flex_wrap().items_center().gap(u(4.));
        for i in 0..=s.path.len() {
            let to = s.path[..i].to_vec();
            let label = match i {
                0 => "Start".to_string(),
                _ if i % 2 == 1 => format!("{}. {}", i / 2 + 1, s.path[i - 1]),
                _ => s.path[i - 1].clone(),
            };
            crumbs = crumbs.child(
                chip(format!("sc-p-{i}"), label, i == s.path.len())
                    .h(u(26.))
                    .px(u(8.))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.scout_go(to.clone(), cx))),
            );
        }
        let next = r.next(f, &s.path);
        let theirs = (s.path.len() % 2 == 0) == f.white;
        let mut rows = div().flex().flex_col();
        for (i, (mv, t)) in next.iter().take(8).enumerate() {
            let mut to = s.path.clone();
            to.push(mv.clone());
            rows = rows.child(
                div()
                    .id(("sc-m", i))
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .h(u(34.))
                    .px(u(8.))
                    .rounded(rad(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(th().raised)))
                    .child(div().w(u(64.)).text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(mv.clone()))
                    .child(div().flex_1().text_size(u(13.)).text_color(rgb(th().muted)).child(games(t.games)))
                    .child(score_bar(t))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.scout_go(to.clone(), cx))),
            );
        }
        let what = match (next.is_empty(), theirs, own) {
            (true, ..) => "No further moves in these games.".to_string(),
            (_, true, true) => "What you play here".into(),
            (_, true, false) => format!("What {} plays here", s.user),
            (_, false, true) => "What opponents play against you".into(),
            (_, false, false) => format!("What opponents play against {}", s.user),
        };
        let explorer = card().p(u(18.)).flex().gap(u(20.)).child(
            div()
                .flex()
                .flex_col()
                .gap(u(10.))
                .flex_shrink_0()
                .child(board_view::mini_board(&crate::skins::current(), &pos, flipped, 256.).border(bw()).border_color(rgb(th().line)))
                .child(button("sc-open", "Open on the analysis board", false).on_click(
                    cx.listener(move |t, _: &ClickEvent, _, cx| t.explore_line(&moves, flipped, cx)),
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(u(10.))
                .child(crumbs)
                .child(div().flex().justify_between().items_center().child(heading(&what)).child(small(format!("{}, {:.0}%", games(here.games), here.score()))))
                .child(rows),
        );

        let mut table = card().flex_1().min_w_0().p(u(18.)).flex().flex_col().gap(u(8.)).child(heading("Openings"));
        for (name, t) in r.openings(f).iter().take(8) {
            table = table.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .h(u(26.))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(14.)).child(name.clone()))
                    .child(div().w(u(64.)).text_size(u(13.)).text_color(rgb(th().muted)).child(games(t.games)))
                    .child(score_bar(t)),
            );
        }
        let defeats = r.defeats(f);
        let lost = (!defeats.is_empty()).then(|| {
            card()
                .w(u(230.))
                .flex_shrink_0()
                .p(u(18.))
                .flex()
                .flex_col()
                .gap(u(8.))
                .child(heading(if own { "How you lose" } else { "How they lose" }))
                .children(defeats.into_iter().take(5).map(|(why, n)| {
                    div().flex().justify_between().text_size(u(14.)).child(capitalize(&why)).child(div().text_color(rgb(th().muted)).child(n.to_string()))
                }))
        });
        col.children(weak)
            .child(explorer)
            .child(div().flex().items_start().gap(u(16.)).child(table).children(lost))
            .child(small(format!(
                "From the last {} on {site}. The percentage counts a win as 1 and a draw as half, seen from {}.",
                games(r.len() as u32),
                if own { "your side".to_string() } else { format!("{}'s side", s.user) }
            )))
    }
}
