//! Drives a native Stockfish process over the UCI protocol.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Engine evaluation, always from White's point of view.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Eval {
    /// Centipawns (positive = White better).
    Cp(i32),
    /// Mate in N moves; positive = White mates, negative = Black mates.
    Mate(i32),
    /// Game over: 1 = White won, -1 = Black won, 0 = draw.
    Over(i8),
}

impl Eval {
    /// Flip to the other side's point of view.
    pub fn negate(self) -> Eval {
        match self {
            Eval::Cp(c) => Eval::Cp(-c),
            Eval::Mate(m) => Eval::Mate(-m),
            Eval::Over(o) => Eval::Over(-o),
        }
    }

    /// Winning chances for White in percent (0..=100), Lichess formula.
    pub fn white_win_pct(self) -> f64 {
        match self {
            Eval::Cp(cp) => {
                let cp = cp.clamp(-1000, 1000) as f64;
                50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * cp).exp()) - 1.0)
            }
            Eval::Mate(m) => {
                if m > 0 {
                    100.0
                } else {
                    0.0
                }
            }
            Eval::Over(o) => 50.0 + 50.0 * o as f64,
        }
    }

    /// Short human label, e.g. "+1.3", "M4", "-M2", "1-0".
    pub fn label(self) -> String {
        match self {
            Eval::Cp(cp) => {
                let v = cp as f64 / 100.0;
                if v >= 0.0 {
                    format!("+{v:.1}")
                } else {
                    format!("{v:.1}")
                }
            }
            Eval::Mate(m) if m > 0 => format!("M{m}"),
            Eval::Mate(m) => format!("-M{}", -m),
            Eval::Over(1) => "1-0".into(),
            Eval::Over(-1) => "0-1".into(),
            Eval::Over(_) => "½-½".into(),
        }
    }
}

/// One principal variation from the engine.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EngineLine {
    /// Evaluation from White's point of view.
    pub eval: Eval,
    /// Moves in UCI notation (e.g. "e2e4").
    pub pv: Vec<String>,
}

/// The strengths Stockfish can limit itself to.
const MIN_ELO: u32 = 1320;
const MAX_ELO: u32 = 3190;

pub struct Engine {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// Find a Stockfish binary on this machine.
pub fn find_stockfish() -> Option<PathBuf> {
    let candidates = [
        "/opt/homebrew/bin/stockfish",
        "/usr/local/bin/stockfish",
        "/usr/bin/stockfish",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join("stockfish"))
        .find(|p| p.exists())
}

impl Engine {
    /// Start Stockfish using `threads` CPU threads and `hash_mb` MB of hash.
    pub fn start(threads: usize, hash_mb: usize) -> Result<Engine, String> {
        let path = find_stockfish().ok_or_else(|| {
            "Stockfish not found. Install it with: brew install stockfish".to_string()
        })?;
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start Stockfish: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut engine = Engine { child, stdin, stdout };

        engine.send("uci")?;
        engine.wait_for("uciok")?;
        engine.send(&format!("setoption name Threads value {threads}"))?;
        engine.send(&format!("setoption name Hash value {hash_mb}"))?;
        engine.send("setoption name MultiPV value 2")?;
        engine.send("ucinewgame")?;
        engine.send("isready")?;
        engine.wait_for("readyok")?;
        Ok(engine)
    }

    fn send(&mut self, cmd: &str) -> Result<(), String> {
        writeln!(self.stdin, "{cmd}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())
    }

    fn read_line(&mut self) -> Result<String, String> {
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("Stockfish stopped unexpectedly".into());
        }
        Ok(line.trim_end().to_string())
    }

    fn wait_for(&mut self, token: &str) -> Result<(), String> {
        loop {
            if self.read_line()?.starts_with(token) {
                return Ok(());
            }
        }
    }

    /// Choose a move as an opponent of limited strength (`elo` on Stockfish's own scale,
    /// None for full strength). Returns the move in UCI notation.
    pub fn choose_move(&mut self, fen: &str, elo: Option<u32>, ms: u32) -> Result<String, String> {
        if let Some(e) = elo {
            self.send("setoption name UCI_LimitStrength value true")?;
            self.send(&format!("setoption name UCI_Elo value {}", e.clamp(MIN_ELO, MAX_ELO)))?;
        }
        self.send(&format!("position fen {fen}"))?;
        self.send(&format!("go movetime {ms}"))?;
        let best = loop {
            let line = self.read_line()?;
            if let Some(rest) = line.strip_prefix("bestmove") {
                break rest.split_whitespace().next().unwrap_or("").to_string();
            }
        };
        if elo.is_some() {
            self.send("setoption name UCI_LimitStrength value false")?;
        }
        if best.is_empty() || best == "(none)" { Err("Stockfish found no move.".into()) } else { Ok(best) }
    }

