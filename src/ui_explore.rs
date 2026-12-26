//! Analysis board: free moves with variations, local Stockfish, cloud eval, opening explorer,
//! endgame tablebase and Lichess studies.

use super::*;
use crate::engine::{Engine, EngineLine};
use crate::li_explore::{
    self as lx, CloudEval, ExpSource, Explorer, StudyMeta, Tablebase, Tree,
};
use shakmaty::Move;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Moves,
    Explorer,
    Studies,
}

#[derive(Clone, Copy, PartialEq)]
enum Db {
    Masters,
    Lichess,
    Player,
}

impl Db {
    fn key(self) -> &'static str {
        match self {
            Db::Masters => "masters",
            Db::Lichess => "lichess",
            Db::Player => "player",
        }
    }
    fn from_key(s: &str) -> Db {
        match s {
            "lichess" => Db::Lichess,
            "player" => Db::Player,
            _ => Db::Masters,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Fen,
    Study,
}

/// Engine search steps: (depth, time cap in ms). Each step shows a result, deeper ones follow.
const STEPS: [(u32, u32); 5] = [(10, 150), (14, 400), (18, 1000), (22, 2500), (26, 5000)];

struct EngineJob {
    fen: String,
    white: bool,
    seq: u64,
}

/// What the engine found for one request.
#[derive(Clone)]
struct EngineOut {
    seq: u64,
    depth: u32,
    lines: Result<Vec<EngineLine>, String>,
}

struct EngineWorker {
    tx: mpsc::Sender<EngineJob>,
    busy: Arc<AtomicBool>,
}

/// Engine processes still running (an abandoned one quits after its current search step).
static LIVE_ENGINES: AtomicUsize = AtomicUsize::new(0);
/// Never run more Stockfish processes than this at once.
const MAX_ENGINES: usize = 2;

struct Chapter {
    name: String,
    pgn: String,
}

struct OpenStudy {
    id: String,
    name: String,
    chapters: Vec<Chapter>,
    chapter: Option<usize>,
}

pub(super) struct ExploreUi {
    tree: Tree,
    cur: usize,
    flipped: bool,
    tab: Tab,
    db: Db,
    player_color: Color,
    prefs_loaded: bool,
    field: Option<Field>,
    fen_text: String,
    study_text: String,
    /// A short message under the actions: (text, is an error).
    note: Option<(String, bool)>,
    /// Where the analysis came from ("Study: ...", "From your review").
    source: Option<String>,

    engine_on: bool,
    lines: usize,
    worker: Option<EngineWorker>,
    engine_gen: Arc<AtomicU64>,
    engine_slot: Arc<Mutex<Option<EngineOut>>>,
    engine_shown: Option<EngineOut>,
    polling: bool,

    /// Increases with every position change, so late answers for old positions are ignored.
    pos_gen: u64,
    cloud: HashMap<String, Option<CloudEval>>,
    explorer: HashMap<String, Result<Explorer, String>>,
    tablebase: HashMap<String, Result<Tablebase, String>>,
    loading: HashSet<String>,

    studies: Option<Result<Vec<StudyMeta>, String>>,
    studies_for: String,
    studies_loading: bool,
    /// Increases with every study request, so a late answer can't replace a newer one.
    study_gen: u32,
    study: Option<OpenStudy>,
    study_loading: bool,
    importing: bool,
    game_loading: bool,

    moves_scroll: gpui::ScrollHandle,
    scrolled_to: Option<usize>,
}

impl ExploreUi {
    pub(super) fn new() -> ExploreUi {
        ExploreUi {
            tree: Tree::new(Chess::default()),
            cur: 0,
            flipped: false,
            tab: Tab::Moves,
            db: Db::Masters,
            player_color: Color::White,
            prefs_loaded: false,
            field: None,
            fen_text: String::new(),
            study_text: String::new(),
            note: None,
            source: None,
            engine_on: true,
            lines: 2,
            worker: None,
            engine_gen: Arc::new(AtomicU64::new(0)),
            engine_slot: Arc::new(Mutex::new(None)),
            engine_shown: None,
            polling: false,
            pos_gen: 0,
            cloud: HashMap::new(),
            explorer: HashMap::new(),
            tablebase: HashMap::new(),
            loading: HashSet::new(),
            studies: None,
            studies_for: String::new(),
            studies_loading: false,
            study_gen: 0,
            study: None,
            study_loading: false,
            importing: false,
            game_loading: false,
            moves_scroll: gpui::ScrollHandle::new(),
            scrolled_to: None,
        }
    }

    fn pos(&self) -> &Chess {
        &self.tree.nodes[self.cur].pos
    }

    fn fen(&self) -> String {
        lx::fen_of(self.pos())
    }

    fn explorer_key(&self, user: &str) -> String {
        match self.db {
            Db::Player => format!(
                "player|{}|{}|{}",
                user.to_lowercase(),
                if self.player_color == Color::White { "w" } else { "b" },
                self.fen()
            ),
            db => format!("{}|{}", db.key(), self.fen()),
        }
    }
}

/// Starts a Stockfish worker thread. It analyses each job in deepening steps, stops early when a
/// newer request arrives, and quits when its sender is dropped.
fn spawn_worker(seq: Arc<AtomicU64>, slot: Arc<Mutex<Option<EngineOut>>>) -> EngineWorker {
    let (tx, rx) = mpsc::channel::<EngineJob>();
    let busy = Arc::new(AtomicBool::new(false));
    let b = busy.clone();
    LIVE_ENGINES.fetch_add(1, Ordering::Relaxed);
    std::thread::spawn(move || {
        struct Live;
        impl Drop for Live {
            fn drop(&mut self) {
                LIVE_ENGINES.fetch_sub(1, Ordering::Relaxed);
            }
        }
        let _live = Live;
        let threads = engine::worker_count().min(8);
        let mut engine: Option<Engine> = None;
        let mut next: Option<EngineJob> = None;
        loop {
            let job = match next.take() {
                Some(j) => j,
                None => match rx.recv() {
                    Ok(j) => j,
                    Err(_) => return,
                },
            };
            b.store(true, Ordering::Relaxed);
            if engine.is_none() {
                match Engine::start(threads, 128) {
                    Ok(e) => engine = Some(e),
                    Err(e) => {
                        if seq.load(Ordering::Relaxed) == job.seq {
                            *slot.lock().unwrap() = Some(EngineOut { seq: job.seq, depth: 0, lines: Err(e) });
                        }
                        b.store(false, Ordering::Relaxed);
                        continue;
                    }
                }
            }
            for (depth, ms) in STEPS {
                if seq.load(Ordering::Relaxed) != job.seq {
                    break;
                }
                match rx.try_recv() {
                    Ok(j) => {
                        next = Some(j);
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => return,
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                let Some(e) = engine.as_mut() else { break };
                match e.analyse(&job.fen, job.white, depth, ms) {
                    Ok(lines) => {
                        if seq.load(Ordering::Relaxed) == job.seq {
                            *slot.lock().unwrap() = Some(EngineOut { seq: job.seq, depth, lines: Ok(lines) });
                        }
                    }
                    Err(err) => {
                        engine = None;
                        if seq.load(Ordering::Relaxed) == job.seq {
                            *slot.lock().unwrap() = Some(EngineOut { seq: job.seq, depth: 0, lines: Err(err) });
                        }
                        break;
                    }
                }
            }
            b.store(false, Ordering::Relaxed);
        }
    });
    EngineWorker { tx, busy }
}

/// An engine line as SAN with move numbers, and its first move.
fn pv_text(pos: &Chess, pv: &[String], max: usize) -> (String, Option<Move>) {
    let mut p = pos.clone();
    let mut out: Vec<String> = Vec::new();
    let mut first = None;
    for (i, u) in pv.iter().take(max).enumerate() {
        let Some(m) = u.parse::<UciMove>().ok().and_then(|x| x.to_move(&p).ok()) else { break };
        if i == 0 {
            first = Some(m);
        }
        if let Some(n) = lx::move_number(&p, i == 0) {
            out.push(n);
        }
        out.push(SanPlus::from_move_and_play_unchecked(&mut p, m).to_string());
    }
    (out.join(" "), first)
}

fn uci_to_move(pos: &Chess, uci: &str) -> Option<Move> {
    uci.parse::<UciMove>().ok()?.to_move(pos).ok()
}

fn fmt_count(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 10_000 => format!("{}k", n / 1000),
        n if n >= 1_000 => format!("{:.1}k", n as f64 / 1e3),
        n => n.to_string(),
    }
}

fn ago(ms: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let days = (now - ms).max(0) / 86_400_000;
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        d if d < 60 => format!("{d} days ago"),
        d if d < 730 => format!("{} months ago", d / 30),
        d => format!("{} years ago", d / 365),
    }
}

/// One piece of the move list.
enum Tok {
    Num(String),
    Move(usize),
    Comment(String),
    Open,
    Close,
}

fn push_move(tree: &Tree, id: usize, force: bool, out: &mut Vec<Tok>) {
    let parent = tree.nodes[id].parent.unwrap_or(0);
    if let Some(n) = lx::move_number(&tree.nodes[parent].pos, force) {
        out.push(Tok::Num(n));
    }
    out.push(Tok::Move(id));
    if !tree.nodes[id].comment.is_empty() {
        out.push(Tok::Comment(tree.nodes[id].comment.clone()));
    }
}

/// A variation written inline, its own sub-variations in parentheses.
fn inline_line(tree: &Tree, first: usize, out: &mut Vec<Tok>) {
    push_move(tree, first, true, out);
    let mut node = first;
    let mut force = !tree.nodes[first].comment.is_empty();
    loop {
        let ch = &tree.nodes[node].children;
        let Some(&main) = ch.first() else { break };
        push_move(tree, main, force, out);
        force = !tree.nodes[main].comment.is_empty();
        for &v in &ch[1..] {
            out.push(Tok::Open);
            inline_line(tree, v, out);
            out.push(Tok::Close);
            force = true;
        }
        node = main;
    }
}

/// The move list as blocks: main-line pieces, and an indented block per variation.
fn move_blocks(tree: &Tree) -> Vec<(bool, Vec<Tok>)> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    if !tree.nodes[0].comment.is_empty() {
        cur.push(Tok::Comment(tree.nodes[0].comment.clone()));
    }
    let mut node = 0;
    let mut force = true;
    loop {
        let ch = &tree.nodes[node].children;
        let Some(&main) = ch.first() else { break };
        push_move(tree, main, force, &mut cur);
        force = !tree.nodes[main].comment.is_empty();
        if ch.len() > 1 {
            out.push((false, std::mem::take(&mut cur)));
            for &v in &ch[1..] {
                let mut t = Vec::new();
                inline_line(tree, v, &mut t);
                out.push((true, t));
            }
            force = true;
        }
        node = main;
    }
    if !cur.is_empty() {
        out.push((false, cur));
    }
    out
}

