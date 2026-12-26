//! Stockfish for the training screens, and what happens around a review: reviewing many games in
//! the background, collecting mistakes and statistics, and the notes on the review screen.

use super::*;
use crate::engine::{Engine, EngineLine};
use crate::insights::Facts;
use crate::repertoire::Departure;
use std::collections::VecDeque;
use std::sync::mpsc;

type Job = Box<dyn FnOnce(&mut Option<Engine>) + Send>;

/// One Stockfish on its own thread, started on first use.
#[derive(Default)]
pub(super) struct Desk {
    tx: Option<mpsc::Sender<Job>>,
}

impl Desk {
    fn send(&mut self, job: Job) {
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            std::thread::spawn(move || {
                let mut engine = None;
                while let Ok(job) = rx.recv() {
                    job(&mut engine);
                }
            });
            tx
        });
        if tx.send(job).is_err() {
            self.tx = None;
        }
    }
}

/// Games being reviewed one after another while the app is used.
pub(super) struct Batch {
    left: VecDeque<(Game, String)>,
    /// New games picked up by themselves, not asked for.
    pub(super) auto: bool,
    pub(super) total: usize,
    pub(super) done: usize,
    pub(super) failed: usize,
    /// Waiting because a live game or another review needs the computer.
    pub(super) paused: bool,
    /// The game being reviewed.
    now_game: Option<(Game, String)>,
}

enum Next {
    Finished,
    Wait,
    Run(Box<(Game, String, review::ParsedGame, Vec<engine::Job>)>),
}

fn jobs_for(parsed: &review::ParsedGame) -> Vec<engine::Job> {
    parsed
        .positions
        .iter()
        .map(|p| engine::Job {
            fen: review::fen_of(p),
            white_to_move: p.turn() == Color::White,
            game_over: review::terminal_eval(p).is_some(),
        })
        .collect()
}

