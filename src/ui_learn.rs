//! The Learn section: a coordinate trainer, board-vision drills, basic checkmates and
//! endgames played against Stockfish, and tactic motifs that lead into Lichess puzzles.
//! Content and rules live in `crate::learn`.

use super::board_view::mini_board;
use super::shell::{seg_box, seg_button, switch};
use super::*;
use crate::engine::{Engine, EngineLine};
use crate::learn::{self, Area, Goal, Lesson, Module, Outcome, Rng};
use shakmaty::uci::UciMove;
use shakmaty::{Board, Move, Piece};
use std::sync::mpsc;
use std::time::Instant;

/// Seconds in a timed round.
const ROUND_SECS: f32 = 30.0;
/// How long a right/wrong flash stays on a square.
const FLASH: Duration = Duration::from_millis(450);
/// Recent scores kept for the average.
const RECENT: usize = 10;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page {
    Home,
    Coords,
    Colours,
    Knight,
    Lessons(Module),
    Lesson,
    Tactics,
    Openings,
    Opening,
}

#[derive(Clone, Copy, PartialEq)]
enum CoordMode {
    /// A square name is shown: click it.
    Find,
    /// A square is highlighted: say its name.
    Name,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    White,
    Black,
    Random,
}

impl Side {
    fn key(self) -> &'static str {
        match self {
            Side::White => "white",
            Side::Black => "black",
            Side::Random => "random",
        }
    }
    fn from_key(k: Option<&str>) -> Side {
        match k {
            Some("black") => Side::Black,
            Some("random") => Side::Random,
            _ => Side::White,
        }
    }
}

/// One timed (or untimed) round of a drill.
#[derive(Default)]
struct Round {
    started: Option<Instant>,
    running: bool,
    timed: bool,
    right: u32,
    wrong: u32,
    streak: u32,
    /// Score of the round that just ended, to show until the next starts.
    last: Option<u32>,
    /// The finished round beat the best score.
    record: bool,
}

impl Round {
    fn left(&self) -> f32 {
        match self.started {
            Some(s) if self.timed && self.running => (ROUND_SECS - s.elapsed().as_secs_f32()).max(0.0),
            _ if self.last.is_some() => 0.0,
            _ => ROUND_SECS,
        }
    }
}

struct CoordDrill {
    mode: CoordMode,
    /// In Name mode: answer with four buttons instead of typing.
    choices_on: bool,
    side: Side,
    labels: bool,
    area: Area,
    target: Square,
    flipped: bool,
    choices: [Square; 4],
    typed: String,
    /// Square answered last, whether right, and when.
    flash: Option<(Square, bool, Instant)>,
    round: Round,
}

struct ColourDrill {
    target: Square,
    flash: Option<(Square, bool, Instant)>,
    round: Round,
}

struct KnightDrill {
    start: Square,
    at: Square,
    target: Square,
    best: u32,
    jumps: u32,
    path: Vec<Square>,
    done: bool,
    wrong: Option<(Square, Instant)>,
    flipped: bool,
}

/// A lesson being played against Stockfish.
struct LessonRun {
    lesson: &'static Lesson,
    start: Chess,
    pos: Chess,
    me: Color,
    my_moves: u32,
    hints: u32,
    last: Option<Move>,
    thinking: bool,
    eval: Option<Eval>,
    hint: Option<(Square, Square)>,
    outcome: Option<Outcome>,
    stars: u32,
    error: Option<String>,
}

struct EngineReq {
    fen: String,
    white: bool,
    depth: u32,
    ms: u32,
    reply: mpsc::Sender<Result<Vec<EngineLine>, String>>,
}

/// Side of one square in the lesson cards' 5x5 pictures.
const DIAGRAM_SQ: f32 = 27.8;

