//! Lichess puzzles: train (any theme or opening, rated or casual), the puzzle dashboard,
//! your puzzle history, and retrying missed puzzles. Results are sent when signed in.

use super::*;
use crate::li_puzzle::{self, Activity, Dashboard, FullPuzzle, GameInfo, ThemeResults};
use crate::lichess::Puzzle;
use crate::puzzle::{Outcome, PuzzleState};
use board_view::mini_board;
use super::shell::{seg_box, seg_button, switch};
use shakmaty::Move;
use shakmaty::fen::Fen;

/// Puzzle themes offered as quick chips: (Lichess angle, label). "" is the mix.
const THEMES: [(&str, &str); 8] = [
    ("", "Mix"),
    ("mateIn2", "Mate in 2"),
    ("fork", "Forks"),
    ("pin", "Pins"),
    ("sacrifice", "Sacrifices"),
    ("endgame", "Endgames"),
    ("short", "Short"),
    ("advantage", "Win material"),
];

const DIFFICULTIES: [(&str, &str); 5] =
    [("easiest", "Easiest"), ("easier", "Easier"), ("normal", "Normal"), ("harder", "Harder"), ("hardest", "Hardest")];

/// Dashboard periods, in days.
const DAYS: [u32; 3] = [7, 30, 90];

/// Puzzles fetched per batch, so "Next" starts at once.
const BATCH: u32 = 6;

