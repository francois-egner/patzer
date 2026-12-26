//! Reviewing your new games without being asked: after a game on Lichess, when the app starts,
//! and every few minutes. Home then shows what came out.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const FILE: &str = "fresh.json";
/// Games of a player seen for the first time; everything older is left to the button in Insights.
const FIRST: usize = 3;
/// Most games taken at once, the newest first.
const AT_ONCE: usize = 10;
/// Reviews kept for the card on Home.
const KEPT: usize = 10;
const EVERY: Duration = Duration::from_secs(600);
/// Lichess needs a moment before a finished game can be fetched.
const AFTER_GAME: Duration = Duration::from_secs(5);

/// A game reviewed by itself and not opened yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Fresh {
    game: Game,
    user: String,
    accuracy: f64,
    /// Mistakes that became exercises.
    mistakes: usize,
}

pub(super) struct AutoUi {
    fresh: Vec<Fresh>,
    /// Games that could not be reviewed; not tried again until the app restarts.
    failed: HashSet<String>,
}

impl AutoUi {
    pub(super) fn new() -> AutoUi {
        AutoUi { fresh: storage::load_json(FILE), failed: HashSet::new() }
    }
}

/// The games to review now, and the time after which games count as new. `games` are newest first.
fn pick(games: &[Game], since: Option<i64>, known: impl Fn(&Game) -> bool) -> (Vec<Game>, i64) {
    let since = since.unwrap_or_else(|| games.get(FIRST).map(|g| g.end_time).unwrap_or(0));
    (games.iter().filter(|g| g.end_time > since && !known(g)).take(AT_ONCE).cloned().collect(), since)
}

fn since_key(source: Source, user: &str) -> String {
    format!("auto.since.{}.{}", if source == Source::Lichess { "lichess" } else { "chesscom" }, user.to_lowercase())
}

impl ChessApp {
    pub(super) fn auto_on(&self) -> bool {
        self.pref("auto.review") != Some("off")
    }

