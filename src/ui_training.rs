//! Training: your own mistakes as exercises. The other tabs live in `ui_drills.rs`,
//! `ui_openings.rs` and `ui_insights.rs`.

use super::shell::{icon, Icon, page_title, seg_box, seg_button};
use super::*;
use crate::mistakes::{self, CLOSE, Card, Deck};
use shakmaty::Move;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tab {
    Mistakes,
    /// Safe or blunder: one of two moves loses.
    Picks,
    /// Won positions that were not converted.
    Won,
    Openings,
    Insights,
}

#[derive(PartialEq)]
enum Stage {
    Asking,
    /// Stockfish is judging a move that isn't the one from the review.
    Checking,
    /// Solved, or the answer was shown.
    Done,
}

/// One card on the board.
struct Exercise {
    card: Card,
    start: Chess,
    /// Position on the board: the start, or after a move.
    pos: Chess,
    last: Option<Move>,
    stage: Stage,
    /// Missed at least once, or the answer was shown.
    failed: bool,
    hint: bool,
    /// What the last try was worth: (good, text).
    verdict: Option<(bool, String)>,
    /// Moves of the better line shown after solving.
    step: usize,
}

struct Session {
    /// Cards still to come.
    left: Vec<String>,
    total: usize,
    done: usize,
    right: usize,
    /// Only for practice: nothing gets a new date unless it is missed.
    practice: bool,
    now: Option<Exercise>,
}

pub(super) struct TrainingUi {
    pub(super) tab: Tab,
    pub(super) deck: Deck,
    session: Option<Session>,
    /// Bumped with every new exercise, so late engine answers are dropped.
    generation: u64,
}

impl TrainingUi {
    pub(super) fn new() -> TrainingUi {
        TrainingUi { tab: Tab::Mistakes, deck: Deck::load(), session: None, generation: 0 }
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A number with its label.
pub(super) fn tile(value: String, label: &str) -> gpui::Div {
    card()
        .flex_1()
        .p(u(16.))
        .flex()
        .flex_col()
        .gap(u(2.))
        .child(div().font_family(title_font()).text_size(u(28.)).line_height(u(34.)).font_weight(FontWeight::BOLD).child(value))
        .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(label.to_string()))
}

/// What to show when there is nothing yet, with one way forward.
pub(super) fn empty_state(title: &str, text: &str, action: gpui::Stateful<gpui::Div>) -> gpui::Div {
    card()
        .p(u(28.))
        .flex()
        .flex_col()
        .items_start()
        .gap(u(10.))
        .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child(title.to_string()))
        .child(div().max_w(u(620.)).text_size(u(14.)).line_height(u(21.)).text_color(rgb(th().muted)).child(text.to_string()))
        .child(action.mt(u(6.)))
}