fn shape_color(c: char) -> u32 {
    match c {
        'R' => th().loss,
        'Y' => th().brass,
        'B' => th().draw,
        _ => th().win,
    }
}

impl ChessApp {
    pub(super) fn open_explore(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Analysis;
        self.board.reset();
        if !self.explore.prefs_loaded {
            self.explore.prefs_loaded = true;
            let engine_on = self.pref("explore.engine") != Some("off");
            let lines = self.pref("explore.lines").and_then(|v| v.parse().ok()).unwrap_or(2usize).clamp(1, 2);
            let db = Db::from_key(self.pref("explore.db").unwrap_or(""));
            let black = self.pref("explore.player_color") == Some("black");
            let ex = &mut self.explore;
            ex.engine_on = engine_on;
            ex.lines = lines;
            ex.db = db;
            ex.player_color = if black { Color::Black } else { Color::White };
            ex.study_text = self.cfg.lichess_username.clone();
        }
        self.ex_changed(cx);
        cx.notify();
    }

    // ----- position changes ------------------------------------------------

    fn ex_goto(&mut self, id: usize, cx: &mut Context<Self>) {
        if id < self.explore.tree.nodes.len() && id != self.explore.cur {
            self.explore.cur = id;
            self.explore.note = None;
            self.board.reset();
            self.ex_changed(cx);
        }
        cx.notify();
    }

    fn ex_play(&mut self, m: Move, cx: &mut Context<Self>) {
        let cur = self.explore.cur;
        let id = self.explore.tree.play(cur, m);
        self.ex_goto(id, cx);
    }

    fn ex_play_uci(&mut self, uci: &str, cx: &mut Context<Self>) {
        if let Some(m) = uci_to_move(self.explore.pos(), uci) {
            self.ex_play(m, cx);
        }
    }