    /// Analyse a position. Returns up to 2 lines, best first, evals from White's view.
    pub fn analyse(
        &mut self,
        fen: &str,
        white_to_move: bool,
        depth: u32,
        max_ms: u32,
    ) -> Result<Vec<EngineLine>, String> {
        self.send(&format!("position fen {fen}"))?;
        self.send(&format!("go depth {depth} movetime {max_ms}"))?;
        let mut lines: [Option<EngineLine>; 2] = [None, None];
        loop {
            let line = self.read_line()?;
            if line.starts_with("bestmove") {
                break;
            }
            if !line.starts_with("info") || !line.contains(" pv ") {
                continue;
            }
            if line.contains("lowerbound") || line.contains("upperbound") {
                continue;
            }
            if let Some((idx, l)) = parse_info(&line, white_to_move) {
                if idx < 2 {
                    lines[idx] = Some(l);
                }
            }
        }
        Ok(lines.into_iter().flatten().collect())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.wait();
    }
}

/// Parse one UCI `info` line into (multipv index, line).
fn parse_info(line: &str, white_to_move: bool) -> Option<(usize, EngineLine)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let mut multipv = 1usize;
    let mut eval = None;
    let mut pv = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        match toks[i] {
            "multipv" => {
                multipv = toks.get(i + 1)?.parse().ok()?;
                i += 2;
            }
            "score" => {
                let kind = *toks.get(i + 1)?;
                let v: i32 = toks.get(i + 2)?.parse().ok()?;
                eval = Some(match kind {
                    "cp" => Eval::Cp(v),
                    _ => Eval::Mate(v),
                });
                i += 3;
            }
            "pv" => {
                pv = toks[i + 1..].iter().map(|s| s.to_string()).collect();
                break;
            }
            _ => i += 1,
        }
    }
    let mut eval = eval?;
    if !white_to_move {
        eval = eval.negate();
    }
    Some((multipv - 1, EngineLine { eval, pv }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_info_line_from_black_view() {
        let l = "info depth 18 seldepth 25 multipv 2 score cp 35 nodes 1 nps 1 pv e7e5 g1f3";
        let (idx, line) = parse_info(l, false).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(line.eval, Eval::Cp(-35));
        assert_eq!(line.pv, vec!["e7e5", "g1f3"]);
    }

    #[test]
    fn win_pct_is_symmetric() {
        assert!((Eval::Cp(0).white_win_pct() - 50.0).abs() < 1e-9);
        let a = Eval::Cp(300).white_win_pct();
        let b = Eval::Cp(-300).white_win_pct();
        assert!((a + b - 100.0).abs() < 1e-9);
        assert_eq!(Eval::Mate(3).white_win_pct(), 100.0);
    }
}

/// One position to analyse: FEN, whether White is to move, and whether the game is already over.
pub struct Job {
    pub fen: String,
    pub white_to_move: bool,
    pub game_over: bool,
}

/// Analyse every position of a game. `progress` counts finished positions;
/// setting `cancel` stops early with an error.
/// How many engines to run side by side: one per core, leaving two for the app and macOS.
pub fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(2))
        .unwrap_or(2)
        .clamp(1, 16)
}

/// Search depth per position. Single-threaded engines reach it in about 0.3 s on Apple Silicon.
const DEPTH: u32 = 18;
/// Safety cap per position, in milliseconds, for rare positions that search very slowly.
const MAX_MS: u32 = 4000;