/// History entries per page.
const HISTORY_PAGE: usize = 30;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Feedback {
    Start,
    Good,
    Wrong,
    Solved,
    Shown,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tab {
    Train,
    Dashboard,
    History,
}

/// Where the current puzzle comes from; decides how its result is sent.
#[derive(Clone, PartialEq)]
enum Mode {
    /// Normal training: rated unless the Rated switch is off or a hint was used.
    Normal,
    /// A puzzle from the history, played before: sent casual, as Lichess never rates it twice.
    Again,
    /// "Retry your mistakes": walks through the ids Lichess returned, sent casual.
    Retry { theme: String, theme_name: String, days: u32, total: usize, left: Vec<String> },
}

pub(super) struct PuzzleUi {
    puzzle: Option<Puzzle>,
    game: Option<GameInfo>,
    state: Option<PuzzleState>,
    /// Shown for a moment instead of the puzzle position (to animate a move), with its last move.
    view: Option<(Chess, Option<Move>)>,
    feedback: Feedback,
    hint: bool,
    /// A hint was shown for this puzzle: Lichess then counts it unrated, as on the site.
    hinted: bool,
    /// Rating change from the last result Lichess counted.
    last_diff: Option<i32>,
    /// Whether the last result was sent as rated.
    last_rated: bool,
    /// The Lichess sign-in lacks `puzzle:write`, so results can't count.
    needs_signin: bool,
    scopes_asked: bool,
    loading: bool,
    error: Option<String>,
    angle: String,
    mode: Mode,
    /// The mode the puzzle on the board was opened in: a newer request may change `mode`
    /// and then fail, and the result must still be counted for what is shown.
    shown_mode: Mode,
    /// Puzzles that had a hint, and puzzles already counted: opening one again changes neither.
    hinted_ids: std::collections::HashSet<String>,
    counted_ids: std::collections::HashSet<String>,
    /// Whether the result of this puzzle was counted already.
    counted: bool,
    solved: u32,
    missed: u32,
    streak: u32,
    rating: Option<u32>,
    rating_asked: bool,
    note: Option<String>,
    /// Increases with every new puzzle, so late timers from an old one do nothing.
    generation: u64,
    pub(super) daily: Option<Puzzle>,
    daily_game: Option<GameInfo>,
    daily_asked: bool,
    tab: Tab,
    /// The "More themes" list is open.
    picker: bool,
    /// Prefetched puzzles for (angle, difficulty, signed in).
    queue: Vec<FullPuzzle>,
    queue_key: (String, String, bool),
    refilling: bool,
    dash_days: u32,
    dash: Option<Dashboard>,
    /// Days of the dashboard shown (or asked for), so switching tabs doesn't fetch again.
    dash_for: Option<u32>,
    dash_loading: bool,
    dash_error: Option<String>,
    history: Vec<Activity>,
    hist_asked: bool,
    hist_loading: bool,
    hist_more: bool,
    hist_error: Option<String>,
    retry_loading: bool,
    retry_note: Option<String>,
}

impl PuzzleUi {
    /// Another account is active: start over, so no result counts for the wrong one.
    pub(super) fn account_changed(&mut self) {
        *self = PuzzleUi {
            generation: self.generation + 1,
            angle: std::mem::take(&mut self.angle),
            dash_days: self.dash_days,
            ..PuzzleUi::new()
        };
    }

    pub(super) fn new() -> PuzzleUi {
        PuzzleUi {
            puzzle: None,
            game: None,
            state: None,
            view: None,
            feedback: Feedback::Start,
            hint: false,
            hinted: false,
            last_diff: None,
            last_rated: true,
            needs_signin: false,
            scopes_asked: false,
            loading: false,
            error: None,
            angle: String::new(),
            mode: Mode::Normal,
            counted: false,
            solved: 0,
            missed: 0,
            streak: 0,
            rating: None,
            rating_asked: false,
            note: None,
            generation: 0,
            daily: None,
            daily_game: None,
            daily_asked: false,
            shown_mode: Mode::Normal,
            hinted_ids: Default::default(),
            counted_ids: Default::default(),
            tab: Tab::Train,
            picker: false,
            queue: Vec::new(),
            queue_key: Default::default(),
            refilling: false,
            dash_days: 30,
            dash: None,
            dash_for: None,
            dash_loading: false,
            dash_error: None,
            history: Vec::new(),
            hist_asked: false,
            hist_loading: false,
            hist_more: false,
            hist_error: None,
            retry_loading: false,
            retry_note: None,
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn section_label(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(t.into())
}

fn muted_line(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(12.)).text_color(rgb(th().muted)).child(t.into())
}

/// A thin bar filled to `share` (0..1).
fn bar(share: f32, color: u32) -> gpui::Div {
    div()
        .h(u(4.))
        .w_full()
        .rounded(round_r())
        .bg(rgb(th().raised))
        .child(div().h_full().w(gpui::relative(share.clamp(0.0, 1.0))).rounded(round_r()).bg(rgb(color)))
}

impl ChessApp {
    /// Runs blocking network work off the UI thread, then `done` on it.
    pub(super) fn in_background<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |t, cx| {
                done(t, r, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs `f` after `ms` milliseconds, unless another puzzle was opened meanwhile.
    fn puzzle_later(&mut self, ms: u64, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Context<Self>) + 'static) {
        let generation = self.puzzles.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            let _ = this.update(cx, |t, cx| {
                if t.puzzles.generation == generation {
                    f(t, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The Rated switch (on unless turned off).
    fn puzzle_rated(&self) -> bool {
        self.pref("puzzle.rated") != Some("false")
    }

    pub(super) fn open_puzzles(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        self.screen = Screen::Puzzles;
        if self.puzzles.state.is_none() && !self.puzzles.loading {
            self.load_puzzle(false, cx);
        }
        if let (Some(token), false) = (self.token.clone(), self.puzzles.scopes_asked) {
            self.puzzles.scopes_asked = true;
            self.in_account(cx, move || lichess::token_scopes(&token), |t, r, _| {
                if let Ok(scopes) = r {
                    t.puzzles.needs_signin = !scopes.is_some_and(|s| s.iter().any(|x| x == "puzzle:write"));
                }
            });
        }
        if let (Some(token), false) = (self.token.clone(), self.puzzles.rating_asked) {
            self.puzzles.rating_asked = true;
            self.in_account(cx, move || lichess::puzzle_rating(&token), |t, r, _| {
                if let Ok(r) = r {
                    t.puzzles.rating = r;
                }
            });
        }
        cx.notify();
    }

    /// Ask for today's puzzle again when it has not arrived (offline at first).
    pub(super) fn retry_daily(&mut self) {
        if self.puzzles.daily.is_none() {
            self.puzzles.daily_asked = false;
        }
    }

    /// Fetches today's puzzle for the Home screen (once).
    pub(super) fn ensure_daily(&mut self, cx: &mut Context<Self>) {
        if self.puzzles.daily_asked {
            return;
        }
        self.puzzles.daily_asked = true;
        let token = self.token.clone();
        self.in_account(cx, move || li_puzzle::daily(token.as_deref()), |t, r, _| {
            if let Ok((p, g)) = r {
                t.puzzles.daily = Some(p);
                t.puzzles.daily_game = g;
            }
        });
    }

    /// Opens the next puzzle: today's, the next mistake to retry, or the next for the
    /// chosen theme and difficulty (from the prefetched batch when there is one).
    pub(super) fn load_puzzle(&mut self, daily: bool, cx: &mut Context<Self>) {
        self.puzzles.loading = true;
        self.puzzles.error = None;
        self.puzzles.generation += 1;
        self.puzzles.view = None;
        let generation = self.puzzles.generation;
        let token = self.token.clone();
        if daily {
            self.puzzles.mode = Mode::Normal;
            if let Some(p) = self.puzzles.daily.clone() {
                let g = self.puzzles.daily_game.clone();
                self.start_puzzle(p, g, cx);
                return;
            }
            self.in_account(
                cx,
                move || lichess::daily_puzzle(token.as_deref()).map(|p| (p, None)),
                move |t, r, cx| t.puzzle_arrived(generation, r, cx),
            );
            cx.notify();
            return;
        }
        match &mut self.puzzles.mode {
            Mode::Retry { left, .. } => {
                if left.is_empty() {
                    self.puzzles.mode = Mode::Normal;
                    self.puzzles.retry_note = Some("Done: you went through all your missed puzzles.".into());
                } else {
                    let id = left.remove(0);
                    self.fetch_by_id(id, cx);
                    return;
                }
            }
            Mode::Again => self.puzzles.mode = Mode::Normal,
            Mode::Normal => {}
        }
        let angle = self.puzzles.angle.clone();
        let difficulty = self.cfg.look.puzzle_difficulty.clone();
        let key = (angle.clone(), difficulty.clone(), token.is_some());
        if self.puzzles.queue_key != key {
            self.puzzles.queue.clear();
            self.puzzles.queue_key = key;
            self.puzzles.refilling = false;
        }
        if !self.puzzles.queue.is_empty() {
            let (p, g) = self.puzzles.queue.remove(0);
            self.start_puzzle(p, g, cx);
            self.refill_puzzles(cx);
            return;
        }
        // Signed in, Lichess picks puzzles near your puzzle rating that you haven't seen.
        let qkey = self.puzzles.queue_key.clone();
        self.in_account(
            cx,
            move || {
                li_puzzle::batch(&angle, &difficulty, BATCH, token.as_deref())
                    .or_else(|_| lichess::next_puzzle(Some(&angle), Some(&difficulty), token.as_deref()).map(|p| vec![(p, None)]))
            },
            move |t, r, cx| match r {
                _ if t.puzzles.generation != generation => {}
                Ok(mut list) if !list.is_empty() => {
                    let (p, g) = list.remove(0);
                    if t.puzzles.queue_key == qkey {
                        t.puzzles.queue = list;
                    }
                    t.start_puzzle(p, g, cx);
                }
                Ok(_) => t.puzzle_arrived(generation, Err("Lichess has no puzzle like that right now.".into()), cx),
                Err(e) => t.puzzle_arrived(generation, Err(e), cx),
            },
        );
        cx.notify();
    }

    /// Keeps a few puzzles ready for the current theme and difficulty.
    fn refill_puzzles(&mut self, cx: &mut Context<Self>) {
        let pz = &mut self.puzzles;
        if pz.queue.len() >= 2 || pz.refilling || pz.mode != Mode::Normal {
            return;
        }
        pz.refilling = true;
        let key = pz.queue_key.clone();
        let (angle, difficulty) = (key.0.clone(), key.1.clone());
        let token = self.token.clone();
        self.in_account(
            cx,
            move || li_puzzle::batch(&angle, &difficulty, BATCH, token.as_deref()),
            move |t, r, _| {
                let pz = &mut t.puzzles;
                if pz.queue_key != key {
                    return;
                }
                pz.refilling = false;
                if let Ok(list) = r {
                    let current = pz.puzzle.as_ref().map(|p| p.id.clone());
                    for item in list {
                        let id = &item.0.id;
                        if Some(id) != current.as_ref() && !pz.queue.iter().any(|(q, _)| &q.id == id) {
                            pz.queue.push(item);
                        }
                    }
                }
            },
        );
    }

    fn fetch_by_id(&mut self, id: String, cx: &mut Context<Self>) {
        self.puzzles.loading = true;
        self.puzzles.error = None;
        self.puzzles.generation += 1;
        self.puzzles.view = None;
        let generation = self.puzzles.generation;
        let token = self.token.clone();
        self.in_account(cx, move || li_puzzle::by_id(&id, token.as_deref()), move |t, r, cx| t.puzzle_arrived(generation, r, cx));
        cx.notify();
    }

    fn puzzle_arrived(&mut self, generation: u64, r: Result<FullPuzzle, String>, cx: &mut Context<Self>) {
        if self.puzzles.generation != generation {
            return; // A newer request replaced this one.
        }
        match r {
            Ok((p, g)) => self.start_puzzle(p, g, cx),
            Err(e) => {
                self.puzzles.loading = false;
                self.puzzles.error = Some(e);
            }
        }
    }

    fn start_puzzle(&mut self, p: Puzzle, game: Option<GameInfo>, cx: &mut Context<Self>) {
        let pz = &mut self.puzzles;
        pz.loading = false;
        match PuzzleState::new(&p) {
            Ok(st) => {
                pz.generation += 1;
                // Show the position before the opponent's move, then play it in.
                pz.view = Some((st.before.clone(), None));
                pz.state = Some(st);
                pz.shown_mode = pz.mode.clone();
                let hinted = pz.hinted_ids.contains(&p.id);
                let counted = matches!(pz.mode, Mode::Normal) && pz.counted_ids.contains(&p.id);
                pz.puzzle = Some(p);
                pz.game = game;
                pz.feedback = Feedback::Start;
                pz.hint = false;
                pz.hinted = hinted;
                pz.counted = counted;
                pz.note = None;
                self.board.reset();
                self.puzzle_later(550, cx, |t, _| t.puzzles.view = None);
            }
            Err(e) => pz.error = Some(format!("This puzzle could not be set up: {e}")),
        }
        cx.notify();
    }

    pub(super) fn puzzle_board_source(&self) -> Option<(Chess, Color)> {
        let pz = &self.puzzles;
        let st = pz.state.as_ref()?;
        if pz.view.is_some() || st.is_solved() || pz.feedback == Feedback::Shown || pz.loading {
            return None;
        }
        (st.turn() == st.player).then(|| (st.position().clone(), st.player))
    }

    pub(super) fn puzzle_move(&mut self, m: Move, cx: &mut Context<Self>) {
        let Some(st) = self.puzzles.state.as_mut() else { return };
        let mut after = st.position().clone();
        after.play_unchecked(m);
        self.puzzles.hint = false;
        match st.try_move(&m) {
            Outcome::Wrong => {
                self.puzzles.feedback = Feedback::Wrong;
                // As on lichess.org, the first wrong move already counts as a miss.
                self.count_puzzle(cx);
                // Show the move for a moment, then take it back.
                self.puzzles.view = Some((after, Some(m)));
                self.puzzle_later(600, cx, |t, _| t.puzzles.view = None);
            }
            Outcome::Correct { reply } => {
                self.puzzles.feedback = Feedback::Good;
                if reply.is_some() {
                    self.puzzles.view = Some((after, Some(m)));
                    self.puzzle_later(450, cx, |t, _| t.puzzles.view = None);
                }
            }
            Outcome::Solved => {
                self.puzzles.feedback = Feedback::Solved;
                self.count_puzzle(cx);
            }
        }
        cx.notify();
    }

    /// Counts the finished puzzle and, when signed in, tells Lichess.
    fn count_puzzle(&mut self, cx: &mut Context<Self>) {
        let rated_switch = self.puzzle_rated();
        let pz = &mut self.puzzles;
        let (Some(st), Some(p), false) = (pz.state.as_ref(), pz.puzzle.as_ref(), pz.counted) else { return };
        pz.counted = true;
        pz.counted_ids.insert(p.id.clone());
        let win = !st.failed;
        if win {
            pz.solved += 1;
            pz.streak += 1;
        } else {
            pz.missed += 1;
            pz.streak = 0;
        }
        pz.last_diff = None;
        let (angle, rated) = match &pz.shown_mode {
            Mode::Normal => (pz.angle.clone(), rated_switch && !pz.hinted),
            // Played before: Lichess only records the new result, never rates it again.
            Mode::Again => ("mix".to_string(), false),
            Mode::Retry { theme, .. } => (theme.clone(), false),
        };
        pz.last_rated = rated;
        let Some(token) = self.token.clone() else { return };
        let id = p.id.clone();
        self.in_account(
            cx,
            move || lichess::submit_puzzle_result(&token, &angle, &id, win, rated),
            |t, r, _| match r {
                Ok(round) => {
                    if round.rating.is_some() {
                        t.puzzles.rating = round.rating;
                    }
                    t.puzzles.last_diff = round.diff;
                    t.puzzles.note = None;
                    // The history and dashboard are out of date now.
                    t.puzzles.hist_asked = false;
                    if !t.puzzles.dash_loading {
                        t.puzzles.dash_for = None;
                    }
                }
                Err(e) => {
                    t.puzzles.needs_signin |= e.contains("Sign in");
                    t.puzzles.note = Some(e);
                }
            },
        );
    }

    fn puzzle_hint(&mut self, cx: &mut Context<Self>) {
        if self.puzzles.state.is_some() && !self.puzzles.loading {
            // As on lichess.org, a hint makes this puzzle count unrated.
            if let Some(p) = &self.puzzles.puzzle {
                self.puzzles.hinted_ids.insert(p.id.clone());
            }
            self.puzzles.hinted = true;
            self.puzzles.hint = true;
        }
        cx.notify();
    }

    fn show_solution(&mut self, cx: &mut Context<Self>) {
        if self.puzzles.loading || self.puzzles.state.as_ref().is_none_or(|s| s.is_solved()) {
            return;
        }
        self.puzzles.feedback = Feedback::Shown;
        self.puzzles.hint = false;
        self.board.reset();
        self.count_puzzle(cx);
        self.step_solution(cx);
    }

    fn step_solution(&mut self, cx: &mut Context<Self>) {
        let Some(st) = self.puzzles.state.as_mut() else { return };
        if st.apply_next().is_some() && !st.is_solved() {
            self.puzzle_later(650, cx, |t, cx| t.step_solution(cx));
        }
        cx.notify();
    }

    /// Puzzles finished since the app started.
    pub(super) fn puzzles_answered(&self) -> u32 {
        self.puzzles.solved + self.puzzles.missed
    }

    /// What goes wrong most often in your reviewed games, as puzzle themes.
    pub(super) fn my_weak_themes(&self) -> Vec<(&'static str, crate::review::ErrorKind, u32)> {
        let record = &self.insights.record;
        let mut facts = record.of(Source::Lichess, &self.cfg.lichess_username);
        facts.extend(record.of(Source::ChessCom, self.pref("me.chesscom").unwrap_or("")));
        crate::insights::weak_themes(&facts)
    }

    /// Train a theme or opening ("" = mix) from now on.
    pub(super) fn train_angle(&mut self, key: &str, cx: &mut Context<Self>) {
        let pz = &mut self.puzzles;
        pz.angle = if key == "mix" { String::new() } else { key.to_string() };
        pz.mode = Mode::Normal;
        pz.picker = false;
        pz.tab = Tab::Train;
        pz.retry_note = None;
        self.load_puzzle(false, cx);
    }

    fn set_puzzle_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.puzzles.tab = tab;
        match tab {
            Tab::Dashboard => {
                let days = self.puzzles.dash_days;
                if self.puzzles.dash_for != Some(days) {
                    self.load_dashboard(days, cx);
                }
            }
            Tab::History if !self.puzzles.hist_asked => self.load_history(false, cx),
            _ => {}
        }
        cx.notify();
    }

    fn load_dashboard(&mut self, days: u32, cx: &mut Context<Self>) {
        let pz = &mut self.puzzles;
        pz.dash_days = days;
        let Some(token) = self.token.clone() else { return };
        pz.dash_for = Some(days);
        pz.dash_loading = true;
        pz.dash_error = None;
        self.in_account(cx, move || li_puzzle::dashboard(&token, days), move |t, r, _| {
            let pz = &mut t.puzzles;
            if pz.dash_for != Some(days) {
                return;
            }
            pz.dash_loading = false;
            match r {
                Ok(d) => pz.dash = d,
                Err(e) => {
                    pz.dash = None;
                    pz.dash_for = None;
                    pz.dash_error = Some(e);
                }
            }
        });
        cx.notify();
    }

    /// Loads the latest puzzles played; `more` loads the page before the oldest shown.
    fn load_history(&mut self, more: bool, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        let pz = &mut self.puzzles;
        if pz.hist_loading {
            return;
        }
        pz.hist_asked = true;
        pz.hist_loading = true;
        pz.hist_error = None;
        let before = if more { pz.history.last().map(|a| a.date) } else { None };
        self.in_account(cx, move || li_puzzle::activity(&token, HISTORY_PAGE, before), move |t, r, _| {
            let pz = &mut t.puzzles;
            pz.hist_loading = false;
            match r {
                Ok(list) => {
                    pz.hist_more = list.len() >= HISTORY_PAGE;
                    if more {
                        pz.history.extend(list);
                    } else {
                        pz.history = list;
                    }
                }
                Err(e) => pz.hist_error = Some(e),
            }
        });
        cx.notify();
    }

    /// Plays a puzzle from the history again (its result is sent casual).
    fn play_again(&mut self, id: String, cx: &mut Context<Self>) {
        self.puzzles.mode = Mode::Again;
        self.puzzles.tab = Tab::Train;
        self.puzzles.picker = false;
        self.fetch_by_id(id, cx);
    }

    /// Starts "Retry your mistakes" for the last `days` days and a theme ("mix" = all).
    fn start_retry(&mut self, days: u32, theme: String, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        self.puzzles.retry_loading = true;
        self.puzzles.retry_note = None;
        let asked_at = self.puzzles.generation;
        self.in_account(cx, move || li_puzzle::replay(&token, days, &theme), move |t, r, cx| {
            t.puzzles.retry_loading = false;
            // Another puzzle was picked meanwhile: leave it on the board.
            if t.puzzles.generation != asked_at {
                return;
            }
            match r {
                Ok(Some(rp)) => {
                    t.puzzles.mode = Mode::Retry {
                        theme: rp.theme,
                        theme_name: rp.theme_name,
                        days: rp.days,
                        total: rp.remaining.len(),
                        left: rp.remaining,
                    };
                    t.puzzles.tab = Tab::Train;
                    t.puzzles.picker = false;
                    t.load_puzzle(false, cx);
                }
                Ok(None) => t.puzzles.retry_note = Some(format!("No missed puzzles left to retry from the last {days} days.")),
                Err(e) => t.puzzles.retry_note = Some(e),
            }
        });
        cx.notify();
    }

    fn stop_retry(&mut self, cx: &mut Context<Self>) {
        self.puzzles.mode = Mode::Normal;
        self.load_puzzle(false, cx);
    }

    // ----- rendering -------------------------------------------------------------

    pub(super) fn render_puzzles(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let board_area = self.puzzle_board_area(sq, cx);
        let pz = &self.puzzles;
        let tab = pz.tab;
        let mut tabs = seg_box();
        for (t, name, id) in [(Tab::Train, "Train", "pz-tab-train"), (Tab::Dashboard, "Dashboard", "pz-tab-dash"), (Tab::History, "History", "pz-tab-hist")] {
            tabs = tabs.child(seg_button(id.into(), name, tab == t).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_puzzle_tab(t, cx))));
        }
        let body = match tab {
            Tab::Train if self.puzzles.picker => self.theme_picker(cx),
            Tab::Train => self.train_panel(cx),
            Tab::Dashboard => self.dashboard_panel(cx),
            Tab::History => self.history_panel(cx),
        };
        let panel = card()
            .w(u(380.))
            .flex_shrink_0()
            // As tall as the board column (header + board); the panel body scrolls inside.
            .h(u(44. + sq * 8.))
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(div().p(u(16.)).pb(u(12.)).child(tabs))
            .child(
                div()
                    .id("pz-side")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(div().flex_shrink_0().px(u(20.)).pb(u(20.)).pt(u(4.)).flex().flex_col().gap(u(16.)).child(body)),
            );

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .justify_center()
            .gap(u(28.))
            .px(u(24.))
            .pt(u(8.))
            .pb(u(20.))
            .child(board_area)
            .child(panel)
    }

    fn puzzle_board_area(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let skin = crate::skins::current();
        let pz = &self.puzzles;
        let Some(st) = pz.state.as_ref() else {
            let body = if let Some(e) = &pz.error {
                div()
                    .flex()
                    .flex_col()
                    .gap(u(14.))
                    .items_center()
                    .child(div().text_color(rgb(th().loss)).max_w(u(460.)).child(e.clone()))
                    .child(button("retry", "Try again", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.load_puzzle(false, cx))))
            } else {
                div().text_color(rgb(th().muted)).child("Fetching a puzzle from Lichess…")
            };
            return div().flex().flex_col().child(div().h(u(44.))).child(
                div().size(u(sq * 8.)).flex().items_center().justify_center().rounded(rad(10.)).bg(rgb(th().surface)).child(body),
            );
        };
        let flipped = st.player == Color::Black;
        let (pos, last) = match &pz.view {
            Some((pos, m)) => (pos.clone(), *m),
            None if st.step == 0 => (st.position().clone(), Some(st.last_move)),
            None => (st.position().clone(), st.last_played()),
        };
        let mut highlights = Vec::new();
        if let Some(m) = last {
            let wrong = pz.view.is_some() && pz.feedback == Feedback::Wrong;
            if let Some(f) = m.from() {
                highlights.push((f, if wrong { hex_alpha(th().loss, 0.35) } else { skin.last_from_color() }));
            }
            highlights.push((m.to(), if wrong { hex_alpha(th().loss, 0.5) } else { skin.last_color() }));
        }
        if let (true, Some(h)) = (pz.hint, st.hint_square()) {
            highlights.push((h, hex_alpha(th().brass, 0.55)));
        }
        let side = if st.player == Color::White { "White" } else { "Black" };
        let player_dot = if st.player == Color::White { 0xf3eee2 } else { 0x232a3d };
        let board = self.board_el(
            BoardSpec { pos: &pos, flipped, s: sq, highlights, badge_at: None, arrows: Vec::new(), input: Some(BoardKind::Puzzle), coords: None, pieces: None },
            cx,
        );
        let to_move = div()
            .h(u(44.))
            .flex()
            .items_center()
            .gap(u(10.))
            .child(div().size(u(14.)).rounded(round_r()).border(bw()).border_color(rgb(th().line)).bg(rgb(player_dot)))
            .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child(format!("{side} to move")))
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("Find the best move"));
        div().flex().flex_col().child(to_move).child(board)
    }

    fn train_panel(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let pz = &self.puzzles;
        let mut col = div().flex().flex_col().gap(u(16.));

        // What kind of puzzle this is.
        match &pz.mode {
            Mode::Retry { theme_name, days, total, left, .. } => {
                let n = total.saturating_sub(left.len()).max(1);
                col = col.child(
                    div()
                        .p(u(12.))
                        .rounded(rad(10.))
                        .border(bw())
                        .border_color(rgb(th().brass))
                        .flex()
                        .items_center()
                        .gap(u(10.))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(u(2.))
                                .child(div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child("Retrying your mistakes"))
                                .child(muted_line(format!("{n} of {total} · {theme_name} · last {days} days · doesn't change your rating"))),
                        )
                        .child(button("pz-retry-stop", "Stop", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.stop_retry(cx)))),
                );
            }
            Mode::Again => {
                col = col.child(muted_line("Playing a puzzle from your history again. You played it before, so it doesn't change your rating."));
            }
            Mode::Normal => {}
        }
        if let Some(n) = &pz.retry_note {
            col = col.child(div().text_size(u(12.)).text_color(rgb(th().brass)).child(n.clone()));
        }

        let Some(st) = pz.state.as_ref() else {
            col = col.child(match &pz.error {
                Some(e) => div().text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone()),
                None => muted_line("Fetching a puzzle from Lichess…"),
            });
            return col.child(self.train_settings(cx));
        };
        let p = pz.puzzle.as_ref();
        let side = if st.player == Color::White { "White" } else { "Black" };
        let total = st.player_moves_total().max(1);
        let done = st.player_moves_done();
        let progress = div().flex().gap(u(4.)).children((0..total).map(|i| {
            div().flex_1().h(u(6.)).rounded(round_r()).bg(if i < done {
                rgb(if st.failed { th().brass } else { th().win })
            } else {
                rgb(th().raised)
            })
        }));
        let sent_rated = pz.last_rated;
        let (fb_color, fb_title, fb_text) = match pz.feedback {
            Feedback::Start => (th().muted, "Your move", format!("{side} has a strong move here. Drag or click a piece.")),
            Feedback::Good => (th().win, "Good move", "Keep going: find the next one.".into()),
            Feedback::Wrong => (th().loss, "Not that one", "Try another move.".into()),
            Feedback::Solved if st.failed => (th().brass, "Solved", "Done. It counted as a miss at the first wrong move.".into()),
            Feedback::Solved if pz.hinted && pz.mode == Mode::Normal => {
                (th().win, "Solved", "Done. With a hint it doesn't change your rating.".into())
            }
            Feedback::Solved if !sent_rated && pz.mode == Mode::Normal => {
                (th().win, "Solved", "Clean solve. Casual: it doesn't change your rating.".into())
            }
            Feedback::Solved => (th().win, "Solved", "Clean solve.".into()),
            Feedback::Shown => (th().muted, "Solution", "This was the full line. It counts as a miss.".into()),
        };
        let finished = st.is_solved() || pz.feedback == Feedback::Shown;
        let feedback = div()
            .p(u(16.))
            .rounded(rad(12.))
            .bg(hex_alpha(fb_color, 0.12))
            .border(bw())
            .border_color(hex_alpha(fb_color, 0.4))
            .flex()
            .flex_col()
            .gap(u(4.))
            .child(div().text_size(u(17.)).font_weight(FontWeight::BOLD).text_color(rgb(fb_color)).child(fb_title))
            .child(div().text_size(u(13.)).text_color(rgb(th().text)).child(fb_text));
        let next_label = match &pz.mode {
            Mode::Retry { left, .. } if left.is_empty() => "Finish",
            Mode::Retry { .. } => "Next mistake",
            _ => "Next puzzle",
        };
        let actions = if finished {
            div().flex().gap(u(8.)).child(
                button("next", next_label, true).flex_1().h(u(40.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.load_puzzle(false, cx))),
            )
        } else {
            div()
                .flex()
                .gap(u(8.))
                .child(button("hint", "Hint", false).flex_1().h(u(40.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.puzzle_hint(cx))))
                .child(
                    button("solution", "Show solution", false)
                        .flex_1()
                        .h(u(40.))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.show_solution(cx))),
                )
                .child(button("skip", "Skip", false).h(u(40.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.load_puzzle(false, cx))))
        };
        let title = match p {
            Some(p) => format!("Puzzle {} · rated {} · played {} times", p.id, p.rating, p.plays),
            None => "Puzzle".into(),
        };
        let diff_text = pz.last_diff.filter(|_| pz.counted).map(|d| {
            let (c, t) = match d {
                d if d > 0 => (th().win, format!("+{d} puzzle rating")),
                d if d < 0 => (th().loss, format!("−{} puzzle rating", -d)),
                _ => (th().muted, "Rating unchanged".to_string()),
            };
            div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(c)).child(t)
        });
        col = col.child(muted_line(title)).child(progress).child(feedback).child(actions).children(diff_text);

        // After solving: the puzzle's themes and the game it comes from.
        if finished {
            if let Some(p) = p {
                let mut themes = div().flex().flex_wrap().gap(u(6.));
                for th_key in &p.themes {
                    let key = th_key.clone();
                    themes = themes.child(
                        chip(SharedString::from(format!("pz-th-{key}")), li_puzzle::angle_name(&key), false)
                            .h(u(28.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.train_angle(&key, cx))),
                    );
                }
                let mut about = div()
                    .p(u(14.))
                    .rounded(rad(10.))
                    .bg(rgb(th().raised))
                    .flex()
                    .flex_col()
                    .gap(u(8.))
                    .child(section_label("Puzzle themes (click one to train it)"))
                    .child(themes);
                if let Some(g) = &pz.game {
                    let players = match (&g.white, &g.black) {
                        (Some(w), Some(b)) => format!("From a game between {} and {}", w.label(), b.label()),
                        _ => "From a game on Lichess".to_string(),
                    };
                    let url = format!(
                        "https://lichess.org/{}/{}#{}",
                        g.id,
                        if st.player == Color::White { "white" } else { "black" },
                        p.initial_ply + 1
                    );
                    about = about
                        .child(div().text_size(u(13.)).child(players))
                        .child(muted_line(g.kind()))
                        .child(
                            button("pz-game", "Open the game on Lichess", false)
                                .h(u(30.))
                                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url))),
                        );
                }
                col = col.child(about);
            }
        }
        col.child(self.train_settings(cx))
    }

    /// Rated switch, difficulty, themes, stats and account notes.
    fn train_settings(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let rated = self.puzzle_rated();
        let pz = &self.puzzles;
        let signed_in = self.token.is_some();
        let rated_row = div()
            .flex()
            .items_center()
            .gap(u(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child("Rated"))
                    .child(muted_line(if !signed_in {
                        "Sign in under Accounts to count solves and keep a history."
                    } else if rated {
                        "Puzzles change your Lichess puzzle rating."
                    } else {
                        "Casual: puzzles don't change your rating."
                    })),
            )
            .child(switch("pz-rated", rated).flex_shrink_0().on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.set_pref("puzzle.rated", if rated { "false" } else { "true" });
                cx.notify();
            })));

        let mut diffs = div().flex().gap(u(4.));
        for (key, name) in DIFFICULTIES {
            let on = self.cfg.look.puzzle_difficulty == key;
            diffs = diffs.child(chip(SharedString::from(format!("diff-{key}")), name, on).flex_1().px(u(2.)).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    t.cfg.look.puzzle_difficulty = key.to_string();
                    storage::save_config(&t.cfg);
                    t.puzzles.mode = Mode::Normal;
                    t.load_puzzle(false, cx);
                },
            )));
        }

        // Themes picked from what goes wrong in your own games.
        let mine = self.my_weak_themes();
        let (mode_normal, angle) = (self.puzzles.mode == Mode::Normal, self.puzzles.angle.clone());
        let weak = (!mine.is_empty()).then(|| {
            let chips = mine.iter().map(|&(theme, _, n)| {
                let label = format!("{} · {n}×", li_puzzle::angle_name(theme));
                chip(SharedString::from(format!("weak-{theme}")), label, mode_normal && angle == theme)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.train_angle(theme, cx)))
            });
            div()
                .flex()
                .flex_col()
                .gap(u(8.))
                .child(section_label("Your weak spots"))
                .child(div().flex().flex_wrap().gap(u(6.)).children(chips))
                .child(muted_line(format!("Most often in your reviewed games: {}.", mine[0].1.label().to_lowercase())))
        });
        let mut themes = div().flex().flex_wrap().gap(u(6.));
        let normal = pz.mode == Mode::Normal;
        for (key, name) in THEMES {
            let on = normal && pz.angle == key;
            themes = themes.child(
                chip(SharedString::from(format!("theme-{key}")), name, on)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.train_angle(key, cx))),
            );
        }
        // A theme picked from the full list shows as a chip too.
        if !THEMES.iter().any(|(k, _)| *k == pz.angle) {
            let key = pz.angle.clone();
            themes = themes.child(
                chip("theme-other", li_puzzle::angle_name(&key), normal)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.train_angle(&key, cx))),
            );
        }
        themes = themes.child(chip("theme-more", "More themes", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.puzzles.picker = true;
            cx.notify();
        })));

        let stat = |n: String, l: &'static str| {
            div()
                .flex_1()
                .min_w_0()
                .px(u(10.))
                .py(u(12.))
                .rounded(rad(10.))
                .bg(rgb(th().raised))
                .flex()
                .flex_col()
                .gap(u(2.))
                .child(div().font_family(title_font()).text_size(u(22.)).font_weight(FontWeight::BOLD).child(n))
                .child(div().text_size(u(11.)).text_color(rgb(th().muted)).child(l))
        };
        let stats = div()
            .flex()
            .gap(u(8.))
            .child(stat(pz.solved.to_string(), "Solved today"))
            .child(stat(pz.streak.to_string(), "Streak"))
            .child(stat(pz.rating.map(|r| r.to_string()).unwrap_or_else(|| "–".into()), "Puzzle rating"));
        let account_note = if !signed_in {
            None
        } else if pz.needs_signin {
            None
        } else {
            pz.note.clone()
        };
        // An older sign-in lacks the puzzle permission: offer to sign in again right here.
        let signin_banner = (signed_in && pz.needs_signin).then(|| {
            let waiting = self.signing_in.is_some();
            div()
                .p(u(12.))
                .rounded(rad(10.))
                .border(bw())
                .border_color(rgb(th().brass))
                .flex()
                .flex_col()
                .gap(u(8.))
                .child(div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child("Puzzles don't count on Lichess yet"))
                .child(muted_line(
                    "Your sign-in is from before puzzles were added. Sign in again so solved puzzles change your Lichess puzzle rating.",
                ))
                .child(
                    button("puzzle-signin", if waiting { "Waiting for lichess.org…" } else { "Sign in again" }, true)
                        .h(u(34.))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            let me = Some(t.cfg.lichess_username.clone()).filter(|_| t.token.is_some());
                            t.start_sign_in(me, cx)
                        })),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(rated_row)
            .child(div().flex().flex_col().gap(u(8.)).child(section_label("Difficulty")).child(diffs))
            .children(weak)
            .child(div().flex().flex_col().gap(u(8.)).child(section_label("Themes")).child(themes))
            .child(stats)
            .children(signin_banner)
            .children(account_note.map(muted_line))
            .children(pz.loading.then(|| div().text_size(u(12.)).text_color(rgb(th().brass)).child("Loading the next puzzle…")))
            .children(pz.error.clone().filter(|_| pz.state.is_some()).map(|e| div().text_size(u(12.)).text_color(rgb(th().loss)).child(e)))
    }

    /// Every theme and opening, grouped as on lichess.org/training/themes.
    fn theme_picker(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let current = if self.puzzles.angle.is_empty() { "mix".to_string() } else { self.puzzles.angle.clone() };
        let mut col = div().flex().flex_col().gap(u(16.)).child(
            div()
                .flex()
                .items_center()
                .gap(u(10.))
                .child(div().flex_1().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child("Choose a theme"))
                .child(button("pz-picker-close", "Close", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.puzzles.picker = false;
                    cx.notify();
                }))),
        );
        let group = |id: String, label: &str, items: Vec<(String, String)>, cx: &mut Context<Self>| {
            let mut chips = div().flex().flex_wrap().gap(u(6.));
            for (key, name) in items {
                let on = key == current;
                let k = key.clone();
                chips = chips.child(
                    chip(SharedString::from(format!("{id}-{key}")), name, on)
                        .h(u(28.))
                        .px(u(10.))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.train_angle(&k, cx))),
                );
            }
            div().flex().flex_col().gap(u(8.)).child(section_label(label.to_string())).child(chips)
        };
        for (gi, (label, themes)) in li_puzzle::THEME_GROUPS.iter().enumerate() {
            let items = themes.iter().map(|(k, n)| (k.to_string(), n.to_string())).collect();
            col = col.child(group(format!("pk{gi}"), label, items, cx));
        }
        let openings = li_puzzle::OPENINGS.iter().map(|k| (k.to_string(), li_puzzle::angle_name(k))).collect();
        col.child(group("pko".into(), "Openings", openings, cx))
    }

    fn dashboard_panel(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let pz = &self.puzzles;
        let mut col = div().flex().flex_col().gap(u(16.));
        if self.token.is_none() {
            return col.child(muted_line(
                "Sign in to Lichess (Accounts) to see your puzzle dashboard: your performance and the themes to work on.",
            ));
        }
        if !self.has_scope("puzzle:read") {
            return col.child(muted_line("Your Lichess sign-in can't read puzzle activity. Sign in again (Accounts) to see your dashboard."));
        }
        let mut days = seg_box();
        for d in DAYS {
            days = days.child(
                seg_button(SharedString::from(format!("pz-days-{d}")), match d {
                    7 => "7 days",
                    30 => "30 days",
                    _ => "90 days",
                }, pz.dash_days == d)
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.load_dashboard(d, cx))),
            );
        }
        col = col.child(days);
        if pz.dash_loading {
            return col.child(muted_line("Loading your dashboard from Lichess…"));
        }
        if let Some(e) = &pz.dash_error {
            let d = pz.dash_days;
            return col.child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone())).child(
                button("pz-dash-retry", "Try again", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.load_dashboard(d, cx))),
            );
        }
        let Some(dash) = pz.dash.clone() else {
            return col.child(muted_line(format!(
                "No puzzles played in the last {} days. Solve a few in Train and your results show up here.",
                pz.dash_days
            )));
        };
        let g = dash.global;
        let stat = |n: String, l: &'static str| {
            div()
                .flex_1()
                .min_w_0()
                .px(u(10.))
                .py(u(12.))
                .rounded(rad(10.))
                .bg(rgb(th().raised))
                .flex()
                .flex_col()
                .gap(u(2.))
                .child(div().font_family(title_font()).text_size(u(22.)).font_weight(FontWeight::BOLD).child(n))
                .child(div().text_size(u(11.)).text_color(rgb(th().muted)).child(l))
        };
        col = col
            .child(
                div()
                    .flex()
                    .gap(u(8.))
                    .child(stat(g.nb.to_string(), "Puzzles"))
                    .child(stat(format!("{}%", g.win_percent()), "Solved first try"))
                    .child(stat(g.performance.to_string(), "Performance")),
            )
            .child(muted_line(format!(
                "Average puzzle rating {} · {} missed, {} of them solved later.",
                g.rating_avg,
                g.failed(),
                g.replay_wins
            )));
        let unfixed = g.unfixed();
        if unfixed > 0 {
            let d = dash.days.max(1);
            col = col.child(
                button(
                    "pz-retry-all",
                    if pz.retry_loading { "Finding your mistakes…".to_string() } else { format!("Retry your mistakes ({unfixed})") },
                    true,
                )
                .h(u(38.))
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.start_retry(d, "mix".into(), cx))),
            );
        }
        if let Some(n) = &pz.retry_note {
            col = col.child(div().text_size(u(12.)).text_color(rgb(th().brass)).child(n.clone()));
        }
        let weak: Vec<ThemeResults> = dash.weak().into_iter().cloned().collect();
        let strong: Vec<ThemeResults> = dash.strong().into_iter().cloned().collect();
        let section = |title: &str, sub: &str, rows: Vec<gpui::AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(u(8.))
                .child(div().font_family(title_font()).text_size(u(18.)).font_weight(FontWeight::BOLD).child(title.to_string()))
                .child(muted_line(sub.to_string()))
                .children(rows)
        };
        let days = dash.days.max(1);
        let weak_rows = weak.iter().map(|t| self.theme_row("w", t, days, true, cx).into_any_element()).collect::<Vec<_>>();
        let strong_rows = strong.iter().map(|t| self.theme_row("s", t, days, false, cx).into_any_element()).collect::<Vec<_>>();
        let all_rows = dash.themes.iter().map(|t| self.theme_row("a", t, days, false, cx).into_any_element()).collect::<Vec<_>>();
        if weak_rows.is_empty() && strong_rows.is_empty() {
            col = col.child(muted_line("Play more puzzles to see your strengths and the themes to improve."));
        }
        if !weak_rows.is_empty() {
            col = col.child(section("Improvement areas", "Train these to improve your puzzle rating.", weak_rows));
        }
        if !strong_rows.is_empty() {
            col = col.child(section("Strengths", "You perform best in these themes.", strong_rows));
        }
        col.child(section("All themes", "Most played first.", all_rows))
    }

    /// One theme of the dashboard: results and "Train" (plus "Retry" for weak themes).
    fn theme_row(&mut self, prefix: &str, t: &ThemeResults, days: u32, retry: bool, cx: &mut Context<Self>) -> gpui::Div {
        let r = t.results;
        let key = t.key.clone();
        let mut buttons = div().flex().gap(u(6.)).child(
            button(SharedString::from(format!("pz-{prefix}-train-{key}")), "Train", false)
                .h(u(28.))
                .on_click(cx.listener({
                    let key = key.clone();
                    move |this, _: &ClickEvent, _, cx| this.train_angle(&key, cx)
                })),
        );
        if retry && r.unfixed() > 0 {
            let k = key.clone();
            buttons = buttons.child(
                button(SharedString::from(format!("pz-{prefix}-retry-{key}")), "Retry", false)
                    .h(u(28.))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.start_retry(days, k.clone(), cx))),
            );
        }
        let color = if r.win_percent() >= 50 { th().win } else { th().brass };
        div()
            .p(u(12.))
            .rounded(rad(10.))
            .bg(rgb(th().raised))
            .flex()
            .flex_col()
            .gap(u(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .child(div().flex_1().min_w_0().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(t.name.clone()))
                    .child(buttons),
            )
            .child(bar(r.win_percent() as f32 / 100.0, color))
            .child(muted_line(format!("{}% solved · {} puzzles · performance {}", r.win_percent(), r.nb, r.performance)))
    }

    fn history_panel(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let pz = &self.puzzles;
        let mut col = div().flex().flex_col().gap(u(10.));
        if self.token.is_none() {
            return col.child(muted_line("Sign in to Lichess (Accounts) to see the puzzles you played and play them again."));
        }
        if !self.has_scope("puzzle:read") {
            return col.child(muted_line("Your Lichess sign-in can't read puzzle activity. Sign in again (Accounts) to see your history."));
        }
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap(u(8.))
                .child(div().flex_1().min_w_0().child(muted_line("Click a puzzle to play it again. Replays don't change your rating.")))
                .child(button("pz-hist-refresh", "Refresh", false).flex_shrink_0().h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.load_history(false, cx)))),
        );
        col = col.child(
            button("pz-hist-retry", if pz.retry_loading { "Finding your mistakes…" } else { "Retry your mistakes (last 30 days)" }, false)
                .h(u(34.))
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.start_retry(30, "mix".into(), cx))),
        );
        if let Some(n) = &pz.retry_note {
            col = col.child(div().text_size(u(12.)).text_color(rgb(th().brass)).child(n.clone()));
        }
        if let Some(e) = &pz.hist_error {
            col = col.child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone()));
        }
        if pz.history.is_empty() {
            return col.child(muted_line(if pz.hist_loading {
                "Loading your puzzle history from Lichess…"
            } else {
                "No puzzles played yet. Solve some in Train and they show up here."
            }));
        }
        let skin = crate::skins::current();
        let now = now_ms();
        for (i, a) in pz.history.iter().enumerate() {
            let pos: Option<Chess> = a
                .fen
                .as_deref()
                .and_then(|f| f.parse::<Fen>().ok())
                .and_then(|f| f.into_position(shakmaty::CastlingMode::Standard).ok());
            let thumb = match &pos {
                Some(p) => mini_board(&skin, p, p.turn() == Color::Black, 56.),
                None => div().size(u(56.)).flex_shrink_0().rounded(rad(6.)).bg(rgb(th().raised)),
            };
            let themes = a.themes.iter().take(3).map(|k| li_puzzle::angle_name(k)).collect::<Vec<_>>().join(", ");
            let id = a.id.clone();
            col = col.child(
                div()
                    .id(SharedString::from(format!("pz-hist-{i}")))
                    .p(u(8.))
                    .rounded(rad(10.))
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(th().raised)))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.play_again(id.clone(), cx)))
                    .child(thumb)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(u(2.))
                            .child(
                                div()
                                    .flex()
                                    .gap(u(8.))
                                    .child(
                                        div()
                                            .text_size(u(14.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(if a.win { th().win } else { th().loss }))
                                            .child(if a.win { "Solved" } else { "Missed" }),
                                    )
                                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("rated {}", a.rating))),
                            )
                            .child(muted_line(themes))
                            .child(div().text_size(u(11.)).text_color(rgb(th().faint)).child(li_puzzle::when(a.date, now))),
                    ),
            );
        }
        if pz.hist_loading {
            col = col.child(muted_line("Loading…"));
        } else if pz.hist_more {
            col = col.child(button("pz-hist-more", "Show older puzzles", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.load_history(true, cx))));
        }
        col
    }

    /// Small card for the Home screen.
    pub(super) fn daily_card(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        self.ensure_daily(cx);
        let skin = crate::skins::current();
        let body = match self.puzzles.daily.as_ref().and_then(|p| PuzzleState::new(p).ok().map(|s| (p, s))) {
            Some((p, st)) => {
                let side = if st.player == Color::White { "White" } else { "Black" };
                div()
                    .flex()
                    .gap(u(16.))
                    .child(mini_board(&skin, &st.start, st.player == Color::Black, 150.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(u(6.))
                            .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child("Daily puzzle"))
                            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("{side} to move · rated {}", p.rating)))
                            .child(div().flex_1())
                            .child(button("daily", "Solve it", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                                t.open_puzzles(cx);
                                t.puzzles.tab = Tab::Train;
                                t.load_puzzle(true, cx);
                            }))),
                    )
            }
            None => div()
                .flex()
                .flex_col()
                .gap(u(6.))
                .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child("Daily puzzle"))
                .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("Fetching today's puzzle from Lichess…")),
        };
        card().p(u(18.)).child(body)
    }
}