    /// The shown position changed: ask the engine and, after a short pause, the Lichess services.
    fn ex_changed(&mut self, cx: &mut Context<Self>) {
        self.explore.pos_gen += 1;
        self.explore.field = None;
        // Old engine results no longer apply.
        self.explore.engine_gen.fetch_add(1, Ordering::Relaxed);
        self.explore.engine_shown = None;
        // Wait until the position stays put a moment, so stepping quickly doesn't start searches.
        let generation = self.explore.pos_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(160)).await;
            let _ = this.update(cx, |t, cx| {
                if t.explore.pos_gen == generation && matches!(t.screen, Screen::Analysis) {
                    t.ex_engine_request(cx);
                    t.ex_fetch(cx);
                }
            });
        })
        .detach();
    }

    fn ex_engine_request(&mut self, cx: &mut Context<Self>) {
        let ex = &mut self.explore;
        let seq = ex.engine_gen.fetch_add(1, Ordering::Relaxed) + 1;
        ex.engine_shown = None;
        let pos = ex.pos().clone();
        if !ex.engine_on || review::terminal_eval(&pos).is_some() {
            return;
        }
        let job = EngineJob { fen: lx::fen_of(&pos), white: pos.turn() == Color::White, seq };
        let reuse = ex.worker.as_ref().is_some_and(|w| {
            !w.busy.load(Ordering::Relaxed) || LIVE_ENGINES.load(Ordering::Relaxed) >= MAX_ENGINES
        });
        if !reuse {
            // A busy engine finishes its current step and quits; a fresh one starts at once.
            ex.worker = Some(spawn_worker(ex.engine_gen.clone(), ex.engine_slot.clone()));
        }
        if let Some(w) = &ex.worker {
            if w.tx.send(job).is_err() {
                ex.worker = None;
            }
        }
        self.ex_ensure_poll(cx);
    }

    fn ex_stop_engine(&mut self) {
        self.explore.engine_gen.fetch_add(1, Ordering::Relaxed);
        self.explore.worker = None;
        self.explore.engine_shown = None;
    }

    fn ex_ensure_poll(&mut self, cx: &mut Context<Self>) {
        if self.explore.polling {
            return;
        }
        self.explore.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let keep = this.update(cx, |t, cx| t.ex_tick(cx)).unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    /// Picks up engine results; stops the engine once the user leaves the screen.
    fn ex_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(self.screen, Screen::Analysis) || !self.explore.engine_on {
            self.ex_stop_engine();
            self.explore.polling = false;
            return false;
        }
        let seq = self.explore.engine_gen.load(Ordering::Relaxed);
        let out = self.explore.engine_slot.lock().unwrap().take();
        if let Some(o) = out {
            if o.seq == seq {
                self.explore.engine_shown = Some(o);
                cx.notify();
            }
        }
        true
    }

    /// Cloud eval, explorer or tablebase for the shown position (cached).
    fn ex_fetch(&mut self, cx: &mut Context<Self>) {
        let fen = self.explore.fen();
        let pos = self.explore.pos().clone();
        let over = review::terminal_eval(&pos).is_some();

        if !over && !self.explore.cloud.contains_key(&fen) && self.explore.loading.insert(format!("cloud|{fen}")) {
            let f = fen.clone();
            self.in_background(cx, move || lx::fetch_cloud_eval(&f, 2), move |t, r, _| {
                t.explore.loading.remove(&format!("cloud|{fen}"));
                // A failed request is asked again later; only a real answer is kept.
                if let Ok(c) = r {
                    t.explore.cloud.insert(fen, c);
                }
            });
        }
        if self.explore.tab != Tab::Explorer || over {
            return;
        }
        let fen = self.explore.fen();
        if lx::tablebase_covers(&pos) {
            let key = format!("tb|{fen}");
            if self.explore.tablebase.get(&fen).is_none_or(|r| r.is_err()) && self.explore.loading.insert(key.clone()) {
                let f = fen.clone();
                self.in_background(cx, move || lx::fetch_tablebase(&f), move |t, r, _| {
                    t.explore.loading.remove(&key);
                    t.explore.tablebase.insert(fen, r);
                });
            }
            return;
        }
        let user = self.cfg.lichess_username.clone();
        let key = self.explore.explorer_key(&user);
        if self.explore.explorer.get(&key).is_some_and(|r| r.is_ok()) || self.explore.loading.contains(&key) {
            return;
        }
        if self.explore.db != Db::Masters && self.token.is_none() {
            return;
        }
        let src = match self.explore.db {
            Db::Masters => ExpSource::Masters,
            Db::Lichess => ExpSource::Lichess,
            Db::Player => {
                if user.is_empty() {
                    self.explore.explorer.insert(
                        key,
                        Err("Sign in to Lichess (Accounts) to see the openings you play.".into()),
                    );
                    return;
                }
                ExpSource::Player(user, self.explore.player_color)
            }
        };
        self.explore.loading.insert(key.clone());
        let root = lx::fen_of(self.explore.tree.root_pos());
        let play = self.explore.tree.path_uci(self.explore.cur);
        let token = self.token.clone();
        self.in_background(cx, move || lx::fetch_explorer(&src, &root, &play, token.as_deref()), move |t, r, _| {
            t.explore.loading.remove(&key);
            t.explore.explorer.insert(key, r);
        });
    }

    // ----- loading games -----------------------------------------------------

    /// Replaces the analysis with `tree`, keeping the shown position when the new game reaches it.
    fn ex_load_tree(&mut self, tree: Tree, source: Option<String>, keep_path: bool, cx: &mut Context<Self>) {
        let path = if keep_path { self.explore.tree.path_uci(self.explore.cur) } else { Vec::new() };
        let ex = &mut self.explore;
        ex.tree = tree;
        ex.cur = 0;
        for u in &path {
            let next = ex.tree.nodes[ex.cur].children.iter().copied().find(|&c| {
                ex.tree.nodes[c].mv.map(|m| UciMove::from_move(m, shakmaty::CastlingMode::Standard).to_string()).as_deref()
                    == Some(u.as_str())
            });
            match next {
                Some(c) => ex.cur = c,
                None => break,
            }
        }
        ex.source = source;
        ex.scrolled_to = None;
        if let Some(o) = ex.tree.header("Orientation") {
            ex.flipped = o == "black";
        }
        self.board.reset();
        self.ex_changed(cx);
        cx.notify();
    }

    fn ex_load_pgn_text(&mut self, text: &str, source: Option<String>, cx: &mut Context<Self>) -> Result<(), String> {
        let first = lx::split_pgn_games(text).into_iter().next().unwrap_or_default();
        let tree = lx::parse_pgn_tree(&first)?;
        if tree.nodes.len() == 1 && tree.headers.is_empty() && tree.nodes[0].comment.is_empty() {
            return Err("No moves found in that text.".into());
        }
        self.ex_load_tree(tree, source, false, cx);
        Ok(())
    }

    fn ex_set_note(&mut self, text: impl Into<String>, error: bool) {
        self.explore.note = Some((text.into(), error));
    }

    /// Cmd+V or Ctrl+V: a FEN sets up the position, a PGN loads the game.
    fn ex_paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            self.ex_set_note("The clipboard has no text. Copy a FEN or a PGN first.", true);
            cx.notify();
            return;
        };
        let t = text.trim();
        if !t.contains('[') && !t.contains('.') && t.contains('/') {
            match lx::parse_fen(t) {
                Ok(pos) => {
                    self.ex_load_tree(Tree::new(pos), None, false, cx);
                    self.ex_set_note("Position set up from the FEN.", false);
                }
                Err(e) => self.ex_set_note(e, true),
            }
        } else {
            match self.ex_load_pgn_text(t, Some("Pasted game".into()), cx) {
                Ok(()) => self.ex_set_note("Game loaded. Step through it with the arrow keys.", false),
                Err(e) => self.ex_set_note(format!("Could not read that as a FEN or PGN. {e}"), true),
            }
        }
        cx.notify();
    }

    fn ex_copy(&mut self, pgn: bool, cx: &mut Context<Self>) {
        let text = if pgn { lx::write_pgn(&self.explore.tree) } else { self.explore.fen() };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.ex_set_note(if pgn { "PGN copied." } else { "FEN copied." }, false);
        cx.notify();
    }

    fn ex_reset(&mut self, cx: &mut Context<Self>) {
        self.ex_load_tree(Tree::new(Chess::default()), None, false, cx);
        self.explore.note = None;
    }

    fn ex_apply_fen(&mut self, cx: &mut Context<Self>) {
        match lx::parse_fen(&self.explore.fen_text) {
            Ok(pos) => {
                self.ex_load_tree(Tree::new(pos), None, false, cx);
                self.ex_set_note("Position set up from the FEN.", false);
            }
            Err(e) => self.ex_set_note(e, true),
        }
        cx.notify();
    }

    fn ex_open_game(&mut self, id: String, masters: bool, cx: &mut Context<Self>) {
        if self.explore.game_loading {
            return;
        }
        self.explore.game_loading = true;
        let token = self.token.clone();
        self.in_background(
            cx,
            move || {
                if masters { lx::masters_pgn(&id, token.as_deref()) } else { lx::lichess_game_pgn(&id, token.as_deref()) }
            },
            move |t, r, cx| {
                t.explore.game_loading = false;
                let r = r.and_then(|pgn| {
                    let tree = lx::parse_pgn_tree(&pgn)?;
                    let w = tree.header("White").unwrap_or("?").to_string();
                    let b = tree.header("Black").unwrap_or("?").to_string();
                    t.ex_load_tree(tree, Some(format!("{w} – {b}")), true, cx);
                    Ok(())
                });
                match r {
                    Ok(()) => {
                        t.explore.tab = Tab::Moves;
                        t.ex_set_note("Game loaded at this position.", false);
                    }
                    Err(e) => t.ex_set_note(format!("Could not open that game. {e}"), true),
                }
            },
        );
        cx.notify();
    }

    // ----- studies -------------------------------------------------------------

    /// Another account is active: its studies and opening tree replace the old one's. The board stays.
    pub(super) fn explore_account_changed(&mut self, cx: &mut Context<Self>) {
        let ex = &mut self.explore;
        ex.studies = None;
        ex.studies_loading = false;
        ex.study = None;
        ex.study_loading = false;
        ex.importing = false;
        ex.study_text = self.cfg.lichess_username.clone();
        if matches!(self.screen, Screen::Analysis) {
            match self.explore.tab {
                Tab::Studies if !self.cfg.lichess_username.is_empty() => self.ex_find_studies(cx),
                Tab::Explorer => self.ex_fetch(cx),
                _ => {}
            }
        }
    }

    fn ex_find_studies(&mut self, cx: &mut Context<Self>) {
        let text = self.explore.study_text.trim().to_string();
        self.explore.field = None;
        // Only a link is a study: an 8-letter username looks like a study id.
        self.explore.study_gen += 1;
        self.explore.study_loading = false;
        if let Some(id) = lx::study_id_from(&text).filter(|_| text.contains("study/")) {
            self.ex_open_study(id, String::new(), cx);
            return;
        }
        let user = if text.is_empty() { self.cfg.lichess_username.clone() } else { text };
        if user.is_empty() {
            self.ex_set_note("Type a Lichess username or paste a study link.", true);
            cx.notify();
            return;
        }
        self.explore.studies_for = user.clone();
        self.explore.studies_loading = true;
        self.explore.study = None;
        let token = self.token.clone().filter(|_| user.eq_ignore_ascii_case(&self.cfg.lichess_username));
        let who = user.clone();
        self.in_account(cx, move || lx::list_studies(&user, token.as_deref()), move |t, r, _| {
            if t.explore.studies_for != who {
                return;
            }
            t.explore.studies_loading = false;
            t.explore.studies = Some(r);
        });
        cx.notify();
    }

    fn ex_open_study(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.explore.study_loading = true;
        let token = self.token.clone();
        self.explore.study_gen += 1;
        let gen_ = self.explore.study_gen;
        self.in_account(cx, move || lx::study_pgn(&id, token.as_deref()).map(|p| (id, p)), move |t, r, cx| {
            if t.explore.study_gen != gen_ {
                return;
            }
            t.explore.study_loading = false;
            match r {
                Ok((id, pgn)) => {
                    let chapters: Vec<Chapter> = lx::split_pgn_games(&pgn)
                        .into_iter()
                        .enumerate()
                        .map(|(i, g)| Chapter {
                            name: lx::pgn_header(&g, "ChapterName")
                                .or_else(|| lx::pgn_header(&g, "Event"))
                                .unwrap_or_else(|| format!("Chapter {}", i + 1)),
                            pgn: g,
                        })
                        .collect();
                    let name = if name.is_empty() {
                        chapters.first().and_then(|c| lx::pgn_header(&c.pgn, "StudyName")).unwrap_or_else(|| "Study".into())
                    } else {
                        name
                    };
                    if chapters.is_empty() {
                        t.ex_set_note("This study has no chapters you can see.", true);
                    }
                    t.explore.study = Some(OpenStudy { id, name, chapters, chapter: None });
                    t.ex_open_chapter(0, cx);
                }
                Err(e) => t.ex_set_note(format!("Could not open the study. {e}"), true),
            }
        });
        cx.notify();
    }

    fn ex_open_chapter(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(st) = self.explore.study.as_mut() else { return };
        let Some(ch) = st.chapters.get(i) else { return };
        let label = format!("{} · {}", st.name, ch.name);
        match lx::parse_pgn_tree(&ch.pgn) {
            Ok(tree) => {
                st.chapter = Some(i);
                self.explore.note = None;
                self.ex_load_tree(tree, Some(label), false, cx);
            }
            Err(e) => self.ex_set_note(format!("This chapter can't be shown here. {e}"), true),
        }
        cx.notify();
    }

    fn ex_import(&mut self, cx: &mut Context<Self>) {
        let (Some(token), Some(st)) = (self.token.clone(), self.explore.study.as_ref()) else { return };
        if self.explore.importing {
            return;
        }
        self.explore.importing = true;
        let (id, name) = (st.id.clone(), st.name.clone());
        let sid = id.clone();
        let pgn = lx::write_pgn(&self.explore.tree);
        let chapter = match (self.explore.tree.header("White"), self.explore.tree.header("Black")) {
            (Some(w), Some(b)) if w != "?" && b != "?" => format!("{w} - {b}"),
            _ => "Analysis".to_string(),
        };
        self.in_account(cx, move || lx::import_into_study(&token, &id, &pgn, &chapter), move |t, r, cx| {
            t.explore.importing = false;
            match r {
                Ok(names) => {
                    let what = names.first().cloned().unwrap_or_else(|| "a new chapter".into());
                    t.ex_set_note(format!("Added \"{what}\" to {name}."), false);
                    if t.explore.study.as_ref().is_some_and(|s| s.id == sid) {
                        t.ex_reload_study_list(sid, name, cx);
                    }
                }
                Err(e) => t.ex_set_note(format!("Could not add the chapter. {e}"), true),
            }
        });
        cx.notify();
    }

    /// Refreshes the chapter list of the open study without changing the board.
    fn ex_reload_study_list(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let token = self.token.clone();
        self.in_account(cx, move || lx::study_pgn(&id, token.as_deref()).map(|p| (id, p)), move |t, r, _| {
            if let Ok((id, pgn)) = r
                && t.explore.study.as_ref().is_some_and(|s| s.id == id)
            {
                let chapters = lx::split_pgn_games(&pgn)
                    .into_iter()
                    .enumerate()
                    .map(|(i, g)| Chapter {
                        name: lx::pgn_header(&g, "ChapterName").unwrap_or_else(|| format!("Chapter {}", i + 1)),
                        pgn: g,
                    })
                    .collect();
                t.explore.study = Some(OpenStudy { id, name, chapters, chapter: None });
            }
        });
    }

    // ----- hooks used by the board and the app -----------------------------------

    pub(super) fn explore_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        if let Some(f) = self.explore.field {
            let text = match f {
                Field::Fen => &mut self.explore.fen_text,
                Field::Study => &mut self.explore.study_text,
            };
            match ks.key.as_str() {
                "escape" => self.explore.field = None,
                "enter" => match f {
                    Field::Fen => self.ex_apply_fen(cx),
                    Field::Study => self.ex_find_studies(cx),
                },
                "backspace" => {
                    text.pop();
                }
                "v" if os::shortcut(&ks.modifiers) => {
                    if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        *text = t.trim().chars().filter(|c| !c.is_control()).take(120).collect();
                    }
                }
                _ if os::typing(&ks.modifiers) => {
                    if let Some(ch) = &ks.key_char {
                        if ch.chars().all(|c| !c.is_control()) && text.chars().count() < 120 {
                            text.push_str(ch);
                        }
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        let ex = &self.explore;
        match ks.key.as_str() {
            "left" => {
                if let Some(p) = ex.tree.nodes[ex.cur].parent {
                    self.ex_goto(p, cx);
                }
            }
            "right" => {
                if let Some(&c) = ex.tree.nodes[ex.cur].children.first() {
                    self.ex_goto(c, cx);
                }
            }
            "up" | "home" => self.ex_goto(0, cx),
            "down" | "end" => {
                let end = ex.tree.line_end(ex.cur);
                self.ex_goto(end, cx);
            }
            "f" if !os::shortcut(&ks.modifiers) => {
                self.explore.flipped = !self.explore.flipped;
                cx.notify();
            }
            "v" if os::shortcut(&ks.modifiers) => self.ex_paste(cx),
            "escape" => {
                self.board.reset();
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn explore_board_source(&self) -> Option<(Chess, Color)> {
        let pos = self.explore.pos().clone();
        let turn = pos.turn();
        Some((pos, turn))
    }

    pub(super) fn explore_move(&mut self, m: shakmaty::Move, cx: &mut Context<Self>) {
        self.ex_play(m, cx);
    }

    pub(super) fn explore_flipped(&self) -> bool {
        self.explore.flipped
    }

    /// Opens the analysis board on a line of moves from the normal start.
    pub(super) fn explore_line(&mut self, moves: &[Move], flipped: bool, cx: &mut Context<Self>) {
        let ucis: Vec<String> = moves.iter().map(|m| crate::mistakes::uci(*m)).collect();
        self.explore_position_line(Chess::default(), &ucis, flipped, cx);
    }

    /// The position on the analysis board, and which way round it is.
    pub(super) fn explore_here(&self) -> (Chess, bool) {
        (self.explore.tree.nodes[self.explore.cur].pos.clone(), self.explore.flipped)
    }

    /// Opens the analysis board on moves (UCI) played from `start`.
    pub(super) fn explore_position_line(&mut self, start: Chess, moves: &[String], flipped: bool, cx: &mut Context<Self>) {
        let mut tree = Tree::new(start);
        let mut at = 0;
        for u in moves {
            let Some(m) = uci_to_move(&tree.nodes[at].pos, u) else { break };
            at = tree.play(at, m);
        }
        self.open_explore(cx);
        self.ex_load_tree(tree, None, false, cx);
        self.explore.flipped = flipped;
        self.explore.tab = Tab::Moves;
        self.explore.note = None;
        self.ex_goto(at, cx);
    }

    /// From the review screen: open the analysis board at the shown position of the game.
    pub(super) fn explore_from_review(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.review.as_ref() else {
            self.open_explore(cx);
            return;
        };
        let (pgn, k, flipped) = (r.game.pgn.clone(), r.cur, r.flipped);
        let title = format!("{} – {}", r.game.white.username, r.game.black.username);
        let tree = lx::parse_pgn_tree(&pgn).or_else(|_| {
            // Fall back to the review's own reading of the game.
            review::parse_pgn(&pgn).map(|g| {
                let mut t = Tree::new(Chess::default());
                let mut c = 0;
                for m in g.moves {
                    c = t.play(c, m);
                }
                t
            })
        });
        self.open_explore(cx);
        match tree {
            Ok(mut tree) => {
                tree.headers.retain(|(key, _)| key != "Orientation");
                self.ex_load_tree(tree, Some(title), false, cx);
                let at = self.explore.tree.mainline_at(k);
                self.explore.flipped = flipped;
                self.explore.note = None;
                self.ex_goto(at, cx);
            }
            Err(e) => self.ex_set_note(format!("Could not open this game on the board. {e}"), true),
        }
        cx.notify();
    }

    // ----- rendering -----------------------------------------------------------

    /// Evaluation for the bar: local engine when it has a result, else the cloud.
    fn ex_eval(&self) -> Option<Eval> {
        let ex = &self.explore;
        if let Some(e) = review::terminal_eval(ex.pos()) {
            return Some(e);
        }
        if ex.engine_on {
            if let Some(EngineOut { lines: Ok(l), .. }) = &ex.engine_shown {
                if let Some(first) = l.first() {
                    return Some(first.eval);
                }
            }
        }
        ex.cloud.get(&ex.fen()).and_then(|c| c.as_ref()).and_then(|c| c.lines.first()).map(|l| l.eval)
    }

    pub(super) fn render_explore(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let skin = crate::skins::current();
        let ex = &self.explore;
        let node = &ex.tree.nodes[ex.cur];
        let pos = node.pos.clone();
        let flipped = ex.flipped;
        let board_px = 8.0 * sq;

        let mut highlights = Vec::new();
        if let Some(m) = node.mv {
            if let Some(f) = m.from() {
                highlights.push((f, skin.last_from_color()));
            }
            highlights.push((m.to(), skin.last_color()));
        }
        let mut arrows = Vec::new();
        for sh in &node.shapes {
            match sh.to {
                Some(to) => arrows.push(Arrow { from: sh.from, to, color: hex_alpha(shape_color(sh.color), 0.85) }),
                None => highlights.push((sh.from, hex_alpha(shape_color(sh.color), 0.45))),
            }
        }
        // Best moves of the engine (or the cloud when the engine is off).
        let best_lines: Vec<EngineLine> = match (&ex.engine_shown, ex.engine_on) {
            (Some(EngineOut { lines: Ok(l), .. }), true) => l.clone(),
            _ if !ex.engine_on => ex.cloud.get(&ex.fen()).and_then(|c| c.clone()).map(|c| c.lines).unwrap_or_default(),
            _ => Vec::new(),
        };
        for (i, l) in best_lines.iter().take(ex.lines).enumerate() {
            if let Some(m) = l.pv.first().and_then(|u| uci_to_move(&pos, u)) {
                if let Some(f) = m.from() {
                    let to = match m {
                        Move::Castle { king, rook } => {
                            let file = if rook.file() > king.file() { File::G } else { File::C };
                            Square::from_coords(file, king.rank())
                        }
                        _ => m.to(),
                    };
                    arrows.push(Arrow { from: f, to, color: hex_alpha(th().brass, if i == 0 { 0.85 } else { 0.4 }) });
                }
            }
        }
        let eval = self.ex_eval().unwrap_or(Eval::Cp(0));
        let board = self.board_el(
            BoardSpec { pos: &pos, flipped, s: sq, highlights, badge_at: None, arrows, input: Some(BoardKind::Analysis), coords: None, pieces: None },
            cx,
        );

        let ex = &self.explore;
        let white = pos.turn() == Color::White;
        let status = if pos.is_checkmate() {
            format!("Checkmate · {} wins", if white { "Black" } else { "White" })
        } else if pos.is_stalemate() {
            "Stalemate".into()
        } else {
            format!("{} to move", if white { "White" } else { "Black" })
        };
        let opening = ex
            .explorer
            .get(&format!("masters|{}", ex.fen()))
            .or_else(|| ex.explorer.get(&format!("lichess|{}", ex.fen())))
            .and_then(|r| r.as_ref().ok())
            .and_then(|e| e.opening.clone())
            .map(|(eco, name)| format!("{eco} {name}"))
            .or_else(|| ex.tree.header("Opening").filter(|o| *o != "?").map(str::to_string));
        let top = div()
            .h(u(44.))
            .w(u(board_px))
            .flex()
            .items_center()
            .gap(u(10.))
            .child(
                div()
                    .size(u(14.))
                    .flex_shrink_0()
                    .rounded(round_r())
                    .border(bw())
                    .border_color(rgb(th().line))
                    .bg(rgb(if white { 0xf3eee2 } else { 0x232a3d })),
            )
            .child(div().flex_shrink_0().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(status))
            .children(opening.map(|o| div().min_w_0().truncate().text_size(u(13.)).text_color(rgb(th().muted)).child(o)))
            .child(div().flex_1())
            .children(ex.source.clone().map(|s| {
                div().max_w(u(260.)).truncate().text_size(u(12.)).text_color(rgb(th().faint)).child(s)
            }));

        let nav = |id: &'static str, label: &'static str| button(id, label, false).w(u(44.)).px_0().text_size(u(17.));
        let nav_row = div()
            .pl(u(22.))
            .pt(u(10.))
            .flex()
            .gap(u(8.))
            .child(nav("ex-first", "«").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_goto(0, cx))))
            .child(nav("ex-prev", "‹").on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                if let Some(p) = t.explore.tree.nodes[t.explore.cur].parent {
                    t.ex_goto(p, cx);
                }
            })))
            .child(nav("ex-next", "›").on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                if let Some(&c) = t.explore.tree.nodes[t.explore.cur].children.first() {
                    t.ex_goto(c, cx);
                }
            })))
            .child(nav("ex-last", "»").on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                let end = t.explore.tree.line_end(t.explore.cur);
                t.ex_goto(end, cx);
            })))
            .child(div().flex_1())
            .child(button("ex-play-on", "Play on from here", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                let (pos, flipped) = (t.explore.pos().clone(), t.explore.flipped);
                t.offline_from(pos, !flipped, cx);
            })))
            .child(button("ex-flip", "Flip board", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.flipped = !t.explore.flipped;
                cx.notify();
            })));

        let board_col = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(div().pl(u(22.)).child(top))
            .child(div().flex().gap(u(12.)).child(eval_bar(eval, flipped, board_px)).child(board))
            .child(nav_row);

        let engine_card = self.ex_engine_card(cx);
        let ex = &self.explore;
        let tab = ex.tab;
        let tabs = shell::seg_box()
            .child(shell::seg_button("ex-tab-moves".into(), "Moves", tab == Tab::Moves).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.tab = Tab::Moves;
                t.explore.field = None;
                t.explore.scrolled_to = None;
                cx.notify();
            })))
            .child(shell::seg_button("ex-tab-explorer".into(), "Explorer", tab == Tab::Explorer).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.tab = Tab::Explorer;
                t.explore.field = None;
                t.ex_fetch(cx);
                cx.notify();
            })))
            .child(shell::seg_button("ex-tab-studies".into(), "Studies", tab == Tab::Studies).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.tab = Tab::Studies;
                t.explore.field = None;
                if t.explore.studies.is_none() && !t.explore.studies_loading && t.explore.study.is_none() && !t.cfg.lichess_username.is_empty() {
                    t.explore.study_text = t.cfg.lichess_username.clone();
                    t.ex_find_studies(cx);
                }
                cx.notify();
            })));
        let body = match tab {
            Tab::Moves => self.ex_moves_tab(cx),
            Tab::Explorer => self.ex_explorer_tab(cx),
            Tab::Studies => self.ex_studies_tab(cx),
        };
        let note = self.explore.note.clone().map(|(t, err)| {
            div().text_size(u(12.)).text_color(rgb(if err { th().loss } else { th().muted })).child(t)
        });

        let side = div()
            .w(u(380.))
            .flex_shrink_0()
            .h(u(board_px + 44. + 54.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(engine_card)
            .child(tabs)
            .child(card().flex_1().min_h_0().flex().flex_col().overflow_hidden().child(body))
            .children(note);

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .justify_center()
            .gap(u(28.))
            .px(u(24.))
            .pt(u(4.))
            .child(board_col)
            .child(side)
    }

    fn ex_engine_card(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let ex = &self.explore;
        let pos = ex.pos().clone();
        let fen = ex.fen();
        let cloud = ex.cloud.get(&fen).and_then(|c| c.clone());
        let over = review::terminal_eval(&pos);
        let eval_label = self.ex_eval().map(|e| e.label()).unwrap_or_else(|| "–".into());

        let (status, lines, err): (String, Vec<EngineLine>, Option<String>) = if over.is_some() {
            ("Game over".into(), Vec::new(), None)
        } else if ex.engine_on {
            match &ex.engine_shown {
                Some(EngineOut { lines: Ok(l), depth, .. }) => (format!("Stockfish · depth {depth}"), l.clone(), None),
                Some(EngineOut { lines: Err(e), .. }) => ("Stockfish".into(), Vec::new(), Some(e.clone())),
                None => ("Stockfish · thinking…".into(), Vec::new(), None),
            }
        } else if let Some(c) = &cloud {
            (format!("Lichess cloud · depth {}", c.depth), c.lines.clone(), None)
        } else if ex.loading.contains(&format!("cloud|{fen}")) {
            ("Lichess cloud · looking…".into(), Vec::new(), None)
        } else {
            ("Engine off".into(), Vec::new(), None)
        };

        let on = ex.engine_on;
        let n_lines = ex.lines;
        let head = div()
            .flex()
            .items_center()
            .gap(u(10.))
            .child(shell::switch("ex-engine", on).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.engine_on = !t.explore.engine_on;
                t.set_pref("explore.engine", if t.explore.engine_on { "on" } else { "off" });
                if t.explore.engine_on {
                    t.ex_engine_request(cx);
                } else {
                    t.ex_stop_engine();
                }
                t.ex_fetch(cx);
                cx.notify();
            })))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .child(div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).truncate().child(status))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(8.))
                            .child(div().flex_1().min_w_0().text_size(u(11.)).text_color(rgb(th().muted)).child(if on {
                                format!("Local analysis on {}", os::HERE)
                            } else {
                                "Stored Lichess evaluation, when there is one".to_string()
                            }))
                            .child(div().flex_shrink_0().text_size(u(11.)).text_color(rgb(th().muted)).child("Lines"))
                            .child(
                                shell::seg_box()
                                    .flex_shrink_0()
                                    .child(shell::seg_button("ex-l1".into(), "1", n_lines == 1).px(u(8.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                                        t.explore.lines = 1;
                                        t.set_pref("explore.lines", "1");
                                        cx.notify();
                                    })))
                                    .child(shell::seg_button("ex-l2".into(), "2", n_lines == 2).px(u(8.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                                        t.explore.lines = 2;
                                        t.set_pref("explore.lines", "2");
                                        cx.notify();
                                    }))),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .min_w(u(64.))
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .font_family(title_font())
                    .text_size(u(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(eval_label),
            );

        let mut body = div().flex().flex_col().gap(u(4.));
        for (i, l) in lines.iter().take(n_lines).enumerate() {
            let (text, first) = pv_text(&pos, &l.pv, 12);
            let row = div()
                .id(("ex-pv", i))
                .flex()
                .items_center()
                .gap(u(8.))
                .h(u(26.))
                .px(u(6.))
                .rounded(rad(6.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(th().raised)))
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    if let Some(m) = first {
                        t.ex_play(m, cx);
                    }
                }))
                .child(
                    div()
                        .w(u(50.))
                        .flex_shrink_0()
                        .text_size(u(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(th().brass))
                        .child(l.eval.label()),
                )
                .child(div().flex_1().min_w_0().truncate().text_size(u(13.)).child(text));
            body = body.child(row);
        }
        if let Some(e) = err {
            body = body.child(div().text_size(u(12.)).text_color(rgb(th().loss)).child(e));
        } else if lines.is_empty() && over.is_none() && !on && cloud.is_none() && !ex.loading.contains(&format!("cloud|{fen}")) {
            body = body.child(
                div()
                    .text_size(u(12.))
                    .text_color(rgb(th().muted))
                    .child("Lichess has no stored evaluation here. Turn on Stockfish to analyse this position."),
            );
        }
        if on && over.is_none() {
            if let Some(c) = &cloud {
                if let Some(l) = c.lines.first() {
                    body = body.child(
                        div()
                            .px(u(6.))
                            .text_size(u(11.))
                            .text_color(rgb(th().faint))
                            .child(format!("Lichess cloud: {} at depth {}", l.eval.label(), c.depth)),
                    );
                }
            }
        }
        card().p(u(12.)).flex().flex_col().gap(u(8.)).child(head).child(body)
    }

    fn ex_moves_tab(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let ex = &mut self.explore;
        let cur = ex.cur;
        let blocks = move_blocks(&ex.tree);
        let cur_block = blocks.iter().position(|(_, toks)| toks.iter().any(|t| matches!(t, Tok::Move(id) if *id == cur)));
        if ex.scrolled_to != Some(cur) {
            if let Some(b) = cur_block {
                ex.moves_scroll.scroll_to_item(b);
            }
            ex.scrolled_to = Some(cur);
        }
        let ex = &self.explore;
        let tree = &ex.tree;
        let mut list = div()
            .id("ex-moves")
            .track_scroll(&ex.moves_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(u(4.))
            .p(u(10.));
        if blocks.is_empty() {
            list = list.child(
                div()
                    .text_size(u(13.))
                    .text_color(rgb(th().muted))
                    .child(format!("Move the pieces to start. Paste a FEN or PGN with {} to set up a position or load a game.", os::PASTE)),
            );
        }
        for (variation, toks) in blocks {
            let mut row = div().flex().flex_wrap().items_center().gap(u(2.));
            if variation {
                row = row.ml(u(10.)).pl(u(10.)).border_l_2().border_color(rgb(th().line));
            }
            for tok in toks {
                row = match tok {
                    Tok::Num(n) => row.child(
                        div().pl(u(4.)).text_size(u(13.)).text_color(rgb(th().faint)).child(n),
                    ),
                    Tok::Open => row.child(div().text_size(u(13.)).text_color(rgb(th().faint)).child("(")),
                    Tok::Close => row.child(div().text_size(u(13.)).text_color(rgb(th().faint)).child(")")),
                    Tok::Comment(c) => row.child(
                        div().w_full().py(u(2.)).text_size(u(12.)).italic().text_color(rgb(th().muted)).child(c),
                    ),
                    Tok::Move(id) => {
                        let n = &tree.nodes[id];
                        let active = id == cur;
                        let cell = div()
                            .id(("ex-mv", id))
                            .px(u(5.))
                            .h(u(24.))
                            .flex()
                            .items_center()
                            .rounded(rad(5.))
                            .cursor_pointer()
                            .text_size(if variation { u(13.) } else { u(14.) })
                            .font_weight(if variation { FontWeight::NORMAL } else { FontWeight::SEMIBOLD })
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.ex_goto(id, cx)))
                            .child(format!("{}{}", n.san, n.glyph));
                        row.child(if active {
                            cell.bg(hex_alpha(th().brass, 0.2)).text_color(rgb(th().brass_hi))
                        } else {
                            cell.text_color(rgb(if variation { th().muted } else { th().text })).hover(|s| s.bg(rgb(th().raised)))
                        })
                    }
                };
            }
            list = list.child(row);
        }

        let node = &tree.nodes[cur];
        let comment = (!node.comment.is_empty()).then(|| {
            div()
                .mx(u(10.))
                .p(u(10.))
                .rounded(rad(8.))
                .bg(rgb(th().raised))
                .text_size(u(13.))
                .child(node.comment.clone())
        });
        let variation_actions = (cur != 0).then(|| {
            let mut r = div().flex().gap(u(6.));
            if !tree.on_mainline(cur) {
                r = r.child(button("ex-promote", "Make main line", false).h(u(28.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    let cur = t.explore.cur;
                    t.explore.tree.promote(cur);
                    cx.notify();
                })));
            }
            r.child(button("ex-delete", "Delete from here", false).h(u(28.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                let cur = t.explore.cur;
                let p = t.explore.tree.delete(cur);
                t.ex_goto(p, cx);
            })))
        });

        // Lines from the normal start can go into your openings.
        let save_line = (cur != 0 && *tree.root_pos() == Chess::default()).then(|| {
            let b = |id: &'static str, label: &'static str, c: Color| {
                button(id, label, false).h(u(28.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    let tree = &t.explore.tree;
                    let moves: Vec<Move> = tree.path(t.explore.cur).into_iter().filter_map(|i| tree.nodes[i].mv).collect();
                    let text = t.save_opening_line(c, &moves);
                    t.ex_set_note(text, false);
                    cx.notify();
                }))
            };
            div()
                .flex()
                .items_center()
                .gap(u(6.))
                .child(div().flex_1().text_size(u(12.)).text_color(rgb(th().muted)).child("Save this line to your openings"))
                .child(b("ex-save-w", "As White", Color::White))
                .child(b("ex-save-b", "As Black", Color::Black))
        });

        let fen_active = ex.field == Some(Field::Fen);
        let fen_shown = if fen_active { ex.fen_text.clone() } else { ex.fen() };
        let fen_field = div()
            .id("ex-fen")
            .flex_1()
            .min_w_0()
            .h(u(32.))
            .px(u(10.))
            .flex()
            .items_center()
            .rounded(rad(8.))
            .bg(rgb(th().surface))
            .border(bw())
            .border_color(rgb(if fen_active { th().brass } else { th().line }))
            .cursor_text()
            .text_size(u(11.))
            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.field = Some(Field::Fen);
                t.explore.fen_text.clear();
                cx.notify();
            }))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(if fen_active && fen_shown.is_empty() { th().muted } else { th().text }))
                    .child(if fen_active && fen_shown.is_empty() { "Paste or type a FEN, then Enter".to_string() } else { fen_shown }),
            )
            .children(fen_active.then(|| div().w(u(2.)).h(u(16.)).ml(u(1.)).flex_shrink_0().bg(rgb(th().brass))));

        let tools = div()
            .p(u(10.))
            .border_t_1()
            .border_color(rgb(th().line))
            .flex()
            .flex_col()
            .gap(u(8.))
            .child(
                div()
                    .flex()
                    .gap(u(6.))
                    .child(fen_field)
                    .child(button("ex-copy-fen", "Copy FEN", false).h(u(32.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_copy(false, cx)))),
            )
            .child(
                div()
                    .flex()
                    .gap(u(6.))
                    .child(button("ex-copy-pgn", "Copy PGN", false).h(u(30.)).flex_1().on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_copy(true, cx))))
                    .child(button("ex-paste", "Paste FEN or PGN", false).h(u(30.)).flex_1().on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_paste(cx))))
                    .child(button("ex-reset", "Reset", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_reset(cx)))),
            );

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(list)
            .children(comment)
            .children(variation_actions.map(|r| div().px(u(10.)).pt(u(8.)).child(r)))
            .children(save_line.map(|r| div().px(u(10.)).pt(u(8.)).child(r)))
            .child(tools)
    }

    fn ex_explorer_tab(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let ex = &self.explore;
        let pos = ex.pos().clone();
        let fen = ex.fen();
        let muted = |t: String| div().text_size(u(13.)).text_color(rgb(th().muted)).child(t);

        if review::terminal_eval(&pos).is_some() {
            return div().p(u(16.)).child(muted("The game is over in this position.".into()));
        }

        // ----- tablebase -----
        if lx::tablebase_covers(&pos) {
            let mut out = div().flex_1().min_h_0().flex().flex_col();
            let head = div()
                .p(u(12.))
                .border_b_1()
                .border_color(rgb(th().line))
                .child(div().font_family(title_font()).text_size(u(17.)).font_weight(FontWeight::BOLD).child("Endgame tablebase"));
            out = out.child(head);
            match ex.tablebase.get(&fen) {
                None => return out.child(div().p(u(14.)).child(muted("Asking the Lichess tablebase…".into()))),
                Some(Err(e)) => {
                    return out.child(
                        div()
                            .p(u(14.))
                            .flex()
                            .flex_col()
                            .gap(u(8.))
                            .child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone()))
                            .child(button("ex-tb-retry", "Try again", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_fetch(cx)))),
                    );
                }
                Some(Ok(tb)) => {
                    let mover = if pos.turn() == Color::White { "White" } else { "Black" };
                    let other = if pos.turn() == Color::White { "Black" } else { "White" };
                    let verdict = match tb.category.as_str() {
                        "win" | "syzygy-win" | "maybe-win" => format!("{mover} wins"),
                        "loss" | "syzygy-loss" | "maybe-loss" => format!("{other} wins"),
                        "cursed-win" => format!("{mover} wins, but the 50-move rule saves {other}"),
                        "blessed-loss" => format!("{other} wins, but the 50-move rule saves {mover}"),
                        "draw" => "Draw".into(),
                        _ => "Unknown".into(),
                    };
                    let mut dist = Vec::new();
                    if let Some(d) = tb.dtm {
                        dist.push(format!("Mate in {} moves", (d.abs() + 1) / 2));
                    }
                    if let Some(d) = tb.dtz {
                        if d != 0 {
                            dist.push(format!("DTZ {}", d.abs()));
                        }
                    }
                    let summary = div()
                        .px(u(12.))
                        .py(u(10.))
                        .flex()
                        .flex_col()
                        .gap(u(2.))
                        .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(verdict))
                        .children((!dist.is_empty()).then(|| muted(dist.join(" · "))));
                    let mut list = div().id("ex-tb").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().px(u(6.)).pb(u(8.));
                    for (i, m) in tb.moves.iter().enumerate() {
                        let cat = lx::flip_category(&m.category);
                        let color = match cat {
                            "win" | "maybe-win" => th().win,
                            "loss" | "maybe-loss" => th().loss,
                            _ => th().muted,
                        };
                        let mut detail = Vec::new();
                        if let Some(d) = m.dtm.filter(|d| *d != 0) {
                            detail.push(format!("DTM {}", d.abs()));
                        }
                        if let Some(d) = m.dtz.filter(|d| *d != 0) {
                            detail.push(format!("DTZ {}", d.abs()));
                        }
                        let uci = m.uci.clone();
                        list = list.child(
                            div()
                                .id(("ex-tbm", i))
                                .flex()
                                .items_center()
                                .gap(u(10.))
                                .h(u(30.))
                                .px(u(8.))
                                .rounded(rad(6.))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(th().raised)))
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.ex_play_uci(&uci, cx)))
                                .child(div().w(u(64.)).text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(m.san.clone()))
                                .child(div().flex_1().text_size(u(12.)).text_color(rgb(color)).child(lx::category_words(cat)))
                                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(detail.join(" · "))),
                        );
                    }
                    return out.child(summary).child(list);
                }
            }
        }

        // ----- opening explorer -----
        let db = ex.db;
        let user = self.cfg.lichess_username.clone();
        let mut dbs = shell::seg_box();
        for (d, label) in [(Db::Masters, "Masters"), (Db::Lichess, "Lichess"), (Db::Player, "My games")] {
            dbs = dbs.child(shell::seg_button(format!("ex-db-{}", d.key()).into(), label, db == d).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.explore.db = d;
                t.set_pref("explore.db", d.key());
                t.ex_fetch(cx);
                cx.notify();
            })));
        }
        let mut head = div().p(u(10.)).flex().flex_col().gap(u(8.)).border_b_1().border_color(rgb(th().line)).child(dbs);
        if db == Db::Player {
            let pc = ex.player_color;
            let chip_for = |c: Color, label: &'static str, id: &'static str| {
                chip(id, label, pc == c).h(u(26.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.explore.player_color = c;
                    t.set_pref("explore.player_color", if c == Color::White { "white" } else { "black" });
                    t.ex_fetch(cx);
                    cx.notify();
                }))
            };
            head = head.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(6.))
                    .child(div().flex_1().text_size(u(12.)).text_color(rgb(th().muted)).child(if user.is_empty() {
                        "Your Lichess games".to_string()
                    } else {
                        format!("Games of {user} as")
                    }))
                    .child(chip_for(Color::White, "White", "ex-pc-w"))
                    .child(chip_for(Color::Black, "Black", "ex-pc-b")),
            );
        }
        if db != Db::Masters && self.token.is_none() {
            head = head.child(muted("Lichess asks for a sign-in to use this database. Sign in under Accounts; the Masters database works without one.".into()));
            return div().flex_1().min_h_0().flex().flex_col().child(head);
        }
        let key = ex.explorer_key(&user);
        let loading = ex.loading.contains(&key);
        let data = ex.explorer.get(&key);
        let mut out = div().flex_1().min_h_0().flex().flex_col().child(head);
        let data = match data {
            Some(Ok(d)) => d.clone(),
            Some(Err(e)) => {
                return out.child(
                    div()
                        .p(u(14.))
                        .flex()
                        .flex_col()
                        .gap(u(8.))
                        .child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone()))
                        .children((self.token.is_some() || db == Db::Masters).then(|| {
                            button("ex-exp-retry", if loading { "Loading…" } else { "Try again" }, false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                                t.ex_fetch(cx);
                                cx.notify();
                            }))
                        })),
                );
            }
            None => {
                let text = if loading {
                    if db == Db::Player { "Lichess is gathering your games… this can take a few seconds the first time." } else { "Looking up this position…" }
                } else {
                    "Looking up this position…"
                };
                return out.child(div().p(u(14.)).child(muted(text.into())));
            }
        };

        let mut list = div().id("ex-exp").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().px(u(6.)).py(u(6.));
        if let Some((eco, name)) = &data.opening {
            list = list.child(
                div()
                    .px(u(6.))
                    .pb(u(6.))
                    .text_size(u(13.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{eco} {name}"))),
            );
        }
        if data.moves.is_empty() {
            list = list.child(div().p(u(8.)).child(muted(match db {
                Db::Player => "You have no games with this position.".into(),
                _ => "No games reached this position in this database.".into(),
            })));
        } else {
            let total_all: u64 = data.moves.iter().map(|m| m.total()).sum::<u64>().max(1);
            list = list.child(
                div()
                    .flex()
                    .gap(u(8.))
                    .px(u(6.))
                    .pb(u(4.))
                    .text_size(u(11.))
                    .text_color(rgb(th().faint))
                    .child(div().w(u(56.)).child("Move"))
                    .child(div().w(u(64.)).child("Games"))
                    .child(div().w(u(48.)).child(if db == Db::Player { "Opp." } else { "Rating" }))
                    .child(div().flex_1().child("White · draw · black")),
            );
            for (i, m) in data.moves.iter().enumerate() {
                let t = m.total().max(1) as f32;
                let (w, d, b) = (m.white as f32 / t, m.draws as f32 / t, m.black as f32 / t);
                let seg = |frac: f32, bg: u32, fg: u32| {
                    div()
                        .h_full()
                        .w(gpui::relative(frac))
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .bg(rgb(bg))
                        .text_size(u(10.))
                        .text_color(rgb(fg))
                        .children((frac >= 0.16).then(|| format!("{:.0}%", frac * 100.0)))
                };
                let bar = div()
                    .flex_1()
                    .h(u(16.))
                    .flex()
                    .rounded(rad(4.))
                    .overflow_hidden()
                    .border(bw())
                    .border_color(rgb(th().line))
                    .child(seg(w, 0xf3eee2, 0x1b2233))
                    .child(seg(d, th().draw, 0xf3eee2))
                    .child(seg(b, 0x232a3d, 0xf3eee2));
                let uci = m.uci.clone();
                let share = m.total() as f32 / total_all as f32 * 100.0;
                list = list.child(
                    div()
                        .id(("ex-em", i))
                        .flex()
                        .items_center()
                        .gap(u(8.))
                        .h(u(30.))
                        .px(u(6.))
                        .rounded(rad(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(th().raised)))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.ex_play_uci(&uci, cx)))
                        .child(div().w(u(56.)).text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(m.san.clone()))
                        .child(
                            div()
                                .w(u(64.))
                                .flex()
                                .flex_col()
                                .child(div().text_size(u(12.)).child(fmt_count(m.total())))
                                .child(div().text_size(u(10.)).text_color(rgb(th().faint)).child(format!("{share:.0}%"))),
                        )
                        .child(div().w(u(48.)).text_size(u(12.)).text_color(rgb(th().muted)).child(if m.rating > 0 {
                            m.rating.to_string()
                        } else {
                            "–".into()
                        }))
                        .child(bar),
                );
            }
        }
        // Games: masters' top games, Lichess top and recent games, or your recent games.
        let games: Vec<lx::ExpGame> = data.top_games.iter().chain(data.recent_games.iter()).cloned().collect();
        if !games.is_empty() {
            list = list.child(
                div()
                    .px(u(6.))
                    .pt(u(12.))
                    .pb(u(4.))
                    .text_size(u(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(th().muted))
                    .child(if db == Db::Masters { "Top games" } else { "Games" }),
            );
            let masters = db == Db::Masters;
            let busy = ex.game_loading;
            for (i, g) in games.into_iter().enumerate() {
                let result = match g.winner {
                    Some(Color::White) => "1-0",
                    Some(Color::Black) => "0-1",
                    None => "½-½",
                };
                let id = g.id.clone();
                let player = |name: &str, r: u32| if r > 0 { format!("{name} {r}") } else { name.to_string() };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(8.))
                        .py(u(4.))
                        .px(u(6.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().text_size(u(12.)).child(player(&g.white, g.white_rating)))
                                .child(div().truncate().text_size(u(12.)).child(player(&g.black, g.black_rating))),
                        )
                        .child(div().w(u(30.)).text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).child(result))
                        .child(div().w(u(52.)).text_size(u(11.)).text_color(rgb(th().muted)).child(g.date.clone()))
                        .child(
                            button(SharedString::from(format!("ex-open-{i}")), if busy { "…" } else { "Open" }, false)
                                .h(u(26.))
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.ex_open_game(id.clone(), masters, cx))),
                        ),
                );
            }
        }
        out = out.child(list);
        out
    }

    fn ex_studies_tab(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let ex = &self.explore;
        let muted = |t: String| div().text_size(u(13.)).text_color(rgb(th().muted)).child(t);
        let active = ex.field == Some(Field::Study);
        let field = div()
            .id("ex-study-field")
            .flex_1()
            .min_w_0()
            .h(u(32.))
            .px(u(10.))
            .flex()
            .items_center()
            .rounded(rad(8.))
            .bg(rgb(th().surface))
            .border(bw())
            .border_color(rgb(if active { th().brass } else { th().line }))
            .cursor_text()
            .text_size(u(13.))
            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.explore.field = Some(Field::Study);
                cx.notify();
            }))
            .child(if ex.study_text.is_empty() {
                div().text_color(rgb(th().muted)).child("Lichess username or study link")
            } else {
                div().min_w_0().truncate().child(ex.study_text.clone())
            })
            .children(active.then(|| div().w(u(2.)).h(u(16.)).ml(u(1.)).flex_shrink_0().bg(rgb(th().brass))));
        let mut head = div()
            .p(u(10.))
            .flex()
            .flex_col()
            .gap(u(8.))
            .border_b_1()
            .border_color(rgb(th().line))
            .child(
                div()
                    .flex()
                    .gap(u(6.))
                    .child(field)
                    .child(button("ex-find", "Show", true).h(u(32.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_find_studies(cx)))),
            );
        if self.token.is_none() {
            head = head.child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(
                "Sign in to Lichess (Accounts) to see your private studies and add your analysis to them.",
            ));
        }
        let out = div().flex_1().min_h_0().flex().flex_col().child(head);

        if ex.study_loading {
            return out.child(div().p(u(14.)).child(muted("Opening the study…".into())));
        }
        if let Some(st) = &ex.study {
            let can_write = self.has_scope("study:write");
            let header = div()
                .px(u(12.))
                .pt(u(10.))
                .flex()
                .items_center()
                .gap(u(8.))
                .child(div().flex_1().min_w_0().truncate().font_family(title_font()).text_size(u(17.)).font_weight(FontWeight::BOLD).child(st.name.clone()))
                .child(button("ex-study-back", "All studies", false).h(u(28.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.explore.study = None;
                    if t.explore.studies.is_none() {
                        t.ex_find_studies(cx);
                    }
                    cx.notify();
                })));
            let mut list = div().id("ex-chapters").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().p(u(6.));
            for (i, ch) in st.chapters.iter().enumerate() {
                let on = st.chapter == Some(i);
                let row = div()
                    .id(("ex-ch", i))
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .h(u(30.))
                    .px(u(8.))
                    .rounded(rad(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.ex_open_chapter(i, cx)))
                    .child(div().w(u(22.)).text_size(u(12.)).text_color(rgb(th().faint)).child(format!("{}", i + 1)))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(13.)).child(ch.name.clone()));
                list = list.child(if on {
                    row.bg(hex_alpha(th().brass, 0.16)).text_color(rgb(th().brass_hi))
                } else {
                    row.hover(|s| s.bg(rgb(th().raised)))
                });
            }
            let id = st.id.clone();
            let actions = div()
                .p(u(10.))
                .border_t_1()
                .border_color(rgb(th().line))
                .flex()
                .flex_col()
                .gap(u(6.))
                .child(if can_write {
                    button("ex-import", if ex.importing { "Adding…" } else { "Add this analysis as a chapter" }, false)
                        .h(u(30.))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.ex_import(cx)))
                        .into_any_element()
                } else {
                    div()
                        .text_size(u(12.))
                        .text_color(rgb(th().muted))
                        .child(if self.token.is_some() {
                            "Sign in again (Accounts) to let this app add chapters to your studies."
                        } else {
                            "Sign in to add your analysis to a study."
                        })
                        .into_any_element()
                })
                .child(
                    button("ex-study-pgn", "Copy study PGN", false).h(u(30.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        if let Some(st) = t.explore.study.as_ref().filter(|s| s.id == id) {
                            let all: Vec<String> = st.chapters.iter().map(|c| c.pgn.trim().to_string()).collect();
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(all.join("\n\n\n")));
                            t.ex_set_note("Study PGN copied.", false);
                        }
                        cx.notify();
                    })),
                );
            return out.child(header).child(list).child(actions);
        }

        match &ex.studies {
            _ if ex.studies_loading => out.child(div().p(u(14.)).child(muted(format!("Fetching the studies of {}…", ex.studies_for)))),
            None => out.child(div().p(u(14.)).child(muted("Type a Lichess username to list their studies, or paste a study link.".into()))),
            Some(Err(e)) => out.child(div().p(u(14.)).text_size(u(13.)).text_color(rgb(th().loss)).child(e.clone())),
            Some(Ok(list)) if list.is_empty() => out.child(div().p(u(14.)).child(muted(format!("{} has no public studies.", ex.studies_for)))),
            Some(Ok(list)) => {
                let mut l = div().id("ex-studies").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().p(u(6.));
                for (i, s) in list.iter().enumerate() {
                    let (id, name) = (s.id.clone(), s.name.clone());
                    l = l.child(
                        div()
                            .id(("ex-st", i))
                            .flex()
                            .items_center()
                            .gap(u(8.))
                            .py(u(6.))
                            .px(u(8.))
                            .rounded(rad(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(th().raised)))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.ex_open_study(id.clone(), name.clone(), cx)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().truncate().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child(s.name.clone()))
                                    .child(div().text_size(u(11.)).text_color(rgb(th().muted)).child(format!("Updated {}", ago(s.updated_at)))),
                            ),
                    );
                }
                out.child(l)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_blocks_split_variations() {
        let t = lx::parse_pgn_tree("1. e4 e5 (1... c5 2. Nf3 (2. c3) 2... d6) 2. Nf3 { Idea } Nc6 *").unwrap();
        let blocks = move_blocks(&t);
        assert_eq!(blocks.len(), 3);
        assert!(!blocks[0].0 && blocks[1].0 && !blocks[2].0);
        // The variation holds its nested sub-variation in parentheses.
        assert_eq!(blocks[1].1.iter().filter(|t| matches!(t, Tok::Open)).count(), 1);
        assert!(matches!(&blocks[2].1[0], Tok::Num(n) if n == "2."));
        // After a variation on a white move, the main line goes on with a black move number.
        let t = lx::parse_pgn_tree("1. e4 (1. d4 d5) 1... e5 *").unwrap();
        let blocks = move_blocks(&t);
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[2].1[0], Tok::Num(n) if n == "1..."));
    }

    #[test]
    fn pv_text_numbers_moves() {
        let (text, first) = pv_text(&Chess::default(), &["e2e4".into(), "e7e5".into(), "g1f3".into()], 10);
        assert_eq!(text, "1. e4 e5 2. Nf3");
        assert!(first.is_some());
        let pos = lx::parse_fen("r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 3 3").unwrap();
        // Lichess cloud writes castling as king-takes-rook.
        assert!(uci_to_move(&pos, "e1h1").is_some());
        assert!(uci_to_move(&pos, "e1g1").is_some());
    }

    /// Needs Stockfish installed: a worker answers the newest request and ignores older ones.
    #[test]
    fn worker_answers_latest_request() {
        if engine::find_stockfish().is_none() {
            return;
        }
        let seq = Arc::new(AtomicU64::new(1));
        let slot = Arc::new(Mutex::new(None));
        let w = spawn_worker(seq.clone(), slot.clone());
        let start = lx::fen_of(&Chess::default());
        w.tx.send(EngineJob { fen: start, white: true, seq: 1 }).unwrap();
        seq.store(2, Ordering::Relaxed);
        let queen_up = "6k1/5ppp/8/8/8/8/5PPP/3Q2K1 w - - 0 1".to_string();
        w.tx.send(EngineJob { fen: queen_up, white: true, seq: 2 }).unwrap();
        let t = std::time::Instant::now();
        let out = loop {
            if let Some(o) = slot.lock().unwrap().clone() {
                break o;
            }
            assert!(t.elapsed().as_secs() < 20, "no engine answer");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(out.seq, 2);
        let lines = out.lines.unwrap();
        assert!(lines[0].eval.white_win_pct() > 90.0);
        seq.store(3, Ordering::Relaxed);
        drop(w);
    }

    #[test]
    fn counts_are_short() {
        assert_eq!(fmt_count(999), "999");
        assert_eq!(fmt_count(1500), "1.5k");
        assert_eq!(fmt_count(25_000), "25k");
        assert_eq!(fmt_count(2_500_000), "2.5M");
    }
}