/// Right, wrong or neutral feedback beside the board.
pub(super) fn verdict_box(good: bool, text: String) -> gpui::Div {
    div()
        .p(u(14.))
        .rounded(rad(10.))
        .bg(hex_alpha(if good { th().win } else { th().loss }, 0.14))
        .text_size(u(14.))
        .line_height(u(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

/// Squares of a move, in the skin's colours.
pub(super) fn last_move_marks(m: Option<(Option<Square>, Square)>) -> Vec<(Square, Hsla)> {
    let skin = crate::skins::current();
    let Some((from, to)) = m else { return Vec::new() };
    from.map(|f| (f, skin.last_from_color())).into_iter().chain([(to, skin.last_color())]).collect()
}

/// "White to move" with a dot in that colour.
pub(super) fn side_prompt(color: Color, title: String, sub: String) -> gpui::Div {
    div()
        .child(
            div()
                .size(u(14.))
                .flex_shrink_0()
                .rounded(round_r())
                .border(bw())
                .border_color(rgb(th().line))
                .bg(rgb(if color == Color::White { 0xf3eee2 } else { 0x232a3d })),
        )
        .child(div().flex_shrink_0().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().min_w_0().truncate().text_size(u(13.)).text_color(rgb(th().muted)).child(sub))
}

impl ChessApp {
    pub(super) fn open_training(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        self.screen = Screen::Training;
        cx.notify();
    }

    fn training_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.board.reset();
        self.training.tab = tab;
        cx.notify();
    }

    /// Exercises and opening lines waiting today.
    pub(super) fn training_due(&self) -> usize {
        let now = storage::now();
        self.training.deck.due(now).len() + self.openings_due(now)
    }

    /// The card on Home that brings you to today's training.
    pub(super) fn due_card(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let now = storage::now();
        let (m, o) = (self.training.deck.due(now).len(), self.openings_due(now));
        if m + o == 0 {
            return None;
        }
        let mut parts = Vec::new();
        if m > 0 {
            parts.push(plural(m, "mistake from your games", "mistakes from your games"));
        }
        if o > 0 {
            parts.push(plural(o, "opening line", "opening lines"));
        }
        let first = if m > 0 { Tab::Mistakes } else { Tab::Openings };
        Some(
            card()
                .p(u(16.))
                .flex()
                .items_center()
                .gap(u(16.))
                .child(icon(Icon::Training, th().brass, 26.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(u(2.))
                        .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child("Today's training"))
                        .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("{} to go over.", parts.join(" and ")))),
                )
                .child(button("due-train", "Start training", true).h(u(36.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.training.tab = first;
                    t.open_training(cx);
                    if first == Tab::Mistakes {
                        t.start_due(cx);
                    } else {
                        t.drill_any_due(cx);
                    }
                }))),
        )
    }

    // ----- a session ---------------------------------------------------------------

    pub(super) fn start_due(&mut self, cx: &mut Context<Self>) {
        self.training.tab = Tab::Mistakes;
        let ids = self.training.deck.due(storage::now());
        self.start_session(ids, false, cx);
    }

    /// Everything not learned yet, whatever its date.
    fn start_practice(&mut self, cx: &mut Context<Self>) {
        let mut ids: Vec<String> = self.training.deck.active().filter(|c| !c.schedule.learned()).map(|c| c.id.clone()).collect();
        crate::learn::Rng::from_time().shuffle(&mut ids);
        self.start_session(ids, true, cx);
    }

    fn start_session(&mut self, ids: Vec<String>, practice: bool, cx: &mut Context<Self>) {
        if ids.is_empty() {
            cx.notify();
            return;
        }
        let total = ids.len();
        self.training.session = Some(Session { left: ids, total, done: 0, right: 0, practice, now: None });
        self.next_exercise(cx);
    }

    fn next_exercise(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        self.training.generation += 1;
        let Some(s) = self.training.session.as_mut() else { return };
        s.now = None;
        while !s.left.is_empty() {
            let id = s.left.remove(0);
            let card = self.training.deck.get_mut(&id).map(|c| c.clone());
            if let Some((card, start)) = card.and_then(|c| c.position().map(|p| (c, p))) {
                s.now = Some(Exercise {
                    pos: start.clone(),
                    start,
                    card,
                    last: None,
                    stage: Stage::Asking,
                    failed: false,
                    hint: false,
                    verdict: None,
                    step: 0,
                });
                break;
            }
            s.done += 1;
        }
        cx.notify();
    }

    fn end_session(&mut self, cx: &mut Context<Self>) {
        self.training.session = None;
        self.training.generation += 1;
        self.board.reset();
        cx.notify();
    }

    /// The first miss decides: the card comes back tomorrow.
    fn exercise_missed(&mut self) {
        let Some(x) = self.training.session.as_mut().and_then(|s| s.now.as_mut()) else { return };
        if x.failed {
            return;
        }
        x.failed = true;
        let id = x.card.id.clone();
        if let Some(c) = self.training.deck.get_mut(&id) {
            c.schedule.record(false, storage::now());
            self.training.deck.save();
        }
    }

    fn exercise_solved(&mut self, text: String) {
        let Some(s) = self.training.session.as_mut() else { return };
        let Some(x) = s.now.as_mut() else { return };
        x.stage = Stage::Done;
        x.verdict = Some((true, text));
        s.done += 1;
        let clean = !x.failed && !x.hint;
        if clean {
            s.right += 1;
        }
        // A hint counts like a miss; a clean answer in practice changes nothing.
        let (id, hint, practice) = (x.card.id.clone(), x.hint, s.practice);
        if hint {
            self.exercise_missed();
        } else if clean && !practice {
            if let Some(c) = self.training.deck.get_mut(&id) {
                c.schedule.record(true, storage::now());
                self.training.deck.save();
            }
        }
    }

    fn mistakes_move(&mut self, m: Move, cx: &mut Context<Self>) {
        let Some(x) = self.training.session.as_mut().and_then(|s| s.now.as_mut()) else { return };
        if x.stage != Stage::Asking {
            return;
        }
        let u = mistakes::uci(m);
        let san = shakmaty::san::SanPlus::from_move(x.start.clone(), m).to_string();
        x.pos.play_unchecked(m);
        x.last = Some(m);
        self.board.reset();
        if x.card.is_solution(&u) || x.pos.is_checkmate() {
            self.exercise_solved(format!("{san} is right."));
            return;
        }
        if u == x.card.played_uci {
            self.exercise_wrong(format!("{san} is what you played in the game."));
            return;
        }
        x.stage = Stage::Checking;
        let me = mistakes::solver(&x.start);
        let best = x.card.win;
        let after = x.pos.clone();
        let over = review::terminal_eval(&after);
        self.training.generation += 1;
        let generation = self.training.generation;
        let judge = move |t: &mut Self, eval: Option<Eval>, answer: Option<String>| {
            if t.training.generation != generation {
                return;
            }
            match eval {
                Some(e) if best - mistakes::win_for(e, me) < CLOSE => {
                    t.exercise_solved(format!("{san} is just as good."));
                }
                Some(_) => t.exercise_wrong(match answer {
                    Some(a) => format!("{san} is not it: your opponent answers {a}."),
                    None => format!("{san} is not it."),
                }),
                None => t.exercise_wrong(format!("{san} is not the move from the review.")),
            }
        };
        if let Some(e) = over {
            judge(self, Some(e), None);
            return;
        }
        self.ask_lines(&after.clone(), 16, 900, cx, move |t, r, _| {
            let first = r.ok().and_then(|l| l.into_iter().next());
            let answer = first
                .as_ref()
                .and_then(|l| l.pv.first())
                .and_then(|u| mistakes::parse_uci(&after, u))
                .map(|m| shakmaty::san::SanPlus::from_move(after.clone(), m).to_string());
            judge(t, first.map(|l| l.eval), answer);
        });
    }

    /// Takes the move back and asks again.
    fn exercise_wrong(&mut self, text: String) {
        self.exercise_missed();
        if let Some(x) = self.training.session.as_mut().and_then(|s| s.now.as_mut()) {
            x.pos = x.start.clone();
            x.last = None;
            x.stage = Stage::Asking;
            x.verdict = Some((false, text));
        }
    }

    fn exercise_show(&mut self, cx: &mut Context<Self>) {
        self.exercise_missed();
        self.board.reset();
        self.training.generation += 1;
        if let Some(s) = self.training.session.as_mut() {
            if let Some(x) = s.now.as_mut() {
                x.stage = Stage::Done;
                x.verdict = None;
                s.done += 1;
            }
        }
        self.exercise_step_to(1, cx);
    }

    /// Shows the first `k` moves of the better line.
    fn exercise_step_to(&mut self, k: usize, cx: &mut Context<Self>) {
        let Some(x) = self.training.session.as_mut().and_then(|s| s.now.as_mut()) else { return };
        if x.stage != Stage::Done {
            return;
        }
        x.step = k.min(x.card.best.len());
        x.pos = x.start.clone();
        x.last = None;
        for u in &x.card.best[..x.step] {
            let Some(m) = mistakes::parse_uci(&x.pos, u) else { break };
            x.pos.play_unchecked(m);
            x.last = Some(m);
        }
        cx.notify();
    }

    fn exercise_remove(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.training.session.as_mut() else { return };
        let Some(x) = s.now.as_ref() else { return };
        if x.stage != Stage::Done {
            s.done += 1;
        }
        let id = x.card.id.clone();
        self.remove_card(&id);
        self.next_exercise(cx);
    }

    fn remove_card(&mut self, id: &str) {
        if let Some(c) = self.training.deck.get_mut(id) {
            c.removed = true;
            self.training.deck.save();
        }
    }

    // ----- hooks for the board and keys -------------------------------------------------

    pub(super) fn training_has_board(&self) -> bool {
        match self.training.tab {
            Tab::Mistakes => self.training.session.as_ref().is_some_and(|s| s.now.is_some()),
            Tab::Picks | Tab::Won => self.drills_have_board(),
            Tab::Openings => self.openings_drilling(),
            Tab::Insights => false,
        }
    }

    pub(super) fn training_board_source(&self) -> Option<(Chess, Color)> {
        match self.training.tab {
            Tab::Openings => return self.openings_board_source(),
            Tab::Picks | Tab::Won => return self.drills_board_source(),
            _ => {}
        }
        let x = self.training.session.as_ref()?.now.as_ref()?;
        (x.stage == Stage::Asking).then(|| (x.pos.clone(), mistakes::solver(&x.start)))
    }

    pub(super) fn training_flipped(&self) -> bool {
        match self.training.tab {
            Tab::Openings => return self.openings_flipped(),
            Tab::Picks | Tab::Won => return self.drills_flipped(),
            _ => {}
        }
        self.training.session.as_ref().and_then(|s| s.now.as_ref()).is_some_and(|x| mistakes::solver(&x.start) == Color::Black)
    }

    pub(super) fn training_move(&mut self, m: Move, cx: &mut Context<Self>) {
        match self.training.tab {
            Tab::Openings => self.openings_move(m, cx),
            Tab::Picks | Tab::Won => self.drills_move(m, cx),
            _ => self.mistakes_move(m, cx),
        }
        cx.notify();
    }

    pub(super) fn training_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        match self.training.tab {
            Tab::Openings => return self.openings_key(ks, cx),
            Tab::Picks | Tab::Won => return self.drills_key(ks, cx),
            Tab::Mistakes | Tab::Insights => {}
        }
        let Some(s) = self.training.session.as_mut() else { return };
        let done = s.now.as_ref().map(|x| (x.stage == Stage::Done, x.step));
        match (ks.key.as_str(), done) {
            ("escape", _) | ("enter", None) => self.end_session(cx),
            ("enter" | "space", Some((true, _))) => self.next_exercise(cx),
            ("right", Some((true, k))) => self.exercise_step_to(k + 1, cx),
            ("left", Some((true, k))) => self.exercise_step_to(k.saturating_sub(1), cx),
            ("h", Some((false, _))) => {
                if let Some(x) = s.now.as_mut() {
                    x.hint = true;
                }
                cx.notify();
            }
            _ => {}
        }
    }

    // ----- views -----------------------------------------------------------------------

    pub(super) fn render_training(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        if self.training_has_board() {
            return match self.training.tab {
                Tab::Openings => self.render_drill(sq, cx),
                Tab::Picks => self.render_pick(sq, cx),
                Tab::Won => self.render_won(sq, cx),
                _ => self.render_exercise(sq, cx),
            };
        }
        let (title, sub) = match self.training.tab {
            Tab::Mistakes => ("Training", "Mistakes from your own games. Find the better move this time."),
            Tab::Picks => ("Training", "Two moves, one of them loses. Pick the safe one."),
            Tab::Won => ("Training", "Games you were winning but did not win. Play them out until you do."),
            Tab::Openings => ("Training", "Your openings, drilled until the moves come by themselves."),
            Tab::Insights => ("Training", "What your reviewed games say about how you play."),
        };
        let tabs = seg_box().w(u(700.)).children(
            [
                (Tab::Mistakes, "My mistakes"),
                (Tab::Picks, "Safe or blunder"),
                (Tab::Won, "Won games"),
                (Tab::Openings, "Openings"),
                (Tab::Insights, "Insights"),
            ]
            .map(|(t, label)| {
                seg_button(SharedString::from(format!("tr-{label}")), label, self.training.tab == t)
                    .on_click(cx.listener(move |a, _: &ClickEvent, _, cx| a.training_tab(t, cx)))
            }),
        );
        let body = match self.training.tab {
            Tab::Mistakes => self.mistakes_home(cx),
            Tab::Picks => self.picks_home(cx),
            Tab::Won => self.won_home(cx),
            Tab::Openings => self.openings_home(cx),
            Tab::Insights => self.insights_home(cx),
        };
        let id = match self.training.tab {
            Tab::Mistakes => "training-mistakes",
            Tab::Picks => "training-picks",
            Tab::Won => "training-won",
            Tab::Openings => "training-openings",
            Tab::Insights => "training-insights",
        };
        div().flex_1().min_h_0().min_w_0().flex().flex_col().child(
            div().id(id).flex_1().min_h_0().overflow_y_scroll().child(
                div()
                    .px(u(36.))
                    .pt(u(8.))
                    .pb(u(32.))
                    .max_w(u(1100.))
                    .flex()
                    .flex_col()
                    .gap(u(20.))
                    .child(page_title(title, sub))
                    .child(tabs)
                    .child(body),
            ),
        )
    }

    fn mistakes_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let now = storage::now();
        let deck = &self.training.deck;
        let due = deck.due(now).len();
        let all: Vec<&Card> = deck.active().collect();
        let learned = all.iter().filter(|c| c.schedule.learned()).count();
        let col = div().flex().flex_col().gap(u(16.));

        // The session that just ended.
        let ended = self.training.session.as_ref().filter(|s| s.now.is_none()).map(|s| {
            card()
                .p(u(20.))
                .flex()
                .items_center()
                .gap(u(16.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(u(4.))
                        .child(div().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::BOLD).child(format!(
                            "{} of {} right at the first try",
                            s.right, s.total
                        )))
                        .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(if s.right == s.total {
                            "All of them come back later, a little further apart each time."
                        } else {
                            "The missed ones come back tomorrow."
                        })),
                )
                .child(button("mk-close", "Done", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.end_session(cx))))
        });

        if all.is_empty() {
            return col.children(ended).child(empty_state(
                "No mistakes collected yet",
                "Review one of your own games. Its worst mistakes land here as exercises, and come back after 1, 3, 7 and 21 days until you know them. \
                 Your connected Lichess accounts count as you. For chess.com, look up your name under Games and press \"This is me\".",
                button("mk-games", "Pick a game to review", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.screen = Screen::Games;
                    cx.notify()
                })),
            ));
        }

        let tiles = div()
            .flex()
            .gap(u(12.))
            .child(tile(due.to_string(), "waiting today"))
            .child(tile((all.len() - learned).to_string(), "being learned"))
            .child(tile(learned.to_string(), "learned"));
        let start = div()
            .flex()
            .items_center()
            .gap(u(10.))
            .when(due > 0, |d| {
                d.child(
                    button("mk-start", format!("Practise {}", plural(due, "mistake", "mistakes")), true)
                        .h(u(42.))
                        .px(u(20.))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.start_due(cx))),
                )
            })
            .when(learned < all.len(), |d| {
                d.child(
                    button("mk-practice", if due > 0 { "Practise all of them" } else { "Practise anyway" }, false)
                        .h(u(42.))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.start_practice(cx))),
                )
            })
            .when(due == 0, |d| d.child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("Nothing is waiting today.")));

        let mut sorted = all.clone();
        sorted.sort_by_key(|c| (c.schedule.learned(), c.schedule.due, std::cmp::Reverse(c.date)));
        let mut list = card().flex().flex_col().px(u(16.));
        const SHOWN: usize = 60;
        for (i, c) in sorted.iter().take(SHOWN).enumerate() {
            let id = c.id.clone();
            let is_due = c.schedule.is_due(now);
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(14.))
                    .h(u(46.))
                    .when(i > 0, |d| d.border_t_1().border_color(rgb(th().line)))
                    .child(div().w(u(130.)).text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(format!("{} {}", c.move_no(), c.played)))
                    .child(div().w(u(80.)).text_size(u(12.)).text_color(rgb(th().muted)).child(c.grade.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(13.)).child(format!(
                        "vs {} · {}",
                        c.opponent,
                        chesscom::format_date(c.date)
                    )))
                    .child(
                        div()
                            .w(u(90.))
                            .text_size(u(12.))
                            .text_color(rgb(if is_due { th().brass } else { th().muted }))
                            .child(c.schedule.when(now)),
                    )
                    .child(button(SharedString::from(format!("mk-del-{i}")), "Remove", false).h(u(26.)).text_size(u(12.)).on_click(cx.listener(
                        move |t, _: &ClickEvent, _, cx| {
                            t.remove_card(&id);
                            cx.notify();
                        },
                    ))),
            );
        }
        let more = (sorted.len() > SHOWN)
            .then(|| div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("And {} more.", sorted.len() - SHOWN)));
        col.children(ended).child(tiles).child(start).child(list).children(more)
    }

    fn render_exercise(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let s = self.training.session.as_ref().expect("session");
        let x = s.now.as_ref().expect("exercise");
        let c = x.card.clone();
        let me = mistakes::solver(&x.start);
        // Before the answer: the opponent's last move. After it: the move on the board.
        let marks = match (&x.last, &c.before) {
            (Some(m), _) => last_move_marks(Some((m.from(), m.to()))),
            (None, Some(b)) if x.step == 0 => {
                let sqr = |r: std::ops::Range<usize>| b.get(r).and_then(|t| t.parse::<Square>().ok());
                last_move_marks(sqr(2..4).map(|to| (sqr(0..2), to)))
            }
            _ => Vec::new(),
        };
        let mut highlights = marks;
        if x.hint && x.stage == Stage::Asking {
            let from = c.best.first().and_then(|b| b.get(0..2)).and_then(|t| t.parse::<Square>().ok());
            highlights.extend(from.map(|f| (f, hex_alpha(th().win, 0.55))));
        }
        let pos = x.pos.clone();
        let (stage_done, checking, step, verdict, hint_used, failed) =
            (x.stage == Stage::Done, x.stage == Stage::Checking, x.step, x.verdict.clone(), x.hint, x.failed);
        let (n, total, left, practice) = ((s.done + !stage_done as usize).min(s.total), s.total, s.left.len(), s.practice);
        let input = Some(BoardKind::Training);
        let board = self.board_el(
            BoardSpec { pos: &pos, flipped: me == Color::Black, s: sq, highlights, badge_at: None, arrows: Vec::new(), input, coords: None, pieces: None },
            cx,
        );
        let side = if me == Color::White { "White" } else { "Black" };
        let prompt = side_prompt(
            me,
            format!("You play {side}"),
            if checking {
                "Stockfish is checking your move…".into()
            } else if stage_done {
                "Solved".into()
            } else {
                "Find a better move".into()
            },
        );

        let mut panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(button("mk-back", "←", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.end_session(cx))))
                    .child(div().flex_1().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child("Your mistake"))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("{n} of {total}"))),
            )
            .child(div().text_size(u(14.)).line_height(u(21.)).child(format!(
                "Against {} on {} you played {}{}, a {}.",
                c.opponent,
                chesscom::format_date(c.date),
                c.move_no(),
                c.played,
                c.grade.to_lowercase()
            )));
        if let Some((good, text)) = verdict {
            panel = panel.child(verdict_box(good, text));
        }
        if stage_done {
            // The better line, one chip per move.
            let mut p = c.position().unwrap_or_default();
            let mut row = div().flex().flex_wrap().gap(u(4.));
            for (j, uc) in c.best.iter().enumerate() {
                let Some(m) = mistakes::parse_uci(&p, uc) else { break };
                let num = crate::li_explore::move_number(&p, j == 0).map(|n| format!("{n} ")).unwrap_or_default();
                let san = shakmaty::san::SanPlus::from_move(p.clone(), m).to_string();
                p.play_unchecked(m);
                let on = j + 1 == step;
                row = row.child(
                    div()
                        .id(("mk-line", j))
                        .px(u(7.))
                        .h(u(26.))
                        .flex()
                        .items_center()
                        .rounded(rad(6.))
                        .cursor_pointer()
                        .text_size(u(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(rgb(if on { th().brass } else { th().raised }))
                        .when(on, |d| d.text_color(rgb(th().accent_ink)))
                        .child(format!("{num}{san}"))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.exercise_step_to(j + 1, cx))),
                );
            }
            let when = if practice && !failed && !hint_used {
                None
            } else {
                self.training.deck.active().find(|k| k.id == c.id).map(|k| match k.schedule.when(storage::now()) {
                    w if w == "Learned" => "Learned: this one won't come back.".to_string(),
                    w => format!("Comes back {}.", w.to_lowercase()),
                })
            };
            panel = panel
                .child(div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child("The better line"))
                .child(row)
                .child(div().font_family(prose_font()).text_size(u(15.)).line_height(u(23.)).child(c.comment.clone()))
                .children(when.map(|w| div().text_size(u(13.)).text_color(rgb(th().muted)).child(w)))
                .child(
                    div()
                        .flex()
                        .gap(u(8.))
                        .child(
                            button("mk-next", if left > 0 { "Next mistake" } else { "Finish" }, true)
                                .flex_1()
                                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.next_exercise(cx))),
                        )
                        .child(button("mk-remove", "Remove", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.exercise_remove(cx)))),
                )
                .child(div().flex().gap(u(14.)).child(hint("Enter", "next")).child(hint("→", "step the line")));
        } else {
            panel = panel
                .child(
                    div()
                        .flex()
                        .gap(u(8.))
                        .child(button("mk-hint", "Hint", false).when(hint_used, |b| b.opacity(0.5)).flex_1().on_click(cx.listener(
                            |t, _: &ClickEvent, _, cx| {
                                if let Some(x) = t.training.session.as_mut().and_then(|s| s.now.as_mut()) {
                                    x.hint = true;
                                }
                                cx.notify();
                            },
                        )))
                        .child(button("mk-show", "Show the answer", false).flex_1().on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.exercise_show(cx)))),
                )
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(if hint_used {
                    "The piece to move is marked. With a hint, the mistake comes back tomorrow."
                } else {
                    "A miss, a hint or the answer brings it back tomorrow."
                }))
                .child(hint("H", "hint"));
        }
        self.drill_layout(prompt, board, panel)
    }
}