/// Analyse every position of a game. Runs one single-threaded Stockfish per CPU core, each
/// taking the next unanalysed position, which is ~3x faster than one engine using every core.
/// `progress` counts finished positions; setting `cancel` stops early with an error.
pub fn analyse_game(
    jobs: Vec<Job>,
    progress: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    // Leaves half of the computer to whatever else is running.
    gentle: bool,
) -> Result<Vec<Vec<EngineLine>>, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    let n = jobs.len();
    let jobs = Arc::new(jobs);
    let next = Arc::new(AtomicUsize::new(0));
    let results: Arc<Mutex<Vec<Option<Vec<EngineLine>>>>> = Arc::new(Mutex::new(vec![None; n]));
    let all = worker_count();
    let workers = if gentle { (all / 2).max(1) } else { all }.min(n.max(1));

    let handles: Vec<_> = (0..workers)
        .map(|_| {
            let (jobs, next, results) = (jobs.clone(), next.clone(), results.clone());
            let (progress, cancel) = (progress.clone(), cancel.clone());
            std::thread::spawn(move || -> Result<(), String> {
                let mut engine: Option<Engine> = None;
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("cancelled".into());
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { return Ok(()) };
                    let lines = if job.game_over {
                        Vec::new()
                    } else {
                        if engine.is_none() {
                            engine = Some(Engine::start(1, 64)?);
                        }
                        let e = engine.as_mut().expect("engine started");
                        e.analyse(&job.fen, job.white_to_move, DEPTH, MAX_MS)?
                    };
                    results.lock().map_err(|_| "analysis worker crashed")?[i] = Some(lines);
                    progress.fetch_add(1, Ordering::Relaxed);
                }
            })
        })
        .collect();

    let mut first_err = None;
    for h in handles {
        let r = h.join().unwrap_or_else(|_| Err("analysis worker crashed".into()));
        if let Err(e) = r {
            if first_err.is_none() || e != "cancelled" {
                first_err.get_or_insert(e);
            }
        }
    }
    if let Some(e) = first_err {
        return Err(e);
    }
    let results = Arc::try_unwrap(results)
        .map_err(|_| "analysis still running")?
        .into_inner()
        .map_err(|_| "analysis worker crashed")?;
    results
        .into_iter()
        .map(|r| r.ok_or_else(|| "a position was not analysed".to_string()))
        .collect()
}

#[cfg(test)]
mod parallel_tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Needs Stockfish installed; checks results come back in position order.
    #[test]
    fn parallel_analysis_keeps_order() {
        if find_stockfish().is_none() {
            return;
        }
        let fens = [
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", true),
            ("6k1/5ppp/8/8/8/8/5PPP/3Q2K1 w - - 0 1", true), // White is a queen up
            ("3q2k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0 1", false), // Black is a queen up
        ];
        let jobs: Vec<Job> = fens
            .iter()
            .cycle()
            .take(12)
            .map(|(f, w)| Job { fen: f.to_string(), white_to_move: *w, game_over: false })
            .collect();
        let progress = Arc::new(AtomicUsize::new(0));
        let out = analyse_game(jobs, progress.clone(), Arc::new(AtomicBool::new(false)), false).unwrap();
        assert_eq!(out.len(), 12);
        assert_eq!(progress.load(Ordering::Relaxed), 12);
        for (i, lines) in out.iter().enumerate() {
            let w = lines[0].eval.white_win_pct();
            match i % 3 {
                1 => assert!(w > 90.0, "position {i}: {w}"),
                2 => assert!(w < 10.0, "position {i}: {w}"),
                _ => assert!((20.0..80.0).contains(&w), "position {i}: {w}"),
            }
        }
    }
}

#[cfg(test)]
mod timing {
    /// Times a full-game review. Run with:
    /// GAME_PGN=path/to/game.pgn cargo test --release full_game_timing -- --ignored --nocapture
    #[test]
    #[ignore]
    fn full_game_timing() {
        use super::*;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize};
        let pgn = std::fs::read_to_string(std::env::var("GAME_PGN").expect("GAME_PGN")).unwrap();
        let game = crate::review::parse_pgn(&pgn).unwrap();
        let jobs: Vec<Job> = game
            .positions
            .iter()
            .map(|p| Job {
                fen: crate::review::fen_of(p),
                white_to_move: shakmaty::Position::turn(p) == shakmaty::Color::White,
                game_over: crate::review::terminal_eval(p).is_some(),
            })
            .collect();
        let n = jobs.len();
        let t = std::time::Instant::now();
        let lines = analyse_game(jobs, Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), false).unwrap();
        let s = t.elapsed().as_secs_f64();
        let review = crate::review::build_review(game, &lines);
        for m in review.moves.iter().filter(|m| m.class.is_error() || m.class.is_notable()) {
            println!("{:>3} {:<7} {:?}: {}", m.ply / 2 + 1, m.san, m.class, m.comment);
            if std::env::var("SHOW_LINES").is_ok() {
                println!("      best {:?} -> after {:?}; fen {}; reply {:?}", review.evals[m.ply], m.eval_after, crate::review::fen_of(&review.positions[m.ply + 1]), lines.get(m.ply + 1).and_then(|l| l.first()).map(|l| l.pv.join(" ")));
            }
        }
        println!("{n} positions in {s:.1}s ({:.0} ms per position, {} engines)", s * 1000.0 / n as f64, worker_count());
    }
}