/// A small 5x5 board for a lesson card, in the chosen skin. Squares are (file, row from the top).
fn lesson_diagram(
    skin: &crate::skins::Skin,
    marks: &[(u8, u8, u32, f32)],
    pieces: &[(u8, u8, Role, shakmaty::Color)],
    arrows: &'static [(u8, u8, u8, u8)],
) -> gpui::Div {
    let s = DIAGRAM_SQ;
    let at = |el: gpui::Div, f: u8, r: u8| el.absolute().left(u(f as f32 * s)).top(u(r as f32 * s)).size(u(s));
    // The top-left 5x5 corner of the skin's board.
    let mut b = div()
        .relative()
        .size(u(5.0 * s))
        .rounded(rad(6.))
        .overflow_hidden()
        .child(img(crate::skins::board_image(skin, 8.0 * s)).absolute().top_0().left_0().size(u(8.0 * s)));
    for &(f, r, color, alpha) in marks {
        b = b.child(at(div(), f, r).bg(hex_alpha(color, alpha)));
    }
    for &(f, r, role, color) in pieces {
        b = b.child(at(div(), f, r).child(img(crate::skins::piece_image(skin, role, color, s)).size(u(s))));
    }
    let brass = th().brass;
    b.child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let q: f32 = f32::from(bounds.size.width) / 5.0;
                let at = |x: f32, y: f32| point(o.x + px(x), o.y + px(y));
                for &(f1, r1, f2, r2) in arrows {
                    let (x1, y1) = ((f1 as f32 + 0.5) * q, (r1 as f32 + 0.5) * q);
                    let (x2, y2) = ((f2 as f32 + 0.5) * q, (r2 as f32 + 0.5) * q);
                    let len = (x2 - x1).hypot(y2 - y1);
                    let (dx, dy) = ((x2 - x1) / len, (y2 - y1) / len);
                    let head = q * 0.34;
                    let (bx, by) = (x2 - dx * head, y2 - dy * head);
                    let mut line = PathBuilder::stroke(px(q * 0.14));
                    line.move_to(at(x1, y1));
                    line.line_to(at(bx, by));
                    let mut tip = PathBuilder::fill();
                    tip.move_to(at(x2, y2));
                    tip.line_to(at(bx - dy * head * 0.6, by + dx * head * 0.6));
                    tip.line_to(at(bx + dy * head * 0.6, by - dx * head * 0.6));
                    tip.close();
                    for path in [line.build(), tip.build()].into_iter().flatten() {
                        window.paint_path(path, hex_alpha(brass, 0.85));
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

pub(super) struct LearnUi {
    pub(super) page: Page,
    rng: Rng,
    coord: CoordDrill,
    colour: ColourDrill,
    knight: KnightDrill,
    run: Option<LessonRun>,
    pub(super) opening: Option<lessons_view::OpeningRun>,
    /// Bumped whenever a drill or lesson restarts, so stale timers and replies are dropped.
    generation: u64,
    engine: Option<mpsc::Sender<EngineReq>>,
    /// Settings were read from the saved preferences.
    loaded: bool,
}

impl LearnUi {
    pub(super) fn new() -> LearnUi {
        let mut rng = Rng::from_time();
        let target = learn::pick_square(&mut rng, Area::All, None);
        let choices = learn::choices(&mut rng, target);
        let (a, b) = learn::knight_pair(&mut rng);
        LearnUi {
            page: Page::Home,
            coord: CoordDrill {
                mode: CoordMode::Find,
                choices_on: false,
                side: Side::White,
                labels: false,
                area: Area::All,
                target,
                flipped: false,
                choices,
                typed: String::new(),
                flash: None,
                round: Round { timed: true, ..Default::default() },
            },
            colour: ColourDrill { target, flash: None, round: Round { timed: true, ..Default::default() } },
            knight: KnightDrill {
                start: a,
                at: a,
                target: b,
                best: learn::knight_distance(a, b),
                jumps: 0,
                path: vec![a],
                done: false,
                wrong: None,
                flipped: false,
            },
            run: None,
            opening: None,
            generation: 0,
            engine: None,
            loaded: false,
            rng,
        }
    }

    /// A Stockfish thread for the lessons, started on first use.
    fn engine(&mut self) -> mpsc::Sender<EngineReq> {
        if let Some(tx) = &self.engine {
            return tx.clone();
        }
        let (tx, rx) = mpsc::channel::<EngineReq>();
        std::thread::spawn(move || {
            let mut engine: Option<Engine> = None;
            while let Ok(job) = rx.recv() {
                if engine.is_none() {
                    match Engine::start(1, 16) {
                        Ok(e) => engine = Some(e),
                        Err(e) => {
                            let _ = job.reply.send(Err(e));
                            continue;
                        }
                    }
                }
                let r = engine.as_mut().map(|e| e.analyse(&job.fen, job.white, job.depth, job.ms)).unwrap_or(Err("no engine".into()));
                if r.is_err() {
                    engine = None;
                }
                let _ = job.reply.send(r);
            }
        });
        self.engine = Some(tx.clone());
        tx
    }
}

fn fen_of(pos: &Chess) -> String {
    shakmaty::fen::Fen::from_position(pos, shakmaty::EnPassantMode::Legal).to_string()
}

fn coord_name(sq: Square) -> String {
    sq.to_string()
}

fn stars_text(n: u32) -> String {
    (0..3).map(|i| if i < n { '★' } else { '☆' }).collect()
}

fn module_title(m: Module) -> &'static str {
    match m {
        Module::Checkmates => "Basic checkmates",
        Module::Endgames => "Essential endgames",
    }
}

fn goal_text(g: Goal) -> String {
    match g {
        Goal::Mate => "Goal: checkmate the king.".into(),
        Goal::Promote => "Goal: promote the pawn and keep the new queen.".into(),
        Goal::Hold { moves } => format!("Goal: don't lose for {moves} moves."),
        Goal::Catch => "Goal: catch the pawn before it promotes.".into(),
    }
}

impl ChessApp {
    // ----- state ---------------------------------------------------------------------

    pub(super) fn open_learn(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        self.screen = Screen::Learn;
        // The clock of a round stops with the screen: a round left running is discarded.
        for page in [Page::Coords, Page::Colours] {
            let running = if page == Page::Coords { self.learn.coord.round.running } else { self.learn.colour.round.running };
            if running {
                self.round_stop(page);
            }
        }
        if !self.learn.loaded {
            self.learn.loaded = true;
            let c = &mut self.learn.coord;
            c.mode = if self.cfg.prefs.get("learn.coord.mode").map(|s| s.as_str()) == Some("name") { CoordMode::Name } else { CoordMode::Find };
            c.choices_on = self.cfg.prefs.get("learn.coord.answer").map(|s| s.as_str()) == Some("choice");
            c.side = Side::from_key(self.cfg.prefs.get("learn.coord.side").map(|s| s.as_str()));
            c.labels = self.cfg.prefs.get("learn.coord.labels").map(|s| s.as_str()) == Some("true");
            c.area = Area::from_key(self.cfg.prefs.get("learn.coord.area").map(|s| s.as_str()).unwrap_or("all"));
            c.round.timed = self.cfg.prefs.get("learn.coord.timed").map(|s| s.as_str()) != Some("false");
        }
        cx.notify();
    }

    pub(super) fn learn_go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.board.reset();
        self.learn.generation += 1;
        for round in [&mut self.learn.coord.round, &mut self.learn.colour.round] {
            *round = Round { timed: round.timed, ..Default::default() };
        }
        self.learn.page = page;
        match page {
            Page::Coords => self.coord_next(),
            Page::Colours => self.colour_next(),
            Page::Knight => self.knight_next(),
            _ => {}
        }
        cx.notify();
    }

    fn pref_u32(&self, key: &str) -> u32 {
        self.pref(key).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    fn coord_key(&self) -> String {
        let c = &self.learn.coord;
        let mode = if c.mode == CoordMode::Find { "find" } else { "name" };
        format!("learn.best.coord.{mode}.{}", c.side.key())
    }

    fn coord_next(&mut self) {
        let l = &mut self.learn;
        let c = &mut l.coord;
        c.target = learn::pick_square(&mut l.rng, c.area, Some(c.target));
        c.choices = learn::choices(&mut l.rng, c.target);
        c.typed.clear();
        c.flipped = match c.side {
            Side::White => false,
            Side::Black => true,
            Side::Random => l.rng.coin(),
        };
    }

    fn colour_next(&mut self) {
        let l = &mut self.learn;
        l.colour.target = learn::pick_square(&mut l.rng, Area::All, Some(l.colour.target));
    }

    fn knight_next(&mut self) {
        let l = &mut self.learn;
        let (a, b) = learn::knight_pair(&mut l.rng);
        l.knight = KnightDrill {
            start: a,
            at: a,
            target: b,
            best: learn::knight_distance(a, b),
            jumps: 0,
            path: vec![a],
            done: false,
            wrong: None,
            flipped: l.rng.coin() && l.knight.flipped,
        };
    }

    /// Keeps the screen moving while a round runs (clock, flashes) and ends timed rounds.
    fn learn_tick(&mut self, cx: &mut Context<Self>) {
        let generation = self.learn.generation;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let go_on = this
                    .update(cx, |t, cx| {
                        if t.learn.generation != generation || !matches!(t.screen, Screen::Learn) {
                            return false;
                        }
                        let page = t.learn.page;
                        let round = match page {
                            Page::Coords => &t.learn.coord.round,
                            Page::Colours => &t.learn.colour.round,
                            _ => return false,
                        };
                        if !round.running {
                            return false;
                        }
                        if round.timed && round.left() <= 0.0 {
                            t.round_end(page);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    fn round_start(&mut self, page: Page, cx: &mut Context<Self>) {
        self.learn.generation += 1;
        let round = match page {
            Page::Coords => {
                self.coord_next();
                &mut self.learn.coord.round
            }
            _ => {
                self.colour_next();
                &mut self.learn.colour.round
            }
        };
        round.started = Some(Instant::now());
        round.running = true;
        round.right = 0;
        round.wrong = 0;
        round.streak = 0;
        round.record = false;
        self.learn_tick(cx);
        cx.notify();
    }

    /// Stopped by hand: the round doesn't count.
    fn round_stop(&mut self, page: Page) {
        let round = if page == Page::Coords { &mut self.learn.coord.round } else { &mut self.learn.colour.round };
        round.running = false;
        round.last = None;
        round.started = None;
        self.learn.coord.typed.clear();
    }

    fn round_end(&mut self, page: Page) {
        self.learn.coord.typed.clear();
        let key = if page == Page::Coords { self.coord_key() } else { "learn.best.colour".to_string() };
        let recent_key = format!("{key}.recent");
        let round = if page == Page::Coords { &mut self.learn.coord.round } else { &mut self.learn.colour.round };
        round.running = false;
        if !round.timed {
            round.last = None;
            return;
        }
        let score = round.right;
        round.last = Some(score);
        let best = self.pref_u32(&key);
        let record = score > best;
        if page == Page::Coords {
            self.learn.coord.round.record = record;
        } else {
            self.learn.colour.round.record = record;
        }
        if record {
            self.set_pref(&key, score.to_string());
        }
        let mut recent: Vec<String> = self.pref(&recent_key).unwrap_or("").split(',').filter(|s| !s.is_empty()).map(String::from).collect();
        recent.push(score.to_string());
        if recent.len() > RECENT {
            recent.remove(0);
        }
        self.set_pref(&recent_key, recent.join(","));
    }

    fn recent_avg(&self, key: &str) -> Option<f32> {
        let v: Vec<f32> = self.pref(&format!("{key}.recent"))?.split(',').filter_map(|s| s.parse().ok()).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32)
    }

    /// An answer in the coordinate drill: the clicked or named square.
    fn coord_answer(&mut self, sq: Square, cx: &mut Context<Self>) {
        let c = &mut self.learn.coord;
        let ok = sq == c.target;
        // Find mode flashes the clicked square; Name mode the asked one.
        let shown = if c.mode == CoordMode::Find { sq } else { c.target };
        c.flash = Some((shown, ok, Instant::now()));
        if c.round.running {
            if ok {
                c.round.right += 1;
                c.round.streak += 1;
            } else {
                c.round.wrong += 1;
                c.round.streak = 0;
            }
        }
        if ok || !c.round.running {
            self.coord_next();
        } else {
            self.learn.coord.typed.clear();
        }
        self.learn_flash_refresh(cx);
        cx.notify();
    }

    fn colour_answer(&mut self, light: bool, cx: &mut Context<Self>) {
        let d = &mut self.learn.colour;
        let ok = learn::is_light(d.target) == light;
        d.flash = Some((d.target, ok, Instant::now()));
        if d.round.running {
            if ok {
                d.round.right += 1;
                d.round.streak += 1;
            } else {
                d.round.wrong += 1;
                d.round.streak = 0;
            }
        }
        self.colour_next();
        self.learn_flash_refresh(cx);
        cx.notify();
    }

    /// Redraws once the flash has faded, for when no round clock is ticking.
    fn learn_flash_refresh(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH + Duration::from_millis(20)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Learn pages that show a big board (for the board-and-pieces picker).
    pub(super) fn learn_has_board(&self) -> bool {
        matches!(self.learn.page, Page::Coords | Page::Colours | Page::Knight | Page::Lesson | Page::Opening)
    }

    /// Drills where clicking the board answers instead of moving pieces.
    pub(super) fn learn_takes_squares(&self) -> bool {
        matches!(self.learn.page, Page::Coords | Page::Colours | Page::Knight)
    }

    pub(super) fn learn_square_click(&mut self, sq: Square, cx: &mut Context<Self>) {
        match self.learn.page {
            Page::Coords if self.learn.coord.mode == CoordMode::Find => self.coord_answer(sq, cx),
            Page::Knight => {
                let k = &mut self.learn.knight;
                if k.done {
                    return;
                }
                if learn::is_knight_jump(k.at, sq) {
                    k.at = sq;
                    k.jumps += 1;
                    k.path.push(sq);
                    if sq == k.target {
                        k.done = true;
                        let key = if k.jumps == k.best { "learn.knight.perfect" } else { "learn.knight.done" };
                        let n = self.pref_u32(key) + 1;
                        self.set_pref(key, n.to_string());
                    }
                } else if sq != k.at {
                    k.wrong = Some((sq, Instant::now()));
                    self.learn_flash_refresh(cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn learn_flipped(&self) -> bool {
        match self.learn.page {
            Page::Coords => self.learn.coord.flipped,
            Page::Knight => self.learn.knight.flipped,
            Page::Lesson => self.learn.run.as_ref().is_some_and(|r| r.me == Color::Black),
            Page::Opening => self.opening_flipped(),
            _ => false,
        }
    }

    pub(super) fn learn_board_source(&self) -> Option<(Chess, Color)> {
        match self.learn.page {
            Page::Lesson => {
                let r = self.learn.run.as_ref()?;
                (r.outcome.is_none()).then(|| (r.pos.clone(), r.me))
            }
            Page::Opening => self.opening_board_source(),
            // Drills take clicks on any square (handled before piece picking).
            Page::Coords | Page::Knight => Some((Chess::default(), Color::White)),
            _ => None,
        }
    }

    // ----- lessons -----------------------------------------------------------------

    fn lesson_stars(&self, id: &str) -> u32 {
        self.pref_u32(&format!("learn.star.{id}"))
    }

    fn module_stars(&self, m: Module) -> (u32, u32) {
        let ls: Vec<&Lesson> = learn::lessons(m).collect();
        (ls.iter().map(|l| self.lesson_stars(l.id)).sum(), ls.len() as u32 * 3)
    }

    fn lesson_open(&mut self, lesson: &'static Lesson, cx: &mut Context<Self>) {
        self.board.reset();
        self.learn.generation += 1;
        self.learn.page = Page::Lesson;
        let (pos, me) = learn::start_position(lesson, &mut self.learn.rng);
        let error = engine::find_stockfish().is_none().then(|| os::NO_STOCKFISH.to_string());
        self.learn.run = Some(LessonRun {
            lesson,
            start: pos.clone(),
            pos,
            me,
            my_moves: 0,
            hints: 0,
            last: None,
            thinking: false,
            eval: None,
            hint: None,
            outcome: None,
            stars: 0,
            error,
        });
        cx.notify();
    }

    /// Stockfish was just installed: an open lesson goes on.
    pub(super) fn learn_engine_ready(&mut self, cx: &mut Context<Self>) {
        let waiting = self.learn.run.as_ref().filter(|r| r.error.as_deref() == Some(os::NO_STOCKFISH)).map(|r| r.lesson);
        if let Some(lesson) = waiting {
            let page = self.learn.page;
            self.lesson_open(lesson, cx);
            self.learn.page = page;
        }
    }

    fn lesson_next(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.learn.run.as_ref() else { return };
        let cur = r.lesson;
        let list: Vec<&'static Lesson> = learn::lessons(cur.module).collect();
        let i = list.iter().position(|l| l.id == cur.id).unwrap_or(0);
        match list.get(i + 1) {
            Some(next) => self.lesson_open(next, cx),
            None => self.learn_go(Page::Lessons(cur.module), cx),
        }
    }

    /// Asks Stockfish about a position; `done` runs with the lines unless the lesson changed.
    fn lesson_ask(
        &mut self,
        pos: &Chess,
        depth: u32,
        ms: u32,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Vec<EngineLine>, &mut Context<Self>) + 'static,
    ) {
        let generation = self.learn.generation;
        let (tx, rx) = mpsc::channel();
        let req = EngineReq { fen: fen_of(pos), white: pos.turn() == Color::White, depth, ms, reply: tx };
        if self.learn.engine().send(req).is_err() {
            self.learn.engine = None;
            return;
        }
        let asked = Instant::now();
        cx.spawn(async move |this, cx| {
            let r = loop {
                match rx.try_recv() {
                    Ok(r) => break r,
                    Err(mpsc::TryRecvError::Disconnected) => break Err("Stockfish stopped".to_string()),
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                cx.background_executor().timer(Duration::from_millis(40)).await;
            };
            // A short pause, so the reply doesn't land in the same instant as your move.
            let waited = asked.elapsed();
            if waited < Duration::from_millis(350) {
                cx.background_executor().timer(Duration::from_millis(350) - waited).await;
            }
            let _ = this.update(cx, |t, cx| {
                if t.learn.generation != generation {
                    return;
                }
                match r {
                    Ok(lines) => done(t, lines, cx),
                    Err(e) => {
                        if let Some(run) = t.learn.run.as_mut() {
                            run.thinking = false;
                            run.error = Some(e);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Checks the lesson; true when it ended.
    fn lesson_judge(&mut self) -> bool {
        let Some(r) = self.learn.run.as_mut() else { return true };
        let mut out = learn::judge(r.lesson.goal, &r.start, &r.pos, r.me, r.my_moves, r.eval);
        if out.is_none() && r.pos.is_game_over() {
            out = Some(Outcome::Fail("The game is over: it's a draw.".into()));
        }
        let Some(out) = out else { return false };
        if out == Outcome::Success {
            r.stars = learn::stars(r.lesson, r.my_moves, r.hints);
        }
        r.outcome = Some(out);
        r.thinking = false;
        let (id, stars) = (r.lesson.id, r.stars);
        if stars > self.lesson_stars(id) {
            self.set_pref(&format!("learn.star.{id}"), stars.to_string());
        }
        true
    }

    pub(super) fn learn_move(&mut self, m: Move, cx: &mut Context<Self>) {
        if self.learn.page == Page::Opening {
            return self.opening_move(m, cx);
        }
        let Some(r) = self.learn.run.as_mut() else { return };
        if r.outcome.is_some() || r.thinking || r.pos.turn() != r.me {
            return;
        }
        let Ok(next) = r.pos.clone().play(m.clone()) else { return };
        r.pos = next;
        r.last = Some(m);
        r.my_moves += 1;
        r.hint = None;
        r.eval = None;
        if self.lesson_judge() {
            return;
        }
        let r = self.learn.run.as_mut().expect("run");
        r.thinking = true;
        let pos = r.pos.clone();
        self.lesson_ask(&pos, 18, 500, cx, |t, lines, _| {
            let Some(r) = t.learn.run.as_mut() else { return };
            r.thinking = false;
            let best = lines.first();
            r.eval = best.map(|l| l.eval);
            let reply = best.and_then(|l| l.pv.first()).and_then(|u| u.parse::<UciMove>().ok()).and_then(|u| u.to_move(&r.pos).ok());
            if let Some(m) = reply {
                if let Ok(p) = r.pos.clone().play(m.clone()) {
                    r.pos = p;
                    r.last = Some(m);
                }
            }
            t.lesson_judge();
        });
    }

    fn lesson_hint(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.learn.run.as_mut() else { return };
        if r.outcome.is_some() || r.thinking || r.hint.is_some() {
            return;
        }
        r.hints += 1;
        r.thinking = true;
        let pos = r.pos.clone();
        self.lesson_ask(&pos, 20, 700, cx, |t, lines, _| {
            let Some(r) = t.learn.run.as_mut() else { return };
            r.thinking = false;
            let m = lines.first().and_then(|l| l.pv.first()).and_then(|u| u.parse::<UciMove>().ok()).and_then(|u| u.to_move(&r.pos).ok());
            r.hint = m.and_then(|m| Some((m.from()?, m.to())));
        });
    }

    // ----- keys ----------------------------------------------------------------------

    pub(super) fn learn_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        let key = ks.key.as_str();
        if key == "escape" {
            self.board.reset();
            let back = match self.learn.page {
                Page::Home => Page::Home,
                Page::Lesson => self.learn.run.as_ref().map(|r| Page::Lessons(r.lesson.module)).unwrap_or(Page::Home),
                Page::Opening => Page::Openings,
                _ => Page::Home,
            };
            self.learn_go(back, cx);
            return;
        }
        match self.learn.page {
            Page::Coords => {
                let c = &mut self.learn.coord;
                if key == "enter" && !c.round.running && (c.mode == CoordMode::Find || c.typed.is_empty()) {
                    self.round_start(Page::Coords, cx);
                    return;
                }
                if c.mode != CoordMode::Name {
                    return;
                }
                if c.choices_on {
                    if let Some(i) = ["1", "2", "3", "4"].iter().position(|k| *k == key) {
                        let sq = c.choices[i];
                        self.coord_answer(sq, cx);
                    }
                    return;
                }
                if key == "backspace" {
                    c.typed.pop();
                } else if let Some(ch) = ks.key_char.as_deref().filter(|_| os::typing(&ks.modifiers)) {
                    let ch = ch.to_ascii_lowercase();
                    let want_file = c.typed.is_empty();
                    let ok = ch.len() == 1
                        && if want_file { ("a"..="h").contains(&ch.as_str()) } else { ("1"..="8").contains(&ch.as_str()) };
                    if ok {
                        c.typed.push_str(&ch);
                    }
                }
                if let Some(sq) = learn::parse_square(&self.learn.coord.typed) {
                    self.coord_answer(sq, cx);
                }
                cx.notify();
            }
            Page::Colours => match key {
                "l" => self.colour_answer(true, cx),
                "d" => self.colour_answer(false, cx),
                "enter" if !self.learn.colour.round.running => self.round_start(Page::Colours, cx),
                _ => {}
            },
            Page::Knight if key == "enter" || key == "space" => {
                if self.learn.knight.done {
                    self.knight_next();
                    cx.notify();
                }
            }
            Page::Opening => self.opening_key(key, cx),
            Page::Lesson if key == "h" => self.lesson_hint(cx),
            _ => {}
        }
    }

    // ----- views ---------------------------------------------------------------------

    pub(super) fn render_learn(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        match self.learn.page {
            Page::Home => self.learn_home(cx),
            Page::Coords => self.coords_view(sq, cx),
            Page::Colours => self.colours_view(sq, cx),
            Page::Knight => self.knight_view(sq, cx),
            Page::Lessons(m) => self.lessons_view(m, cx),
            Page::Lesson => self.lesson_view(sq, cx),
            Page::Tactics => self.tactics_view(cx),
            Page::Openings => self.openings_list_view(cx),
            Page::Opening => self.opening_view(sq, cx),
        }
    }

    /// The scrolling column used by the list pages.
    pub(super) fn learn_page(&self, id: &'static str, title: &str, sub: &str, back: bool, body: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        let head = div()
            .flex()
            .items_center()
            .gap(u(14.))
            .when(back, |d| {
                d.child(button("learn-back", "← Learn", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Home, cx))))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(4.))
                    .child(div().text_size(u(24.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(sub.to_string())),
            );
        div().flex_1().min_h_0().flex().flex_col().child(
            div()
                .id(id)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(div().px(u(32.)).pt(u(12.)).pb(u(32.)).max_w(u(1100.)).flex().flex_col().gap(u(20.)).child(head).child(body)),
        )
    }

    fn learn_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let best_find = ["white", "black", "random"].iter().map(|s| self.pref_u32(&format!("learn.best.coord.find.{s}"))).max().unwrap_or(0);
        let best_name = ["white", "black", "random"].iter().map(|s| self.pref_u32(&format!("learn.best.coord.name.{s}"))).max().unwrap_or(0);
        let (mate_s, mate_t) = self.module_stars(Module::Checkmates);
        let (end_s, end_t) = self.module_stars(Module::Endgames);
        let (open_s, open_t) = self.openings_learned();
        let perfect = self.pref_u32("learn.knight.perfect");
        let colour_best = self.pref_u32("learn.best.colour");

        let skin = crate::skins::current();
        let module = |id: &'static str, title: &'static str, diagram: gpui::Div, progress: String, tag: Option<&'static str>| {
            card()
                .id(id)
                .relative()
                .w(u(160.))
                .p(u(10.))
                .flex()
                .flex_col()
                .gap(u(6.))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(th().brass)))
                .child(diagram)
                .child(div().pt(u(2.)).text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(progress))
                .children(tag.map(|t| {
                    div().absolute().top(u(4.)).right(u(4.)).px(u(8.)).py(u(2.)).rounded(rad(6.)).bg(rgb(th().brass)).text_color(rgb(th().accent_ink)).text_size(u(11.)).font_weight(FontWeight::BOLD).child(t)
                }))
        };
        use Role::{King, Knight, Pawn, Queen, Rook};
        use shakmaty::Color::{Black, White};
        let (brass, red) = (th().brass, th().loss);
        let diagram = |marks: &[(u8, u8, u32, f32)], pieces: &[(u8, u8, Role, shakmaty::Color)], arrows: &'static [(u8, u8, u8, u8)]| {
            lesson_diagram(&skin, marks, pieces, arrows)
        };

        let coords = diagram(&[(2, 2, brass, 1.0)], &[], &[]).child(
            div()
                .absolute()
                .left(u(2.0 * DIAGRAM_SQ))
                .top(u(2.0 * DIAGRAM_SQ))
                .size(u(DIAGRAM_SQ))
                .flex()
                .items_center()
                .justify_center()
                .text_size(u(14.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(rgb(th().accent_ink))
                .child("e4"),
        );
        let grid = div()
            .flex()
            .flex_wrap()
            .gap(u(14.))
            .child(
                module("lm-coords", "1. Coordinates", coords, format!("Best: find {best_find} · name {best_name}"), Some("Start here"))
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Coords, cx))),
            )
            .child(
                module(
                    "lm-vision",
                    "2. Board vision",
                    diagram(&[(3, 1, brass, 0.4)], &[(0, 4, Knight, White)], &[(0, 4, 1, 2), (1, 2, 3, 1)]),
                    format!("Colours {colour_best} · {perfect} knight routes"),
                    None,
                )
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Colours, cx))),
            )
            .child(
                module(
                    "lm-mates",
                    "3. Checkmates",
                    diagram(&[(2, 0, red, 0.35)], &[(2, 0, King, Black), (2, 2, King, White), (0, 0, Rook, White)], &[]),
                    format!("{mate_s} of {mate_t} stars"),
                    None,
                )
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Lessons(Module::Checkmates), cx))),
            )
            .child(
                module(
                    "lm-tactics",
                    "4. Tactics",
                    diagram(
                        &[(1, 0, red, 0.35), (3, 0, red, 0.35)],
                        &[(2, 2, Knight, White), (1, 0, King, Black), (3, 0, Queen, Black)],
                        &[(2, 2, 1, 0), (2, 2, 3, 0)],
                    ),
                    format!("{} motifs", learn::MOTIFS.len()),
                    None,
                )
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Tactics, cx))),
            )
            .child(
                module(
                    "lm-endgames",
                    "5. Endgames",
                    diagram(
                        &[(1, 1, brass, 0.4), (2, 1, brass, 0.4), (3, 1, brass, 0.4)],
                        &[(2, 0, King, Black), (2, 2, King, White), (2, 3, Pawn, White)],
                        &[],
                    ),
                    format!("{end_s} of {end_t} stars"),
                    None,
                )
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Lessons(Module::Endgames), cx))),
            )
            .child(
                module(
                    "lm-openings",
                    "6. Openings",
                    diagram(
                        &[(2, 2, brass, 0.4), (3, 2, brass, 0.4)],
                        &[(2, 2, Pawn, White), (3, 2, Pawn, Black), (4, 3, Knight, White), (1, 3, Role::Bishop, White)],
                        &[(4, 3, 3, 2)],
                    ),
                    format!("{open_s} of {open_t} learned"),
                    None,
                )
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Openings, cx))),
            );
        let tip = card().p(u(16.)).text_size(u(13.)).text_color(rgb(th().muted)).child(
            "A plan most coaches agree on: learn the board first, then the basic mates and tactic patterns, then king-and-pawn endgames, and one or two openings per colour. \
             After that, a few puzzles a day (Puzzles in the sidebar) and reviewing your own games do the most.",
        );
        self.learn_page("learn-home", "Learn", "Short lessons and drills, in the order most coaches recommend.", false, div().flex().flex_col().gap(u(16.)).child(grid).child(tip), cx)
    }

    /// Board, with the prompt above it, and the side panel: the layout of every drill.
    pub(super) fn drill_layout(&self, prompt: gpui::Div, board: gpui::Div, panel: gpui::Div) -> gpui::Div {
        let side = card()
            .w(u(380.))
            .flex_shrink_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(div().id("learn-side").flex_1().min_h_0().overflow_y_scroll().child(div().p(u(20.)).flex().flex_col().gap(u(16.)).child(panel)));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .justify_center()
            .gap(u(28.))
            .px(u(24.))
            .pt(u(8.))
            .pb(u(20.))
            .child(div().flex().flex_col().child(prompt.h(u(44.)).flex().items_center().gap(u(12.))).child(board))
            .child(side)
    }

    fn back_row(&self, label: &'static str, back: Page, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(u(10.))
            .child(button(SharedString::from(format!("back-{label}")), "←", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.learn_go(back, cx))))
            .child(div().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child(label))
    }

    fn score_box(&self, round: &Round, best: u32, avg: Option<f32>) -> gpui::Div {
        let left = round.left();
        let share = if round.timed && round.running { left / ROUND_SECS } else { 1.0 };
        let big = |v: String, label: &'static str, color: u32| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .child(div().text_size(u(26.)).font_weight(FontWeight::BOLD).text_color(rgb(color)).child(v))
                .child(div().text_size(u(11.)).text_color(rgb(th().muted)).child(label))
        };
        let mut col = div().flex().flex_col().gap(u(10.));
        if round.timed {
            col = col.child(
                div()
                    .h(u(6.))
                    .rounded(round_r())
                    .bg(rgb(th().raised))
                    .child(div().h_full().w(gpui::relative(share)).rounded(round_r()).bg(rgb(if left < 5.0 && round.running { th().loss } else { th().brass }))),
            );
        }
        col = col.child(
            div()
                .flex()
                .child(big(round.right.to_string(), "right", th().win))
                .child(big(round.wrong.to_string(), "wrong", th().loss))
                .child(big(round.streak.to_string(), "streak", th().text))
                .when(round.timed, |d| d.child(big(format!("{:.0}", left.ceil()), "seconds", th().muted))),
        );
        if round.timed {
            let mut line = format!("Best {best}");
            if let Some(a) = avg {
                line.push_str(&format!(" · average of last {RECENT}: {a:.1}"));
            }
            col = col.child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(line));
        }
        if let (Some(s), false) = (round.last, round.running) {
            col = col.child(
                div()
                    .p(u(12.))
                    .rounded(rad(10.))
                    .bg(hex_alpha(if round.record { th().win } else { th().brass }, 0.14))
                    .text_size(u(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if round.record { format!("New best: {s} squares!") } else { format!("Time! You scored {s}.") }),
            );
        }
        col
    }

    fn flash_color(ok: bool, at: Instant) -> Option<Hsla> {
        let t = at.elapsed().as_secs_f32() / FLASH.as_secs_f32();
        (t < 1.0).then(|| hex_alpha(if ok { th().win } else { th().loss }, 0.75 * (1.0 - t * 0.5)))
    }

    fn empty_board(&self, sq: f32, flipped: bool, highlights: Vec<(Square, Hsla)>, labels: bool, pieces: Board, cx: &mut Context<Self>) -> gpui::Div {
        let pos = Chess::default();
        self.board_el(
            BoardSpec { pos: &pos, flipped, s: sq, highlights, badge_at: None, arrows: Vec::new(), input: Some(BoardKind::Learn), coords: Some(labels), pieces: Some(pieces) },
            cx,
        )
    }

    fn coords_view(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let c = &self.learn.coord;
        let mut highlights = Vec::new();
        if c.mode == CoordMode::Name {
            highlights.push((c.target, hex_alpha(th().brass, 0.8)));
        }
        if let Some((s, ok, at)) = c.flash {
            if let Some(col) = Self::flash_color(ok, at) {
                highlights.push((s, col));
            }
        }
        let board = self.empty_board(sq, c.flipped, highlights, c.labels, Board::empty(), cx);
        let side_name = if c.flipped { "Black" } else { "White" };
        let prompt = match c.mode {
            CoordMode::Find => div()
                .child(div().text_size(u(30.)).font_weight(FontWeight::BOLD).text_color(rgb(th().brass_hi)).child(coord_name(c.target)))
                .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("Click this square · you're {side_name}"))),
            CoordMode::Name => div()
                .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child("Name the highlighted square"))
                .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("You're {side_name}"))),
        };

        let mut panel = div().flex().flex_col().gap(u(16.)).child(self.back_row("Coordinates", Page::Home, cx));

        // Mode
        let mut modes = seg_box();
        for (m, label, id) in [(CoordMode::Find, "Find the square", "cm-find"), (CoordMode::Name, "Name the square", "cm-name")] {
            modes = modes.child(seg_button(id.into(), label, c.mode == m).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.learn.coord.mode = m;
                t.set_pref("learn.coord.mode", if m == CoordMode::Find { "find" } else { "name" });
                t.learn_go(Page::Coords, cx);
            })));
        }
        panel = panel.child(modes);

        // Answering
        let round = &c.round;
        if c.mode == CoordMode::Name {
            let mut how = seg_box();
            for (on, label, id) in [(false, "Type it", "ca-type"), (true, "4 choices", "ca-choice")] {
                how = how.child(seg_button(id.into(), label, c.choices_on == on).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.learn.coord.choices_on = on;
                    t.set_pref("learn.coord.answer", if on { "choice" } else { "type" });
                    cx.notify();
                })));
            }
            panel = panel.child(how);
            if c.choices_on {
                let mut grid = div().flex().flex_wrap().gap(u(8.));
                for (i, s) in c.choices.iter().enumerate() {
                    let s = *s;
                    grid = grid.child(
                        button(SharedString::from(format!("choice-{i}")), format!("{}  {}", i + 1, coord_name(s)), false)
                            .w(u(160.))
                            .h(u(44.))
                            .text_size(u(17.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.coord_answer(s, cx))),
                    );
                }
                panel = panel.child(grid);
            } else {
                panel = panel.child(text_field(&c.typed, "Type the square, e.g. e4", true));
            }
        }

        panel = panel.child(self.score_box(round, self.pref_u32(&self.coord_key()), self.recent_avg(&self.coord_key())));
        let running = round.running;
        panel = panel.child(
            div()
                .flex()
                .gap(u(8.))
                .child(
                    button("coord-start", if running { "Stop" } else if round.timed { "Start 30 seconds" } else { "Start" }, !running)
                        .flex_1()
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                            if running {
                                t.round_stop(Page::Coords);
                                cx.notify();
                            } else {
                                t.round_start(Page::Coords, cx);
                            }
                        })),
                )
                .child(hint("Enter", "start")),
        );

        // Settings (locked while a round runs).
        if !running {
            let mut sides = seg_box();
            for (s, label) in [(Side::White, "White"), (Side::Black, "Black"), (Side::Random, "Random")] {
                sides = sides.child(seg_button(SharedString::from(format!("cs-{label}")), label, c.side == s).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.learn.coord.side = s;
                    t.set_pref("learn.coord.side", s.key());
                    t.coord_next();
                    cx.notify();
                })));
            }
            let mut areas = div().flex().flex_wrap().gap(u(6.));
            for a in Area::ALL {
                areas = areas.child(chip(SharedString::from(format!("area-{}", a.key())), a.label(), c.area == a).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.learn.coord.area = a;
                    t.set_pref("learn.coord.area", a.key());
                    t.coord_next();
                    cx.notify();
                })));
            }
            let (labels, timed) = (c.labels, round.timed);
            let row = |title: &'static str, control: gpui::Stateful<gpui::Div>| {
                div().flex().items_center().child(div().flex_1().text_size(u(13.)).child(title)).child(control)
            };
            panel = panel
                .child(div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().faint)).child("Play as"))
                .child(sides)
                .child(div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().faint)).child("Squares from"))
                .child(areas)
                .child(row("Show coordinates on the board", switch("coord-labels", labels).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.learn.coord.labels = !labels;
                    t.set_pref("learn.coord.labels", (!labels).to_string());
                    cx.notify();
                }))))
                .child(row("30-second rounds", switch("coord-timed", timed).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.learn.coord.round.timed = !timed;
                    t.learn.coord.round.last = None;
                    t.set_pref("learn.coord.timed", (!timed).to_string());
                    cx.notify();
                }))));
        }
        panel = panel.child(
            div().flex().flex_col().gap(u(6.)).text_size(u(12.)).text_color(rgb(th().muted))
                .child("Files are letters a–h, from White's left. Ranks are numbers 1–8, from White's side.")
                .child("Light on the right: h1 and a8 are light squares, a1 and h8 dark.")
                .child("Squares on the long diagonals: a1–h8 is all dark, h1–a8 all light.")
                .child("Start with coordinates shown and one half of the board, then turn them off and play as Black too."),
        );
        self.drill_layout(prompt, board, panel)
    }

    fn vision_tabs(&self, cx: &mut Context<Self>) -> gpui::Div {
        let page = self.learn.page;
        let mut tabs = seg_box();
        for (p, label, id) in [(Page::Colours, "Square colours", "vt-colour"), (Page::Knight, "Knight routes", "vt-knight")] {
            tabs = tabs.child(seg_button(id.into(), label, page == p).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.learn_go(p, cx))));
        }
        tabs
    }

    fn colours_view(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let d = &self.learn.colour;
        let mut highlights = Vec::new();
        if let Some((s, ok, at)) = d.flash {
            if let Some(col) = Self::flash_color(ok, at) {
                highlights.push((s, col));
            }
        }
        // The board is there to check yourself afterwards; the question is answered without looking.
        let board = self.empty_board(sq, false, highlights, true, Board::empty(), cx);
        let prompt = div()
            .child(div().text_size(u(30.)).font_weight(FontWeight::BOLD).text_color(rgb(th().brass_hi)).child(coord_name(d.target)))
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("Light or dark? Try without looking at the board."));
        let round = &d.round;
        let running = round.running;
        let answer = |id: &'static str, label: &'static str, light: bool, key: &'static str| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(u(6.))
                .items_center()
                .child(
                    div()
                        .id(id)
                        .w_full()
                        .h(u(64.))
                        .rounded(rad(10.))
                        .border(bw())
                        .border_color(rgb(th().line))
                        .bg(rgb(if light { 0xe9dfc8 } else { 0x7a5c44 }))
                        .text_color(rgb(if light { 0x2a2118 } else { 0xf6efe2 }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(u(16.))
                        .font_weight(FontWeight::BOLD)
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(th().brass)))
                        .child(label)
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.colour_answer(light, cx))),
                )
                .child(keycap(key))
        };
        let answers = div().flex().gap(u(10.)).child(answer("ans-light", "Light", true, "L")).child(answer("ans-dark", "Dark", false, "D"));
        let panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(self.back_row("Board vision", Page::Home, cx))
            .child(self.vision_tabs(cx))
            .child(answers)
            .child(self.score_box(round, self.pref_u32("learn.best.colour"), self.recent_avg("learn.best.colour")))
            .child(
                div()
                    .flex()
                    .gap(u(8.))
                    .child(button("colour-start", if running { "Stop" } else { "Start 30 seconds" }, !running).flex_1().on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        if running {
                            t.round_stop(Page::Colours);
                            cx.notify();
                        } else {
                            t.round_start(Page::Colours, cx);
                        }
                    })))
                    .child(hint("Enter", "start")),
            )
            .child(
                div().flex().flex_col().gap(u(6.)).text_size(u(12.)).text_color(rgb(th().muted))
                    .child("Trick: a1 is dark. Add the file number (a=1 … h=8) to the rank: an even sum is dark, odd is light.")
                    .child("e4 → 5+4 = 9, odd: light. d4 → 4+4 = 8, even: dark.")
                    .child("Knowing square colours tells you at once which bishop can reach a square."),
            );
        self.drill_layout(prompt, board, panel)
    }

    fn knight_view(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let skin = crate::skins::current();
        let k = &self.learn.knight;
        let mut pieces = Board::empty();
        pieces.set_piece_at(k.at, Piece { color: Color::White, role: Role::Knight });
        let mut highlights: Vec<(Square, Hsla)> = k.path.iter().filter(|s| **s != k.at).map(|s| (*s, hex_alpha(th().brass, 0.22))).collect();
        highlights.push((k.target, hex_alpha(th().win, 0.6)));
        if !k.done {
            for t in shakmaty::attacks::knight_attacks(k.at) {
                if t != k.target {
                    highlights.push((t, skin.last_color()));
                }
            }
        }
        if let Some((s, at)) = k.wrong {
            if let Some(col) = Self::flash_color(false, at) {
                highlights.push((s, col));
            }
        }
        let board = self.empty_board(sq, k.flipped, highlights, true, pieces, cx);
        let prompt = div()
            .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child(format!("Knight from {} to {}", k.start, k.target)))
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("Fewest jumps: {}", k.best)));
        let status = if k.done {
            let perfect = k.jumps == k.best;
            div()
                .p(u(12.))
                .rounded(rad(10.))
                .bg(hex_alpha(if perfect { th().win } else { th().brass }, 0.14))
                .text_size(u(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if perfect {
                    format!("Perfect: {} jumps. {}", k.jumps, stars_text(3))
                } else {
                    format!("Reached in {} jumps; {} was possible.", k.jumps, k.best)
                })
        } else {
            div().text_size(u(14.)).child(format!("Jumps so far: {}", k.jumps))
        };
        let done = k.done;
        let perfect_total = self.pref_u32("learn.knight.perfect");
        let total = perfect_total + self.pref_u32("learn.knight.done");
        let panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(self.back_row("Board vision", Page::Home, cx))
            .child(self.vision_tabs(cx))
            .child(div().text_size(u(13.)).child("Click squares to jump the knight to the green square. Its possible jumps are marked."))
            .child(status)
            .child(
                div()
                    .flex()
                    .gap(u(8.))
                    .child(button("knight-next", "Next route", done).flex_1().on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.knight_next();
                        cx.notify();
                    })))
                    .child(button("knight-again", "Restart", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        let k = &mut t.learn.knight;
                        k.at = k.start;
                        k.jumps = 0;
                        k.path = vec![k.start];
                        k.done = false;
                        cx.notify();
                    })))
                    .child(button("knight-flip", "Flip", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.learn.knight.flipped = !t.learn.knight.flipped;
                        cx.notify();
                    }))),
            )
            .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("{perfect_total} of {total} routes perfect")))
            .child(
                div().flex().flex_col().gap(u(6.)).text_size(u(12.)).text_color(rgb(th().muted))
                    .child("A knight always lands on the other colour: an even number of jumps returns to the same colour.")
                    .child("One square diagonally takes 2 jumps (4 in a corner); one square straight ahead takes 3.")
                    .child("Corners are slow: a knight in the corner has only two jumps."),
            );
        self.drill_layout(prompt, board, panel)
    }

    fn lessons_view(&mut self, m: Module, cx: &mut Context<Self>) -> gpui::Div {
        let mut list = div().flex().flex_col().gap(u(10.));
        for (i, l) in learn::lessons(m).enumerate() {
            let stars = self.lesson_stars(l.id);
            list = list.child(
                card()
                    .id(SharedString::from(format!("lesson-{}", l.id)))
                    .p(u(16.))
                    .flex()
                    .items_center()
                    .gap(u(14.))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(th().brass)))
                    .child(div().w(u(22.)).text_size(u(14.)).text_color(rgb(th().faint)).child(format!("{}", i + 1)))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(u(3.))
                            .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(l.title))
                            .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(l.summary)),
                    )
                    .child(div().text_size(u(18.)).text_color(rgb(if stars > 0 { th().brass } else { th().faint })).child(stars_text(stars)))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.lesson_open(l, cx))),
            );
        }
        let sub = match m {
            Module::Checkmates => "Mate the lone king before the 50-move rule. Stockfish defends as well as it can.",
            Module::Endgames => "Positions every player meets. Stockfish plays the other side.",
        };
        self.learn_page("learn-lessons", module_title(m), sub, true, list, cx)
    }

    fn lesson_view(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let Some(r) = self.learn.run.as_ref() else { return self.learn_home(cx) };
        let skin = crate::skins::current();
        let mut highlights = Vec::new();
        if let Some(m) = &r.last {
            if let Some(f) = m.from() {
                highlights.push((f, skin.last_from_color()));
            }
            highlights.push((m.to(), skin.last_color()));
        }
        let arrows = r.hint.map(|(a, b)| vec![Arrow { from: a, to: b, color: hex_alpha(0x9fcf3f, 0.85) }]).unwrap_or_default();
        let pos = r.pos.clone();
        let flipped = r.me == Color::Black;
        let board = self.board_el(
            BoardSpec { pos: &pos, flipped, s: sq, highlights, badge_at: None, arrows, input: Some(BoardKind::Learn), coords: None, pieces: None },
            cx,
        );
        let r = self.learn.run.as_ref().expect("run");
        let lesson = r.lesson;
        let side = if r.me == Color::White { "White" } else { "Black" };
        let dot = if r.me == Color::White { 0xf3eee2 } else { 0x232a3d };
        let status = if r.outcome.is_some() {
            "Lesson over"
        } else if r.thinking {
            "Stockfish is thinking…"
        } else {
            "Your move"
        };
        let prompt = div()
            .child(div().size(u(14.)).rounded(round_r()).border(bw()).border_color(rgb(th().line)).bg(rgb(dot)))
            .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child(format!("You play {side}")))
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(status));

        let mut steps = div().flex().flex_col().gap(u(8.));
        for (i, s) in lesson.how.iter().enumerate() {
            steps = steps.child(
                div()
                    .flex()
                    .gap(u(10.))
                    .child(div().w(u(16.)).flex_shrink_0().text_size(u(13.)).font_weight(FontWeight::BOLD).text_color(rgb(th().brass)).child(format!("{}", i + 1)))
                    .child(div().flex_1().min_w_0().text_size(u(13.)).child(*s)),
            );
        }
        let target = match lesson.goal {
            Goal::Hold { moves } => format!("Move {} of {moves}", r.my_moves),
            _ => format!("Moves: {} · ★★★ in {} or fewer", r.my_moves, lesson.stars.0),
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(self.back_row(lesson.title, Page::Lessons(lesson.module), cx))
            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(goal_text(lesson.goal)))
            .child(steps)
            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(target));
        if let Some(e) = &r.error {
            panel = panel.child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone()));
        }
        match &r.outcome {
            Some(Outcome::Success) => {
                panel = panel.child(
                    div()
                        .p(u(14.))
                        .rounded(rad(10.))
                        .bg(hex_alpha(th().win, 0.14))
                        .flex()
                        .flex_col()
                        .gap(u(4.))
                        .child(div().text_size(u(20.)).text_color(rgb(th().brass)).child(stars_text(r.stars)))
                        .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(match lesson.goal {
                            Goal::Mate => format!("Checkmate in {} moves!", r.my_moves),
                            Goal::Promote => "Promoted: that's a win.".to_string(),
                            Goal::Hold { .. } => "Held: that's a draw.".to_string(),
                            Goal::Catch => "Caught it: that's a draw.".to_string(),
                        }))
                        .when(r.hints > 0, |d| d.child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("{} hint(s) used: one star less each.", r.hints)))),
                );
            }
            Some(Outcome::Fail(why)) => {
                panel = panel.child(
                    div().p(u(14.)).rounded(rad(10.)).bg(hex_alpha(th().loss, 0.14)).text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(why.clone()),
                );
            }
            None => {}
        }
        let over = r.outcome.is_some();
        let can_hint = !over && !r.thinking && r.hint.is_none() && r.error.is_none();
        panel = panel.child(
            div()
                .flex()
                .flex_wrap()
                .gap(u(8.))
                .when(over, |d| {
                    d.child(button("lesson-next", "Next lesson", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.lesson_next(cx))))
                })
                .child(button("lesson-again", if over { "Try again" } else { "Restart" }, false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.lesson_open(lesson, cx))))
                .when(can_hint, |d| d.child(button("lesson-hint", "Hint (−1 ★)", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.lesson_hint(cx))))),
        );
        if !over {
            panel = panel.child(hint("H", "hint"));
        }
        self.drill_layout(prompt, board, panel)
    }

    fn tactics_view(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let skin = crate::skins::current();
        let size = 200.0;
        let s = size / 8.0;
        let mut grid = div().flex().flex_wrap().gap(u(14.));
        for (i, m) in learn::MOTIFS.iter().enumerate() {
            let pos = learn::parse_fen(m.fen).unwrap_or_default();
            let mut mb = mini_board(&skin, &pos, false, size);
            for (sqr, a) in [(m.from, 0.45), (m.to, 0.75)] {
                let (x, y) = square_xy(sqr, false, s);
                mb = mb.child(div().absolute().left(u(x)).top(u(y)).size(u(s)).bg(hex_alpha(0x9fcf3f, a)));
            }
            let angle = m.angle;
            grid = grid.child(
                card()
                    .w(u(330.))
                    .p(u(16.))
                    .flex()
                    .flex_col()
                    .gap(u(10.))
                    .child(div().text_size(u(16.)).font_weight(FontWeight::SEMIBOLD).child(m.name))
                    .child(div().flex().justify_center().child(mb))
                    .child(div().flex_1().text_size(u(13.)).child(m.idea))
                    .child(
                        button(SharedString::from(format!("motif-{i}")), format!("Practise {} puzzles", m.name.to_lowercase()), true).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                            t.open_puzzles(cx);
                            t.train_angle(angle, cx);
                        })),
                    ),
            );
        }
        self.learn_page(
            "learn-tactics",
            "Tactic motifs",
            "The patterns behind most won material. The green squares show the move. Then practise each on Lichess puzzles.",
            true,
            grid,
            cx,
        )
    }
}