    /// Looks for new games now and every few minutes. The first look at Lichess comes with the game list.
    pub(super) fn auto_begin(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        self.auto_fetch(Source::ChessCom, cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                if this.update(cx, |t, cx| t.auto_look(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    pub(super) fn auto_look(&mut self, cx: &mut Context<Self>) {
        self.auto_fetch(Source::Lichess, cx);
        self.auto_fetch(Source::ChessCom, cx);
    }

    pub(super) fn auto_after_game(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AFTER_GAME).await;
            let _ = this.update(cx, |t, cx| t.auto_fetch(Source::Lichess, cx));
        })
        .detach();
    }

    fn auto_fetch(&mut self, source: Source, cx: &mut Context<Self>) {
        // Later is early enough while you play.
        if !self.auto_on() || self.play.in_running_game() {
            return;
        }
        let (user, token) = match source {
            Source::Lichess => (self.cfg.lichess_username.clone(), self.token.clone()),
            _ => (self.pref("me.chesscom").unwrap_or("").to_string(), None),
        };
        if user.is_empty() || (source == Source::Lichess && token.is_none()) {
            return;
        }
        let name = user.clone();
        // Errors stay quiet: nobody asked, and the next look comes by itself.
        self.in_account(cx, move || accounts_view::fetch_games(source, &name, token.as_deref()), move |t, r, cx| {
            let Ok(games) = r else { return };
            t.auto_take(source, &user, &games, cx);
            if source == Source::Lichess {
                t.games = games;
                t.games_error = None;
            }
        });
    }

    /// Freshly loaded games of yours: the new ones are queued for review.
    pub(super) fn auto_take(&mut self, source: Source, user: &str, games: &[Game], cx: &mut Context<Self>) {
        self.drills_backfill(source, user, games, cx);
        if self.is_me(source, user) {
            self.library_add(games, user);
        }
        if self.insights.record.fill_ratings(games, user) {
            self.insights.record.save();
        }
        if !self.auto_on() || !self.is_me(source, user) || games.is_empty() || engine::find_stockfish().is_none() {
            return;
        }
        let key = since_key(source, user);
        let saved = self.pref(&key).and_then(|v| v.parse().ok());
        let (new, since) = pick(games, saved, |g| {
            self.auto.failed.contains(&g.id) || self.insights.record.has(&g.id, user) || storage::has_analysis(&g.id)
        });
        if saved.is_none() {
            self.set_pref(&key, since.to_string());
        }
        self.batch_start(new.into_iter().map(|g| (g, user.to_string())).collect(), true, cx);
    }

    pub(super) fn auto_failed(&mut self, id: String) {
        self.auto.failed.insert(id);
    }

    /// Stopped by hand: the games left out don't come back on the next look.
    pub(super) fn auto_skip(&mut self, left: impl Iterator<Item = (Game, String)>) {
        for (g, user) in left {
            let key = since_key(g.source, &user);
            let old = self.pref(&key).and_then(|v| v.parse().ok()).unwrap_or(0);
            if g.end_time > old {
                self.cfg.prefs.insert(key, g.end_time.to_string());
            }
        }
        storage::save_config(&self.cfg);
    }

    pub(super) fn auto_reviewed(&mut self, game: Game, user: String, rv: &GameReview, mistakes: usize) {
        let accuracy = rv.accuracy[!game.user_is_white(&user) as usize];
        self.auto.fresh.retain(|f| f.game.id != game.id);
        self.auto.fresh.push(Fresh { game, user, accuracy, mistakes });
        self.auto.fresh.sort_by_key(|f| std::cmp::Reverse(f.game.end_time));
        self.auto.fresh.truncate(KEPT);
        storage::save_json(FILE, &self.auto.fresh);
    }

    /// An opened review is no longer news.
    pub(super) fn auto_seen(&mut self, id: &str) {
        let n = self.auto.fresh.len();
        self.auto.fresh.retain(|f| f.game.id != id);
        if self.auto.fresh.len() != n {
            storage::save_json(FILE, &self.auto.fresh);
        }
    }

    /// The setting, wherever your games are listed.
    pub(super) fn auto_switch(&self, id: &'static str, cx: &mut Context<Self>) -> gpui::Div {
        let on = self.auto_on();
        div()
            .flex()
            .items_center()
            .gap(u(10.))
            .child(shell::switch(id, on).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.set_pref("auto.review", if on { "off" } else { "on" });
                if on {
                    if t.batch.as_ref().is_some_and(|b| b.auto) {
                        t.batch_stop(cx);
                    }
                } else {
                    t.auto_look(cx);
                }
                cx.notify();
            })))
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("Review my new games automatically, in the background"))
    }

    /// Home: the review that is running, and the new ones to look at.
    pub(super) fn auto_card(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let running = self.batch.as_ref().filter(|b| b.auto && b.done + b.failed < b.total);
        if running.is_none() && self.auto.fresh.is_empty() {
            return None;
        }
        let title = match running {
            Some(b) if b.paused => "New games wait until you are done".to_string(),
            Some(b) => format!("Reviewing your new games: {} of {}", b.done + b.failed + 1, b.total),
            None => "New reviews".into(),
        };
        let mut card = card().p(u(16.)).flex().flex_col().gap(u(4.)).child(
            div()
                .flex()
                .items_center()
                .gap(u(12.))
                .pb(u(4.))
                .child(div().flex_1().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .children(running.map(|_| {
                    button("auto-stop", "Stop", false).h(u(28.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.batch_stop(cx)))
                }))
                .children((!self.auto.fresh.is_empty()).then(|| {
                    button("auto-clear", "Clear list", false).h(u(28.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.auto.fresh.clear();
                        storage::save_json(FILE, &t.auto.fresh);
                        cx.notify();
                    }))
                })),
        );
        for (i, f) in self.auto.fresh.iter().take(5).enumerate() {
            let opp = if f.game.user_is_white(&f.user) { &f.game.black } else { &f.game.white };
            let what = match f.mistakes {
                0 => "nothing to practise".to_string(),
                1 => "1 mistake to practise".into(),
                n => format!("{n} mistakes to practise"),
            };
            let (game, user) = (f.game.clone(), f.user.clone());
            card = card.child(
                div()
                    .id(("fresh", i))
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .px(u(8.))
                    .h(u(54.))
                    .rounded(rad(10.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(th().raised)))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.review_game(game.clone(), user.clone(), cx)))
                    .child(result_view::emblem(f.game.outcome_for(&f.user), 34.))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(format!("vs {}", opp.username)))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("Accuracy {:.1} · {what}", f.accuracy)))
                    .child(div().text_size(u(14.)).text_color(rgb(th().brass)).child("›")),
            );
        }
        Some(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_games_are_picked() {
        let (g, _) = crate::mistakes::tests::sample();
        // Newest first, as the sites send them.
        let games: Vec<Game> = (1..=20).rev().map(|i| Game { id: format!("g{i}"), end_time: i, ..g.clone() }).collect();
        let ids = |v: &[Game]| v.iter().map(|g| g.end_time).collect::<Vec<_>>();
        let (first, since) = pick(&games, None, |_| false);
        assert_eq!((ids(&first), since), (vec![20, 19, 18], 17));
        assert_eq!(ids(&pick(&games, Some(17), |g| g.end_time == 19).0), [20, 18]);
        assert_eq!(pick(&games, Some(0), |_| false).0.len(), AT_ONCE);
        assert!(pick(&games, Some(20), |_| false).0.is_empty());
        // Somebody with fewer games than that: all of them.
        assert_eq!(ids(&pick(&games[18..], None, |_| false).0), [2, 1]);
    }

    #[test]
    fn a_new_review_survives_a_restart() {
        let (game, _) = crate::mistakes::tests::sample();
        let f = Fresh { game, user: "Bob".into(), accuracy: 71.5, mistakes: 1 };
        let back: Fresh = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!((back.game.id, back.game.winner, back.game.pgn), (f.game.id, Some(Color::White), f.game.pgn));
    }
}