impl ChessApp {
    /// Runs `work` with Stockfish off the UI thread, then `done` on it.
    pub(super) fn ask_engine<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Engine) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, String>, &mut Context<Self>) + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.desk.send(Box::new(move |slot| {
            if slot.is_none() {
                match Engine::start(1, 32) {
                    Ok(e) => *slot = Some(e),
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                }
            }
            let r = slot.as_mut().map(work).unwrap_or(Err("Stockfish did not start.".into()));
            if r.is_err() {
                *slot = None;
            }
            let _ = tx.send(r);
        }));
        cx.spawn(async move |this, cx| {
            let r = loop {
                match rx.try_recv() {
                    Ok(r) => break r,
                    Err(mpsc::TryRecvError::Disconnected) => break Err("Stockfish stopped.".to_string()),
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                cx.background_executor().timer(Duration::from_millis(40)).await;
            };
            let _ = this.update(cx, |t, cx| {
                done(t, r, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Analysis of one position; see `ask_engine`.
    pub(super) fn ask_lines(
        &mut self,
        pos: &Chess,
        depth: u32,
        ms: u32,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<Vec<EngineLine>, String>, &mut Context<Self>) + 'static,
    ) {
        let (fen, white) = (review::fen_of(pos), pos.turn() == Color::White);
        self.ask_engine(cx, move |e| e.analyse(&fen, white, depth, ms), done);
    }

    // ----- whose games count ----------------------------------------------------

    /// Whether this player is the user: a connected Lichess account, the chess.com name marked
    /// "This is me", or a game played here.
    pub(super) fn is_me(&self, source: Source, user: &str) -> bool {
        match source {
            Source::Lichess => self.cfg.is_connected(user),
            Source::ChessCom => self.pref("me.chesscom").is_some_and(|m| !m.is_empty() && m.eq_ignore_ascii_case(user)),
            Source::Local => true,
            Source::File => [Source::Lichess, Source::ChessCom].into_iter().any(|s| self.is_me(s, user)),
        }
    }

    /// Collects the user's mistakes and statistics from a review. Returns how many mistakes were new.
    pub(super) fn learn_from(&mut self, game: &Game, user: &str, rv: &GameReview) -> usize {
        if !self.is_me(game.source, user) {
            return 0;
        }
        self.drills_learn(game, user, rv);
        self.library_add(std::slice::from_ref(game), user);
        let me = if game.user_is_white(user) { Color::White } else { Color::Black };
        let added = self.training.deck.add_game(game, me, rv, storage::now());
        if added > 0 {
            self.training.deck.save();
        }
        // Games against Stockfish would blur the picture of how you play against people, a file can
        // hold anything, and a game without a move of yours says nothing about you.
        if !matches!(game.source, Source::Local | Source::File) && rv.moves.iter().any(|m| m.color == me) {
            self.insights.record.insert(Facts::new(game, user, rv));
            self.insights.record.save();
        }
        added
    }

    // ----- many games in the background --------------------------------------------

    /// Reviews these games one after another. It pauses during live games: Lichess forbids an
    /// engine while you play, and the clock matters more. `auto`: nobody asked for these.
    pub(super) fn batch_start(&mut self, mut games: Vec<(Game, String)>, auto: bool, cx: &mut Context<Self>) {
        if let Some(b) = self.batch.as_mut() {
            games.retain(|(g, _)| b.now_game.as_ref().is_none_or(|(n, _)| n.id != g.id) && !b.left.iter().any(|(q, _)| q.id == g.id));
            b.total += games.len();
            b.left.extend(games);
            b.auto &= auto;
            cx.notify();
            return;
        }
        if games.is_empty() {
            return;
        }
        self.batch =
            Some(Batch { total: games.len(), left: games.into(), auto, now_game: None, done: 0, failed: 0, paused: false });
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(next) = this.update(cx, |t, cx| t.batch_next(cx)) else { return };
                let (game, user, parsed, jobs) = match next {
                    Next::Finished => return,
                    Next::Wait => {
                        cx.background_executor().timer(Duration::from_millis(300)).await;
                        continue;
                    }
                    Next::Run(b) => *b,
                };
                // Reviews nobody waits for leave half of the computer free.
                let gentle = this.update(cx, |t, _| t.batch.as_ref().is_some_and(|b| b.auto)).unwrap_or(false);
                let cancel = Arc::new(AtomicBool::new(false));
                let (tx, rx) = mpsc::channel();
                let c = cancel.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(engine::analyse_game(jobs, Arc::new(AtomicUsize::new(0)), c, gentle));
                });
                let result = loop {
                    match rx.try_recv() {
                        Ok(r) => break r,
                        Err(mpsc::TryRecvError::Disconnected) => break Err("Stockfish stopped.".to_string()),
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    match this.update(cx, |t, _| t.batch.is_none() || t.batch_blocked()) {
                        Ok(false) => {}
                        _ => cancel.store(true, Ordering::Relaxed),
                    }
                };
                let _ = this.update(cx, |t, cx| t.batch_result(game, user, parsed, result, cx));
            }
        })
        .detach();
    }

    pub(super) fn batch_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = self.batch.take().filter(|b| b.auto) {
            self.auto_skip(b.now_game.into_iter().chain(b.left));
        }
        cx.notify();
    }

    fn batch_blocked(&self) -> bool {
        self.play.in_running_game() || matches!(self.screen, Screen::Analyzing { .. })
    }

    fn batch_next(&mut self, cx: &mut Context<Self>) -> Next {
        let blocked = self.batch_blocked();
        let Some(b) = self.batch.as_mut() else { return Next::Finished };
        if b.paused != blocked {
            b.paused = blocked;
            cx.notify();
        }
        if blocked {
            return Next::Wait;
        }
        let Some((game, user)) = b.left.pop_front() else {
            if b.failed > 0 && !b.auto {
                self.insights.note = Some(format!("{} of {} games could not be reviewed.", b.failed, b.total));
            }
            self.batch = None;
            cx.notify();
            return Next::Finished;
        };
        let parsed = match review::parse_pgn(&game.pgn) {
            Ok(p) => p,
            Err(_) => {
                b.failed += 1;
                self.auto_failed(game.id);
                return Next::Wait;
            }
        };
        if let Some(lines) = storage::load_analysis(&game.id(), parsed.positions.len()) {
            b.done += 1;
            self.learn_from(&game, &user, &review::build_review(parsed, &lines));
            cx.notify();
            return Next::Wait;
        }
        b.now_game = Some((game.clone(), user.clone()));
        let jobs = jobs_for(&parsed);
        Next::Run(Box::new((game, user, parsed, jobs)))
    }

    fn batch_result(
        &mut self,
        game: Game,
        user: String,
        parsed: review::ParsedGame,
        result: Result<Vec<Vec<EngineLine>>, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(lines) => {
                storage::save_analysis(&game.id(), &lines);
                let rv = review::build_review(parsed, &lines);
                let mistakes = self.learn_from(&game, &user, &rv);
                let auto = self.batch.as_ref().is_some_and(|b| b.auto);
                if let Some(b) = self.batch.as_mut() {
                    b.done += 1;
                    b.now_game = None;
                }
                if auto {
                    self.auto_reviewed(game, user, &rv, mistakes);
                }
            }
            // Interrupted: this game is tried again.
            Err(e) if e == "cancelled" => {
                if let Some(b) = self.batch.as_mut() {
                    b.now_game = None;
                    b.left.push_front((game, user));
                }
            }
            Err(e) => {
                self.auto_failed(game.id);
                if let Some(b) = self.batch.as_mut() {
                    b.failed += 1;
                    b.now_game = None;
                    if !b.auto {
                        self.insights.note = Some(e);
                    }
                }
            }
        }
        cx.notify();
    }

    // ----- on the review screen --------------------------------------------------------

    /// Where a game of yours left your saved openings.
    pub(super) fn openings_note(&self, game: &Game, user: &str, rv: &GameReview) -> Option<(String, usize)> {
        if !self.is_me(game.source, user) {
            return None;
        }
        let me = if game.user_is_white(user) { Color::White } else { Color::Black };
        let moves: Vec<shakmaty::Move> = rv.moves.iter().map(|m| m.mv).collect();
        let name = |ply: usize| {
            let m = &rv.moves[ply];
            format!("{}{}{}", ply / 2 + 1, if m.color == Color::White { "." } else { "..." }, m.san)
        };
        match self.openings.book.compare(me, &rv.positions, &moves)? {
            Departure::You { ply, saved } => {
                Some((format!("You left your openings with {}. You saved {}.", name(ply), saved.join(" or ")), ply + 1))
            }
            Departure::Opponent { ply } => {
                Some((format!("Your openings have no answer to {} yet.", name(ply)), ply + 1))
            }
            Departure::End { ply: 0 } => None,
            Departure::End { ply } => {
                Some((format!("You followed your openings to the end of the line, {}.", name(ply - 1)), ply))
            }
        }
    }

    /// Lines under the accuracy table: time use, openings, and mistakes added to the training.
    pub(super) fn review_notes(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let r = self.review.as_ref()?;
        if !self.is_me(r.game.source, &r.user) {
            return None;
        }
        let me = if r.game.user_is_white(&r.user) { Color::White } else { Color::Black };
        let line = |label: &'static str, text: String| {
            div()
                .flex()
                .items_center()
                .gap(u(10.))
                .child(div().w(u(66.)).flex_shrink_0().text_size(u(12.)).text_color(rgb(th().muted)).child(label))
                .child(div().flex_1().min_w_0().text_size(u(13.)).line_height(u(18.)).child(text))
        };
        let mut rows = Vec::new();
        if let Some(t) = r.review.time_note(me) {
            rows.push(line("Time", t));
        }
        if let Some((text, pos)) = r.openings.clone() {
            rows.push(line("Openings", text).child(
                button("note-opening", "Show", false).h(u(26.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.goto(pos, cx))),
            ));
        }
        if r.added > 0 {
            let n = r.added;
            rows.push(
                line("Training", format!("{n} new {} to practise.", if n == 1 { "mistake" } else { "mistakes" })).child(
                    button("note-train", "Practise", false).h(u(26.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.open_training(cx);
                        t.start_due(cx);
                    })),
                ),
            );
        }
        (!rows.is_empty()).then(|| {
            div().flex().flex_col().gap(u(6.)).pt(u(8.)).border_t_1().border_color(rgb(th().line)).children(rows)
        })
    }

    pub(super) fn play_on_from_review(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.review.as_ref() else { return };
        let mut pos = self.retry_position().unwrap_or_else(|| r.review.positions[r.cur].clone());
        if let Some(k) = r.line_step {
            pos = r.review.positions[r.cur - 1].clone();
            for m in r.review.moves[r.cur - 1].best_line.iter().take(k) {
                pos.play_unchecked(*m);
            }
        }
        let white = !r.flipped;
        self.offline_from(pos, white, cx);
    }

    /// Bars for how long each move took: the player at the bottom of the board upwards, the other downwards.
    pub(super) fn render_time_strip(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let r = self.review.as_ref()?;
        let me = if r.flipped { Color::Black } else { Color::White };
        let bars: Vec<(bool, f32, u32)> = r
            .review
            .moves
            .iter()
            .map(|m| {
                let color = if m.class.is_serious() { m.class.color() } else { th().muted };
                (m.color == me, m.think_ms.unwrap_or(0) as f32, color)
            })
            .collect();
        let max = bars.iter().map(|b| b.1).fold(0.0, f32::max);
        if max <= 0.0 {
            return None;
        }
        let (cur, n) = (r.cur, r.review.positions.len());
        let bounds = r.graph_bounds.clone();
        let caption = match cur.checked_sub(1).and_then(|i| r.review.moves.get(i)) {
            Some(m) => match (m.think_ms, m.clock_ms) {
                (Some(t), Some(c)) => format!("took {} · {} left", review::seconds(t), review::seconds(c)),
                (None, Some(c)) => format!("{} left", review::seconds(c)),
                _ => "time not known".into(),
            },
            None => format!("longest think {}", review::seconds(max as u64)),
        };
        let strip = div()
            .id("time-strip")
            .h(u(40.))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |t, ev: &MouseDownEvent, _, cx| {
                    // Same width as the graph above, so its bounds tell where the click was.
                    if let Some(b) = bounds.get() {
                        let share = f32::from(ev.position.x - b.origin.x) / f32::from(b.size.width);
                        t.goto((share * (n - 1) as f32).round().max(0.0) as usize, cx);
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                        let step = w / (n - 1).max(1) as f32;
                        let bar_w = (step * 0.7).clamp(1.0, 8.0);
                        let half = h / 2.0 - 1.0;
                        let mut rect = |x: f32, y: f32, w: f32, h: f32, c: Hsla| {
                            window.paint_quad(fill(Bounds::new(point(b.origin.x + px(x), b.origin.y + px(y)), size(px(w), px(h))), c));
                        };
                        rect(0.0, h / 2.0 - 0.5, w, 1.0, hex_alpha(th().line, 1.0));
                        for (i, (mine, t, c)) in bars.iter().enumerate() {
                            if *t <= 0.0 {
                                continue;
                            }
                            // Square root: one long think must not flatten all the others.
                            let len = ((t / max).sqrt() * half).max(1.5);
                            let x = ((i + 1) as f32 * step - bar_w / 2.0).clamp(0.0, w - bar_w);
                            let y = if *mine { h / 2.0 - len } else { h / 2.0 };
                            let on = i + 1 == cur;
                            rect(x, y, bar_w, len, if on { hex_alpha(th().brass, 1.0) } else { hex_alpha(*c, 0.9) });
                        }
                    },
                )
                .size_full(),
            );
        Some(
            div().flex().flex_col().gap(u(2.)).child(strip).child(
                div()
                    .flex()
                    .justify_between()
                    .px(u(4.))
                    .text_size(u(11.))
                    .text_color(rgb(th().muted))
                    .gap(u(8.))
                    .child(div().flex_1().min_w_0().truncate().child("Thinking time, yours on top"))
                    .child(div().flex_shrink_0().child(caption)),
            ),
        )
    }
}
