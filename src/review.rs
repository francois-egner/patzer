//! Turns engine output into a game review: grades, accuracy and coach comments.

use crate::engine::{EngineLine, Eval};
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, EnPassantMode, Move, Position, Role, Square};

// ---------------------------------------------------------------------------
// PGN
// ---------------------------------------------------------------------------

pub struct ParsedGame {
    /// positions[0] is the start, positions[i+1] is after moves[i].
    pub positions: Vec<Chess>,
    pub moves: Vec<Move>,
    pub opening: Option<String>,
    /// Time left after each move, in milliseconds, when the record has it. As long as `moves`.
    pub clocks: Vec<Option<u64>>,
    /// Starting time and increment in milliseconds. None for games without a running clock.
    pub time_control: Option<(u64, u64)>,
}

impl ParsedGame {
    /// How long each move took, in milliseconds. A side's first move often has no
    /// usable time (the clock isn't running yet), so it counts only when it is plausible.
    pub fn think_times(&self) -> Vec<Option<u64>> {
        let Some((base, inc)) = self.time_control else { return vec![None; self.moves.len()] };
        (0..self.moves.len())
            .map(|i| {
                let left = self.clocks[i]?;
                if i < 2 {
                    return base.checked_sub(left).filter(|t| *t > 0 && *t < base / 4);
                }
                Some((self.clocks[i - 2]? + inc).saturating_sub(left))
            })
            .collect()
    }
}

/// "600", "180+2": starting time and increment in milliseconds. None for daily games ("1/86400", "-").
fn parse_time_control(tc: &str) -> Option<(u64, u64)> {
    let (base, inc) = tc.split_once('+').unwrap_or((tc, "0"));
    Some((base.trim().parse::<u64>().ok()? * 1000, inc.trim().parse::<u64>().ok()? * 1000))
}

/// "[%clk 0:09:58.3]" inside a comment, in milliseconds.
fn clock_in(comment: &str) -> Option<u64> {
    let t = comment.split_once("%clk")?.1;
    let t = t.split(']').next()?.trim();
    let mut secs = 0.0;
    for part in t.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    (secs >= 0.0).then(|| (secs * 1000.0).round() as u64)
}

/// Marks a clock time among the moves while a game record is read.
const CLOCK_MARK: char = '\u{1}';

pub fn header(pgn: &str, key: &str) -> Option<String> {
    let prefix = format!("[{key} \"");
    pgn.lines()
        .find(|l| l.starts_with(&prefix))
        .map(|l| l[prefix.len()..].trim_end_matches("\"]").to_string())
}

/// Opening name: Lichess's "Opening" header, or chess.com's ECOUrl header,
/// e.g. ".../Italian-Game-Two-Knights-Defense".
fn opening_name(pgn: &str) -> Option<String> {
    if let Some(name) = header(pgn, "Opening").filter(|n| !n.is_empty() && n != "?") {
        return Some(name);
    }
    let url = header(pgn, "ECOUrl")?;
    let slug = url.rsplit('/').next()?;
    let mut words: Vec<&str> = Vec::new();
    for w in slug.split('-') {
        if w.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            break;
        }
        // "Variation...5.d4" -> keep "Variation", then stop.
        if let Some(idx) = w.find("...").or_else(|| w.find('.')) {
            if idx > 0 {
                words.push(&w[..idx]);
            }
            break;
        }
        words.push(w);
    }
    if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    }
}

pub fn parse_pgn(pgn: &str) -> Result<ParsedGame, String> {
    if header(pgn, "SetUp").as_deref() == Some("1") {
        return Err("Games from a custom start position are not supported.".into());
    }
    // Movetext = everything that is not a header line.
    let movetext: String = pgn
        .lines()
        .filter(|l| !l.trim_start().starts_with('['))
        .collect::<Vec<_>>()
        .join(" ");
    // Strip {comments} and (variations).
    let mut clean = String::with_capacity(movetext.len());
    let (mut brace, mut paren) = (0, 0);
    let mut comment = String::new();
    for c in movetext.chars() {
        match c {
            '{' => brace += 1,
            '}' => {
                brace -= 1;
                if brace == 0 && paren == 0 {
                    if let Some(ms) = clock_in(&comment) {
                        clean.push_str(&format!(" {CLOCK_MARK}{ms} "));
                    }
                }
                comment.clear();
            }
            _ if brace > 0 => comment.push(c),
            '(' if brace == 0 => paren += 1,
            ')' if brace == 0 => paren -= 1,
            _ if brace == 0 && paren == 0 => clean.push(c),
            _ => {}
        }
    }

    let mut pos = Chess::default();
    let mut positions = vec![pos.clone()];
    let mut moves = Vec::new();
    let mut clocks: Vec<Option<u64>> = Vec::new();
    for tok in clean.split_whitespace() {
        if let Some(ms) = tok.strip_prefix(CLOCK_MARK) {
            if let Some(last) = clocks.last_mut() {
                *last = ms.parse().ok();
            }
            continue;
        }
        // Drop move numbers like "12." or "12..." glued to the move.
        let tok = tok.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let tok = tok.trim_end_matches(['!', '?']);
        if tok.is_empty() || tok.starts_with('$') {
            continue;
        }
        if matches!(tok, "1-0" | "0-1" | "1/2-1/2" | "*" | "-0" | "-1" | "/2-1/2") {
            continue;
        }
        let san: SanPlus = tok
            .parse()
            .map_err(|_| format!("Could not read move '{tok}' in the game record."))?;
        let m = san
            .san
            .to_move(&pos)
            .map_err(|_| format!("Illegal move '{tok}' in the game record."))?;
        pos = pos.play(m).map_err(|_| format!("Could not play '{tok}'."))?;
        moves.push(m);
        clocks.push(None);
        positions.push(pos.clone());
    }
    if moves.is_empty() {
        return Err("This game has no moves to review.".into());
    }
    let time_control = header(pgn, "TimeControl").and_then(|t| parse_time_control(&t));
    Ok(ParsedGame { positions, moves, opening: opening_name(pgn), clocks, time_control })
}

pub fn fen_of(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

/// Engine lines for a finished position (checkmate / stalemate), no engine needed.
pub fn terminal_eval(pos: &Chess) -> Option<Eval> {
    if pos.is_checkmate() {
        Some(Eval::Over(if pos.turn() == Color::White { -1 } else { 1 }))
    } else if pos.is_stalemate() || pos.is_insufficient_material() {
        Some(Eval::Over(0))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Classification
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Book,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}

impl Class {
    pub const ALL: [Class; 10] = [
        Class::Brilliant,
        Class::Great,
        Class::Best,
        Class::Excellent,
        Class::Good,
        Class::Book,
        Class::Inaccuracy,
        Class::Mistake,
        Class::Miss,
        Class::Blunder,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Class::Brilliant => "Brilliant",
            Class::Great => "Great",
            Class::Best => "Best",
            Class::Excellent => "Excellent",
            Class::Good => "Good",
            Class::Book => "Book",
            Class::Inaccuracy => "Inaccuracy",
            Class::Mistake => "Mistake",
            Class::Miss => "Miss",
            Class::Blunder => "Blunder",
        }
    }

    pub fn color(self) -> u32 {
        match self {
            Class::Brilliant => 0x2ec4b6,
            Class::Great => 0x5b9cf0,
            Class::Best => 0x6cc070,
            Class::Excellent => 0x8fcf7a,
            Class::Good => 0x8fae98,
            Class::Book => 0xc2a27a,
            Class::Inaccuracy => 0xf0c040,
            Class::Mistake => 0xf0923c,
            Class::Miss => 0xee7166,
            Class::Blunder => 0xe5484d,
        }
    }

    /// Moves worth a full badge in lists (the rest get a quiet dot).
    pub fn is_notable(self) -> bool {
        !matches!(self, Class::Best | Class::Excellent | Class::Good | Class::Book)
    }

    pub fn is_error(self) -> bool {
        matches!(self, Class::Inaccuracy | Class::Mistake | Class::Miss | Class::Blunder)
    }

    /// An error worth training: more than an inaccuracy.
    pub fn is_serious(self) -> bool {
        matches!(self, Class::Mistake | Class::Miss | Class::Blunder)
    }
}

/// What went wrong in a mistake, for the statistics over many games.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum ErrorKind {
    AllowedMate,
    MissedMate,
    AllowedFork,
    MissedFork,
    LostPiece,
    MissedMaterial,
    Opening,
    Positional,
}

impl ErrorKind {
    pub fn label(self) -> &'static str {
        match self {
            ErrorKind::AllowedMate => "Allowed a checkmate",
            ErrorKind::MissedMate => "Missed a checkmate",
            ErrorKind::AllowedFork => "Walked into a fork",
            ErrorKind::MissedFork => "Missed a fork",
            ErrorKind::LostPiece => "Left something to be taken",
            ErrorKind::MissedMaterial => "Missed winning material",
            ErrorKind::Opening => "Slipped in the opening",
            ErrorKind::Positional => "Weaker plan, nothing lost at once",
        }
    }

    /// The Lichess puzzle theme that trains it.
    pub fn puzzle_theme(self) -> &'static str {
        match self {
            ErrorKind::AllowedMate | ErrorKind::MissedMate => "mateIn2",
            ErrorKind::AllowedFork | ErrorKind::MissedFork => "fork",
            ErrorKind::LostPiece | ErrorKind::MissedMaterial => "hangingPiece",
            ErrorKind::Opening => "opening",
            ErrorKind::Positional => "middlegame",
        }
    }
}

/// Everything the review screen needs about one played move.
#[derive(Clone, Debug)]
pub struct MoveReview {
    pub ply: usize,
    pub color: Color,
    pub san: String,
    pub from: Option<Square>,
    pub to: Square,
    pub class: Class,
    /// Win-chance lost by this move, in percentage points.
    pub loss: f64,
    pub accuracy: f64,
    /// Engine evaluation after the move (White's view).
    pub eval_after: Eval,
    pub best_san: Option<String>,
    pub best_from_to: Option<(Square, Square)>,
    /// The engine's suggested continuation instead of the played move (SAN).
    pub best_line: Vec<Move>,
    pub comment: String,
    /// The move itself.
    pub mv: Move,
    /// Another move the engine found almost as good as the best one.
    pub second: Option<Move>,
    /// Set for errors.
    pub kind: Option<ErrorKind>,
    /// How long the move took, and the time left after it, in milliseconds.
    pub think_ms: Option<u64>,
    pub clock_ms: Option<u64>,
}

pub struct GameReview {
    /// Starting time and increment in milliseconds.
    pub time_control: Option<(u64, u64)>,
    pub positions: Vec<Chess>,
    pub moves: Vec<MoveReview>,
    /// Evaluation of every position (White's view), same length as `positions`.
    pub evals: Vec<Eval>,
    pub opening: Option<String>,
    pub accuracy: [f64; 2], // [white, black]
}

impl GameReview {
    pub fn count(&self, color: Color, class: Class) -> usize {
        self.moves.iter().filter(|m| m.color == color && m.class == class).count()
    }

    /// The moves that decided the game, at most five, in the order they were played: the mistakes
    /// that gave away most, and with room left the strongest finds.
    pub fn key_moments(&self) -> Vec<usize> {
        let decided = |i: usize| {
            let w = self.evals[i].white_win_pct();
            !(8.0..=92.0).contains(&w)
        };
        let mut found: Vec<&MoveReview> = self
            .moves
            .iter()
            // Slips in a game that stays decided don't matter.
            .filter(|m| m.class.is_serious() && m.loss >= 10.0 && !(decided(m.ply) && decided(m.ply + 1) && m.loss < 50.0))
            .collect();
        found.sort_by(|a, b| b.loss.total_cmp(&a.loss));
        found.truncate(5);
        let mut finds: Vec<&MoveReview> = self.moves.iter().filter(|m| m.class == Class::Brilliant).collect();
        finds.extend(self.moves.iter().filter(|m| m.class == Class::Great));
        let room = 3usize.saturating_sub(found.len());
        found.extend(finds.into_iter().take(room));
        found.sort_by_key(|m| m.ply);
        found.into_iter().map(|m| m.ply).collect()
    }

    /// How the mover stood before and after a move: "even → lost".
    pub fn swing(&self, ply: usize) -> String {
        let c = self.moves[ply].color;
        let (a, b) = (standing(win_for(self.evals[ply], c)), standing(win_for(self.evals[ply + 1], c)));
        if a == b {
            format!("{} {a}", if self.moves[ply].class.is_error() { "slips, still" } else { "stays" })
        } else { format!("{a} → {b}") }
    }

    /// Below this a move was played fast for the game's time control: 5 seconds in a 10-minute game.
    pub fn quick_ms(&self) -> Option<u64> {
        let (base, inc) = self.time_control?;
        Some(((base + 40 * inc) / 120).clamp(1000, 15_000))
    }

    /// (errors with a known time, of those: played fast, of those: played with little time left).
    /// Inaccuracies don't count.
    pub fn time_errors(&self, color: Color) -> Option<(usize, usize, usize)> {
        let quick = self.quick_ms()?;
        let (base, _) = self.time_control?;
        let short = (base / 10).min(60_000);
        let (mut all, mut fast, mut low) = (0, 0, 0);
        for m in self.moves.iter().filter(|m| m.color == color && m.class.is_serious()) {
            let Some(t) = m.think_ms else { continue };
            all += 1;
            // Moving fast is no choice when the clock is nearly out.
            if m.clock_ms.is_some_and(|c| c < short) {
                low += 1;
            } else if t < quick {
                fast += 1;
            }
        }
        Some((all, fast, low))
    }

    /// What the clock says about one side's errors, in a sentence.
    pub fn time_note(&self, color: Color) -> Option<String> {
        let (all, fast, low) = self.time_errors(color)?;
        if all == 0 || (fast == 0 && low == 0) {
            return None;
        }
        let of = |n: usize| match (n, all) {
            (1, 1) => "Your one mistake".to_string(),
            (n, a) if n == a => format!("All {a} of your mistakes"),
            (n, a) => format!("{n} of your {a} mistakes"),
        };
        Some(if fast >= low {
            format!("{} took under {}. Slow down when the position changes.", of(fast), seconds(self.quick_ms()?))
        } else {
            format!("{} came with little time left. Spend less time earlier in the game.", of(low))
        })
    }
}

/// "0.8 s", "12 s", "1:05 min".
pub fn seconds(ms: u64) -> String {
    match ms {
        ..950 => format!("0.{} s", (ms + 50) / 100),
        950..60_000 => format!("{} s", (ms + 500) / 1000),
        _ => format!("{}:{:02} min", ms / 60_000, ms / 1000 % 60),
    }
}

/// A win chance (0..100) in a word.
fn standing(win: f64) -> &'static str {
    match win {
        90.0.. => "winning",
        62.0..90.0 => "better",
        38.0..62.0 => "even",
        10.0..38.0 => "worse",
        _ => "lost",
    }
}

/// Win chance (0..100) for the given side.
fn win_for(eval: Eval, color: Color) -> f64 {
    let w = eval.white_win_pct();
    if color == Color::White { w } else { 100.0 - w }
}

/// Per-move accuracy from win-chance loss (Lichess formula).
pub fn move_accuracy(loss: f64) -> f64 {
    (103.1668 * (-0.04354 * loss).exp() - 3.1669 + 1.0).clamp(0.0, 100.0)
}

fn piece_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 100,
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

/// True when the moved piece can be taken for less than it is worth (a sacrifice).
fn is_sacrifice(before: &Chess, after: &Chess, m: Move) -> bool {
    let to = m.to();
    // A promotion risks only the pawn, not a whole queen.
    if m.promotion().is_some() {
        return false;
    }
    let moved_value = piece_value(m.role());
    if moved_value < 3 || moved_value >= 100 {
        return false;
    }
    let captured_value = m.capture().map(piece_value).unwrap_or(0);
    if captured_value >= moved_value {
        return false;
    }
    let mover = before.turn();
    let board = after.board();
    let attackers = board.attacks_to(to, !mover, board.occupied());
    if attackers.is_empty() {
        return false;
    }
    let defenders = board.attacks_to(to, mover, board.occupied());
    let cheapest_attacker = attackers
        .into_iter()
        .filter_map(|sq| board.piece_at(sq))
        .map(|p| piece_value(p.role))
        .min()
        .unwrap_or(100);
    let net_if_taken = moved_value - captured_value;
    (cheapest_attacker < moved_value || defenders.is_empty()) && net_if_taken >= 2
}

fn uci_to_move(pos: &Chess, uci: &str) -> Option<Move> {
    uci.parse::<UciMove>().ok()?.to_move(pos).ok()
}

fn san_of(pos: &Chess, m: Move) -> String {
    SanPlus::from_move(pos.clone(), m).to_string()
}

/// Build the full review from per-position engine lines.
pub fn build_review(game: ParsedGame, analysis: &[Vec<EngineLine>]) -> GameReview {
    let n = game.positions.len();
    let evals: Vec<Eval> = (0..n)
        .map(|i| {
            terminal_eval(&game.positions[i])
                .or_else(|| analysis.get(i).and_then(|l| l.first()).map(|l| l.eval))
                .unwrap_or(Eval::Cp(0))
        })
        .collect();

    let think = game.think_times();
    let mut moves: Vec<MoveReview> = Vec::with_capacity(game.moves.len());
    let mut in_book = true;
    for (i, &m) in game.moves.iter().enumerate() {
        let before = &game.positions[i];
        let after = &game.positions[i + 1];
        let mover = before.turn();
        let lines = analysis.get(i).cloned().unwrap_or_default();
        let played_uci = UciMove::from_move(m, shakmaty::CastlingMode::Standard).to_string();

        let best = lines.first();
        let best_move = best.and_then(|l| l.pv.first()).and_then(|u| uci_to_move(before, u));
        let is_best = best.and_then(|l| l.pv.first()).is_some_and(|u| *u == played_uci);

        let eval_before_best = best.map(|l| l.eval).unwrap_or(evals[i]);
        let eval_after = if is_best { eval_before_best } else { evals[i + 1] };
        // A played mate is always perfect.
        let eval_after = if after.is_checkmate() { evals[i + 1] } else { eval_after };

        let win_best = win_for(eval_before_best, mover);
        let win_played = win_for(eval_after, mover);
        let loss = (win_best - win_played).max(0.0);
        let loss = if is_best || after.is_checkmate() { 0.0 } else { loss };

        let second_gap = lines
            .get(1)
            .map(|l2| win_best - win_for(l2.eval, mover))
            .unwrap_or(0.0);

        // Opponent's previous move: did they just hand us a chance?
        let prev_opp_loss = moves.last().map(|p| p.loss).unwrap_or(0.0);
        let recapture = m.is_capture() && moves.last().is_some_and(|p| p.to == m.to());

        let mut class = if loss < 0.3 || is_best {
            Class::Best
        } else if loss < 2.0 {
            Class::Excellent
        } else if loss < 5.0 {
            Class::Good
        } else if loss < 10.0 {
            Class::Inaccuracy
        } else if loss < 20.0 {
            Class::Mistake
        } else {
            Class::Blunder
        };

        if class == Class::Best || class == Class::Excellent {
            if is_sacrifice(before, after, m) && win_best < 97.0 && win_played > 30.0 {
                class = Class::Brilliant;
            } else if is_best && second_gap >= 20.0 && win_best < 97.0 && !m.is_capture() {
                class = Class::Great;
            } else if is_best && second_gap >= 30.0 && win_best < 97.0 && !recapture {
                // Even a capture is "great" if everything else loses badly.
                class = Class::Great;
            }
        }
        if (class == Class::Mistake || class == Class::Blunder) && prev_opp_loss >= 10.0 {
            class = Class::Miss;
        }
        // No opening database: treat early, sound, balanced moves as book.
        let balanced = (eval_before_best.white_win_pct() - 50.0).abs() < 15.0;
        if in_book && i < 20 && loss < 6.0 && balanced && class != Class::Brilliant {
            class = Class::Book;
        } else {
            in_book = false;
        }

        let best_line: Vec<Move> = {
            let mut p = before.clone();
            let mut out = Vec::new();
            if let Some(l) = best {
                for u in l.pv.iter().take(8) {
                    match uci_to_move(&p, u) {
                        Some(mv) => {
                            out.push(mv);
                            p.play_unchecked(mv);
                        }
                        None => break,
                    }
                }
            }
            out
        };

        let san = san_of(before, m);
        let best_san = best_move.map(|bm| san_of(before, bm));
        let reply_line = analysis.get(i + 1).and_then(|l| l.first()).cloned();
        let comment = coach_comment(
            class, &san, before, after, m, best_move, best_san.as_deref(), &best_line,
            eval_before_best, eval_after, reply_line.as_ref(), mover, i,
        );

        let kind = class.is_error().then(|| {
            let reply = reply_line.as_ref().map(|r| play_line(after, &r.pv, 8)).unwrap_or_default();
            error_kind(before, after, m, &best_line, &reply, eval_before_best, eval_after, mover, i)
        });
        let second = lines
            .get(1)
            .filter(|_| second_gap < 5.0)
            .and_then(|l| l.pv.first())
            .and_then(|u| uci_to_move(before, u))
            .filter(|s| *s != m);

        moves.push(MoveReview {
            mv: m,
            second,
            kind,
            think_ms: think[i],
            clock_ms: game.clocks[i],
            ply: i,
            color: mover,
            san,
            from: m.from(),
            to: m.to(),
            class,
            loss,
            accuracy: move_accuracy(loss),
            eval_after: evals[i + 1],
            best_san,
            best_from_to: best_move.and_then(|bm| Some((bm.from()?, bm.to()))),
            best_line,
            comment,
        });
    }

    let acc = |c: Color| {
        let v: Vec<f64> = moves.iter().filter(|m| m.color == c).map(|m| m.accuracy).collect();
        // A side that never moved lost nothing.
        if v.is_empty() { 100.0 } else { v.iter().sum::<f64>() / v.len() as f64 }
    };
    let accuracy = [acc(Color::White), acc(Color::Black)];
    GameReview { time_control: game.time_control, positions: game.positions, moves, evals, opening: game.opening, accuracy }
}

// ---------------------------------------------------------------------------
// Coach
// ---------------------------------------------------------------------------

fn mate_for(eval: Eval, color: Color) -> Option<i32> {
    match eval {
        Eval::Mate(m) if (m > 0) == (color == Color::White) => Some(m.abs()),
        _ => None,
    }
}

/// Plays engine moves (UCI) from `pos`, stopping at the first illegal one.
fn play_line(pos: &Chess, pv: &[String], max: usize) -> Vec<Move> {
    let mut p = pos.clone();
    let mut out = Vec::new();
    for u in pv.iter().take(max) {
        match uci_to_move(&p, u) {
            Some(mv) => {
                out.push(mv);
                p.play_unchecked(mv);
            }
            None => break,
        }
    }
    out
}

/// SAN for each move of a line.
fn line_sans(pos: &Chess, line: &[Move]) -> Vec<String> {
    let mut p = pos.clone();
    line.iter()
        .map(|&mv| {
            let s = san_of(&p, mv);
            p.play_unchecked(mv);
            s
        })
        .collect()
}

/// One capture inside a line: who took what, where, and at which move of the line.
struct Capture {
    idx: usize,
    by: Color,
    role: Role,
    sq: Square,
}

/// Material balance change for `side` along a line, plus every capture in it.
fn material_along(pos: &Chess, line: &[Move], side: Color) -> (i32, Vec<Capture>) {
    let mut p = pos.clone();
    let mut net = 0;
    let mut caps = Vec::new();
    for (idx, &mv) in line.iter().enumerate() {
        let by = p.turn();
        let sign = if by == side { 1 } else { -1 };
        if let Some(role) = mv.capture() {
            net += sign * piece_value(role);
            let sq = if mv.is_en_passant() { Square::from_coords(mv.to().file(), mv.from().unwrap().rank()) } else { mv.to() };
            caps.push(Capture { idx, by, role, sq });
        }
        if let Some(promo) = mv.promotion() {
            net += sign * (piece_value(promo) - 1);
        }
        p.play_unchecked(mv);
    }
    (net, caps)
}

/// Pieces of the other side that the piece just moved by `mv` attacks (a fork if 2+).
/// Only counts targets worth hitting: the king, bigger pieces, or undefended ones.
fn fork_targets(before: &Chess, mv: Move) -> Vec<(Role, Square)> {
    let mover = before.turn();
    let mut after = before.clone();
    after.play_unchecked(mv);
    let board = after.board();
    let mine = piece_value(mv.promotion().unwrap_or(mv.role()));
    let mut out: Vec<(Role, Square)> = board
        .attacks_from(mv.to())
        .into_iter()
        .filter_map(|sq| board.piece_at(sq).map(|p| (p, sq)))
        .filter(|(p, _)| p.color != mover)
        .filter(|(p, sq)| {
            p.role == Role::King
                || piece_value(p.role) > mine
                || (piece_value(p.role) >= 3
                    && board.attacks_to(*sq, !mover, board.occupied()).is_empty())
        })
        .map(|(p, sq)| (p.role, sq))
        .collect();
    out.sort_by_key(|(r, _)| -piece_value(*r));
    out
}

/// Evaluation in pawns from `side`'s view (mates count as a lot).
fn pawns_for(eval: Eval, side: Color) -> f64 {
    let white = match eval {
        Eval::Cp(cp) => cp as f64 / 100.0,
        Eval::Mate(m) => if m > 0 { 50.0 } else { -50.0 },
        Eval::Over(o) => o as f64 * 50.0,
    };
    if side == Color::White { white } else { -white }
}

/// A material claim is only believable when the evaluation moved about that much.
/// Engine lines can run past the end of an exchange, so this guards against nonsense.
fn fits_eval(points: i32, drop: f64) -> bool {
    drop >= points as f64 * 0.5
}

/// "gives check and attacks the rook on a8" — what a move does right away.
fn move_effect(before: &Chess, mv: Move, owner: &str) -> Option<String> {
    let mut after = before.clone();
    after.play_unchecked(mv);
    let check = after.is_check();
    let names: Vec<String> = fork_targets(before, mv)
        .into_iter()
        .filter(|(r, _)| *r != Role::King)
        .take(2)
        .map(|(r, sq)| format!("{owner} {}", piece_on(r, sq)))
        .collect();
    match (check, names.is_empty()) {
        (true, true) => Some("gives check".into()),
        (true, false) => Some(format!("gives check and attacks {}", and_list(&names))),
        (false, false) => Some(format!("attacks {}", and_list(&names))),
        (false, true) => None,
    }
}

fn material_words(points: i32) -> &'static str {
    match points {
        i32::MIN..=1 => "a pawn",
        2 => "the exchange",
        3..=4 => "a piece",
        5..=6 => "a rook",
        7..=8 => "a lot of material",
        _ => "a huge amount of material",
    }
}

fn piece_on(role: Role, sq: Square) -> String {
    format!("{} on {sq}", role_name(role))
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// Why the played move loses material, using the opponent's best answer.
fn explain_loss(before: &Chess, after: &Chess, m: Move, reply: &[Move], mover: Color, drop: f64) -> Option<String> {
    let (mut net, caps) = material_along(after, reply, mover);
    // Taking straight back answers the move's own capture: that is a trade, not a loss.
    if reply.first().is_some_and(|r| r.to() == m.to()) {
        net += m.capture().map(piece_value).unwrap_or(0);
    }
    if net > -2 || !fits_eval(-net, drop) {
        return None;
    }
    let sans = line_sans(after, reply);
    let lost = material_words(-net);

    // 1. The answer is a fork.
    if let Some(&first) = reply.first() {
        let targets = fork_targets(after, first);
        let big = targets.iter().filter(|(r, _)| *r == Role::King || piece_value(*r) >= 3).count();
        if targets.len() >= 2 && big >= 2 {
            let names: Vec<String> = targets.iter().take(3).map(|(r, sq)| piece_on(*r, *sq)).collect();
            return Some(format!(
                "Your opponent answers {}, which attacks your {} at the same time. You can't save everything, and you lose {lost}.",
                sans[0],
                and_list(&names)
            ));
        }
    }

    // 2. Otherwise: the first of our pieces that falls, and why it was loose.
    let c = caps.iter().find(|c| c.by != mover && c.role != Role::Pawn)
        .or_else(|| caps.iter().find(|c| c.by != mover))?;
    let csan = &sans[c.idx];
    let lead = if c.idx == 0 {
        String::new()
    } else {
        format!("After {}, ", sans[..c.idx].join(" "))
    };
    let target = piece_on(c.role, c.sq);
    let board = after.board();
    let defended = !board.attacks_to(c.sq, mover, board.occupied()).is_empty();
    let moved_name = role_name(m.role());

    let why = if c.sq == m.to() && c.idx == 0 {
        if defended {
            format!("Your {target} can be taken by a cheaper piece: {csan}.")
        } else {
            format!("Your {target} has no defender, so {csan} simply takes it.")
        }
    } else if m.from().is_some_and(|f| before.board().attacks_from(f).contains(c.sq)) && c.idx == 0 {
        format!("Moving your {moved_name} away stopped it from guarding your {target}, so {csan} wins it.")
    } else if c.idx == 0 && !defended {
        format!("Your {target} was left without a defender, and {csan} takes it.")
    } else if c.idx == 0 {
        format!("{csan} wins your {target}.")
    } else {
        format!("{lead}{csan} wins your {target}.")
    };
    Some(format!("{why} In total you lose {lost}."))
}

/// What the engine's best move would have achieved.
fn explain_gain(before: &Chess, best: &[Move], eval_best: Eval, mover: Color, better: &str, drop: f64) -> Option<String> {
    if let Some(n) = mate_for(eval_best, mover) {
        return Some(if n <= 1 {
            format!("{better} was checkmate!")
        } else {
            format!("{better} started a forced checkmate in {n} moves.")
        });
    }
    let (net, caps) = material_along(before, best, mover);
    if net < 2 || !fits_eval(net, drop) {
        return None;
    }
    let won = material_words(net);
    let first = *best.first()?;
    let targets = fork_targets(before, first);
    if targets.len() >= 2 {
        let names: Vec<String> = targets.iter().take(3).map(|(r, sq)| piece_on(*r, *sq)).collect();
        return Some(format!(
            "{better} would attack the {} at the same time and win {won}.",
            and_list(&names)
        ));
    }
    let c = caps.iter().find(|c| c.by == mover && c.role != Role::Pawn)
        .or_else(|| caps.iter().find(|c| c.by == mover))?;
    let board = before.board();
    let loose = board.attacks_to(c.sq, !mover, board.occupied()).is_empty();
    if c.idx == 0 {
        Some(if loose {
            format!("The {} had no defender: {better} wins it for free.", piece_on(c.role, c.sq))
        } else {
            format!("{better} wins {won}, starting by taking the {}.", piece_on(c.role, c.sq))
        })
    } else {
        let sans = line_sans(before, best);
        Some(format!(
            "{better} wins {won}: after {}, you take the {}.",
            sans[..=c.idx].join(" "),
            piece_on(c.role, c.sq)
        ))
    }
}

/// Whether a move attacks two things worth taking at once.
fn is_fork(before: &Chess, mv: Move) -> bool {
    let targets = fork_targets(before, mv);
    targets.len() >= 2 && targets.iter().filter(|(r, _)| *r == Role::King || piece_value(*r) >= 3).count() >= 2
}

/// The kind of error, by the same rules the coach text uses.
#[allow(clippy::too_many_arguments)]
fn error_kind(
    before: &Chess,
    after: &Chess,
    m: Move,
    best: &[Move],
    reply: &[Move],
    eval_best: Eval,
    eval_after: Eval,
    mover: Color,
    ply: usize,
) -> ErrorKind {
    let drop = pawns_for(eval_best, mover) - pawns_for(eval_after, mover);
    if mate_for(eval_after, !mover).is_some() {
        return ErrorKind::AllowedMate;
    }
    if explain_loss(before, after, m, reply, mover, drop).is_some() {
        return match reply.first() {
            Some(&r) if is_fork(after, r) => ErrorKind::AllowedFork,
            _ => ErrorKind::LostPiece,
        };
    }
    if mate_for(eval_best, mover).is_some() {
        return ErrorKind::MissedMate;
    }
    if explain_gain(before, best, eval_best, mover, "", drop).is_some() {
        return match best.first() {
            Some(&b) if is_fork(before, b) => ErrorKind::MissedFork,
            _ => ErrorKind::MissedMaterial,
        };
    }
    if ply < 20 { ErrorKind::Opening } else { ErrorKind::Positional }
}

/// Simple non-material reasons, for small slips in the opening.
fn positional_hint(before: &Chess, after: &Chess, m: Move, best: Option<Move>, ply: usize, better: &str) -> Option<String> {
    let mover = before.turn();
    if !m.is_castle()
        && before.castles().has_color(mover)
        && !after.castles().has_color(mover)
        && m.role() == Role::King
    {
        return Some("Moving your king gives up castling, so it stays stuck in the middle where it is easier to attack.".into());
    }
    if ply < 16 && m.role() == Role::Queen && !m.is_capture() {
        return Some(format!(
            "Bringing the queen out this early lets your opponent develop pieces while chasing it. {better} was more useful."
        ));
    }
    if let Some(b) = best {
        let back = if mover == Color::White { shakmaty::Rank::First } else { shakmaty::Rank::Eighth };
        if ply < 20
            && matches!(b.role(), Role::Knight | Role::Bishop)
            && b.from().is_some_and(|f| f.rank() == back)
        {
            return Some(format!("{better} gets another piece into the game. In the opening, developing pieces matters more than this move."));
        }
        if b.is_castle() {
            return Some(format!("{better} castles and puts your king to safety first."));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn coach_comment(
    class: Class,
    san: &str,
    before: &Chess,
    after: &Chess,
    m: Move,
    best: Option<Move>,
    best_san: Option<&str>,
    best_line: &[Move],
    eval_best: Eval,
    eval_after: Eval,
    reply: Option<&EngineLine>,
    mover: Color,
    ply: usize,
) -> String {
    let better = best_san.unwrap_or("another move");
    let reply_line: Vec<Move> = reply.map(|r| play_line(after, &r.pv, 8)).unwrap_or_default();
    // How much the played move cost, in pawns.
    let drop = pawns_for(eval_best, mover) - pawns_for(eval_after, mover);

    // Why the played move is bad.
    let why_bad = || -> Option<String> {
        if let Some(n) = mate_for(eval_after, !mover) {
            let how = if reply_line.is_empty() {
                String::new()
            } else {
                format!(" It starts with {}.", line_sans(after, &reply_line[..reply_line.len().min(3)]).join(" "))
            };
            return Some(if n <= 1 {
                format!("This allows checkmate in one.{how}")
            } else {
                format!("This allows a forced checkmate in {n} moves.{how}")
            });
        }
        explain_loss(before, after, m, &reply_line, mover, drop)
    };
    // For Great/Good moves there is no drop; compare with the line itself.
    let what_better = || explain_gain(before, best_line, eval_best, mover, better, drop.max(pawns_for(eval_best, mover)));
    let hint = || positional_hint(before, after, m, best, ply, better);

    // When nothing concrete is found: the opponent's best answer and the eval swing.
    let swing = || -> String {
        let opp = if mover == Color::White { "Black" } else { "White" };
        let (b, a) = (eval_best.label(), eval_after.label());
        let answer = match reply_line.first() {
            Some(&rm) => match move_effect(after, rm, "your") {
                Some(e) => format!("Your opponent can answer {}, which {e}.", san_of(after, rm)),
                None => format!(
                    "Your opponent can answer {}, and the evaluation swings from {b} to {a} in {opp}'s favour.",
                    san_of(after, rm)
                ),
            },
            None => format!("The evaluation swings from {b} to {a} in {opp}'s favour."),
        };
        let instead = match best.and_then(|bm| move_effect(before, bm, "the")) {
            Some(e) => format!("{better} was stronger: it {e}."),
            None => format!("{better} was stronger."),
        };
        format!("{answer} {instead}")
    };

    // Combine: why it's bad, then what was better (if it adds something new).
    let explain = || -> String {
        let bad = why_bad();
        let good = what_better();
        match (bad, good) {
            (Some(b), Some(g)) => format!("{b} {g}"),
            (Some(b), None) => format!("{b} {better} was better."),
            (None, Some(g)) => format!("This misses a chance. {g}"),
            (None, None) => hint().unwrap_or_else(swing),
        }
    };

    match class {
        Class::Brilliant => format!(
            "{san} is brilliant! You sacrifice your {} and the engine agrees it works.",
            role_name(m.promotion().unwrap_or(m.role()))
        ),
        Class::Great => match what_better() {
            Some(g) => format!("{san} is a great find, the only move that keeps your advantage. {g}"),
            None => format!("{san} is a great find, the only move that keeps your advantage."),
        },
        Class::Best => {
            if after.is_checkmate() {
                format!("{san} is checkmate. Well played!")
            } else if after.is_check() {
                format!("{san} is the best move, with check.")
            } else {
                format!("{san} is the best move.")
            }
        }
        Class::Book => format!("{san} is a well-known opening move."),
        Class::Excellent => format!("{san} is excellent. {better} was a tiny bit stronger."),
        Class::Good => match what_better() {
            Some(g) => format!("{san} is a good move, but there was more. {g}"),
            None => format!("{san} is a good move. {better} was slightly stronger."),
        },
        Class::Inaccuracy => format!("{san} is an inaccuracy. {}", explain()),
        Class::Mistake => format!("{san} is a mistake. {}", explain()),
        Class::Blunder => format!("{san} is a blunder. {}", explain()),
        Class::Miss => match what_better() {
            Some(g) => format!("{san} misses your chance. Your opponent's last move was an error. {g}"),
            None => format!("{san} misses your chance to punish your opponent's last move. {}", explain()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(eval: Eval, pv: &[&str]) -> EngineLine {
        EngineLine { eval, pv: pv.iter().map(|s| s.to_string()).collect() }
    }

    const PGN: &str = "[Event \"Live Chess\"]\n[ECOUrl \"https://www.chess.com/openings/Kings-Pawn-Opening-2...e5\"]\n\n1. e4 {[%clk 0:05:00]} 1... e5 2. Qh5 Nc6 3. Bc4 Nf6?? 4. Qxf7# 1-0";

    #[test]
    fn parses_chesscom_pgn() {
        let g = parse_pgn(PGN).unwrap();
        assert_eq!(g.moves.len(), 7);
        assert!(g.positions.last().unwrap().is_checkmate());
        assert_eq!(g.opening.as_deref(), Some("Kings Pawn Opening"));
    }

    #[test]
    fn reads_clocks_and_think_times() {
        // chess.com style, with a variation whose clock must not count.
        let pgn = "[TimeControl \"600+5\"]\n\n1. e4 {[%clk 0:09:58.5]} 1... e5 {[%clk 0:10:03]} 2. Nf3 ({[%clk 0:00:01]} 2. d4) {[%eval 0.2] [%clk 0:09:33.5]} 2... Nc6 {no clock} *";
        let g = parse_pgn(pgn).unwrap();
        assert_eq!(g.clocks, vec![Some(598_500), Some(603_000), Some(573_500), None]);
        assert_eq!(g.time_control, Some((600_000, 5_000)));
        assert_eq!(g.think_times(), vec![Some(1_500), None, Some(30_000), None]);
        assert_eq!(parse_time_control("1/86400"), None);
        assert_eq!(parse_time_control("-"), None);
        assert_eq!((seconds(300), seconds(1200), seconds(65_000)), ("0.3 s".into(), "1 s".into(), "1:05 min".into()));
    }

    #[test]
    fn quick_mistakes_are_noticed() {
        // The blunder 3...Nf6 took one second of a five-minute game.
        let pgn = "[TimeControl \"300\"]\n\n1. e4 {[%clk 0:05:00]} e5 {[%clk 0:05:00]} 2. Qh5 {[%clk 0:04:58]} Nc6 {[%clk 0:04:50]} 3. Bc4 {[%clk 0:04:55]} Nf6 {[%clk 0:04:49]} 4. Qxf7# {[%clk 0:04:50]} 1-0";
        let g = parse_pgn(pgn).unwrap();
        let mut analysis: Vec<Vec<EngineLine>> = g
            .moves
            .iter()
            .map(|m| vec![line(Eval::Cp(0), &[UciMove::from_move(*m, shakmaty::CastlingMode::Standard).to_string().as_str()])])
            .collect();
        analysis.push(vec![]);
        analysis[5] = vec![line(Eval::Cp(0), &["g7g6"]), line(Eval::Cp(10), &["d8e7"])];
        analysis[6] = vec![line(Eval::Mate(1), &["h5f7"])];
        let r = build_review(g, &analysis);
        assert_eq!(r.moves[5].kind, Some(ErrorKind::AllowedMate));
        assert_eq!(r.moves[5].think_ms, Some(1000));
        assert_eq!(r.moves[5].second.map(|m| m.to()), Some(Square::E7));
        assert_eq!(r.time_errors(Color::Black), Some((1, 1, 0)));
        assert!(r.time_note(Color::Black).unwrap().starts_with("Your one mistake took under"));
        assert_eq!(r.time_note(Color::White), None);
    }

    #[test]
    fn grades_blunder_and_mate() {
        let g = parse_pgn(PGN).unwrap();
        // Per position: best line from engine (White's view).
        let analysis = vec![
            vec![line(Eval::Cp(30), &["e2e4"])],
            vec![line(Eval::Cp(30), &["e7e5"])],
            vec![line(Eval::Cp(20), &["g1f3"])],
            vec![line(Eval::Cp(0), &["b8c6"])],
            vec![line(Eval::Cp(-20), &["f1c4"])],
            // Black to move: g6 holds; Nf6 loses to mate.
            vec![line(Eval::Cp(-10), &["g7g6"]), line(Eval::Cp(0), &["d8e7"])],
            vec![line(Eval::Mate(1), &["h5f7"])],
            vec![],
        ];
        let r = build_review(g, &analysis);
        assert_eq!(r.moves[5].class, Class::Blunder);
        assert!(r.moves[5].comment.contains("checkmate"), "{}", r.moves[5].comment);
        assert_eq!(r.moves[6].class, Class::Best);
        assert!(r.accuracy[0] > r.accuracy[1]);
    }

    #[test]
    fn accuracy_curve() {
        assert!(move_accuracy(0.0) > 99.0);
        assert!(move_accuracy(30.0) < 30.0);
    }

    #[test]
    fn missed_punishment_is_a_miss() {
        let pgn = "1. e4 e5 2. Nf3 Qh4 3. d3 Qd8 *";
        let g = parse_pgn(pgn).unwrap();
        let analysis = vec![
            vec![line(Eval::Cp(30), &["e2e4"])],
            vec![line(Eval::Cp(30), &["e7e5"])],
            vec![line(Eval::Cp(30), &["g1f3"])],
            vec![line(Eval::Cp(30), &["b8c6"])],
            // Qh4?? hangs the queen: Nxh4 wins it.
            vec![line(Eval::Cp(900), &["f3h4"])],
            vec![line(Eval::Cp(40), &["d8d8"])],
            vec![line(Eval::Cp(40), &["g1f3"])],
        ];
        let r = build_review(g, &analysis);
        assert_eq!(r.moves[3].class, Class::Blunder);
        assert_eq!(r.moves[3].kind, Some(ErrorKind::LostPiece));
        assert_eq!(r.moves[4].class, Class::Miss);
        assert_eq!(r.moves[4].kind, Some(ErrorKind::MissedMaterial));
        assert!(r.moves[4].comment.contains("Nxh4"), "{}", r.moves[4].comment);
        // Why Qh4 was bad: the queen walked onto an unguarded square.
        let c = &r.moves[3].comment;
        assert!(c.contains("queen on h4 has no defender"), "{c}");
        // What White missed: a free queen.
        let c = &r.moves[4].comment;
        assert!(c.contains("queen on h4 had no defender") && c.contains("for free"), "{c}");
    }

    #[test]
    fn explains_a_pawn_fork() {
        // 4...Nxe5? walks into d4, which hits the bishop on c5 and knight on e5.
        let pgn = "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. Nxe5 Nxe5 5. d4 *";
        let g = parse_pgn(pgn).unwrap();
        let analysis = vec![
            vec![line(Eval::Cp(30), &["e2e4"])],
            vec![line(Eval::Cp(30), &["e7e5"])],
            vec![line(Eval::Cp(30), &["g1f3"])],
            vec![line(Eval::Cp(30), &["b8c6"])],
            vec![line(Eval::Cp(30), &["f1c4"])],
            vec![line(Eval::Cp(30), &["f8c5"])],
            vec![line(Eval::Cp(0), &["c6e5"])],
            // Black should have played Qg5 instead.
            vec![line(Eval::Cp(0), &["d8g5"])],
            vec![line(Eval::Cp(250), &["d2d4", "c5d6", "d4e5", "d6e5"])],
            vec![],
        ];
        let r = build_review(g, &analysis);
        let m = &r.moves[7];
        assert!(m.class.is_error(), "{:?}", m.class);
        assert_eq!(m.kind, Some(ErrorKind::AllowedFork));
        assert!(
            m.comment.contains("d4") && m.comment.contains("bishop on c5") && m.comment.contains("knight on e5"),
            "{}",
            m.comment
        );
    }

    #[test]
    fn explains_piece_walking_into_attack() {
        // 7. Nb5? puts the knight on a square the queen on a5 attacks.
        let pgn = "1. e4 d5 2. exd5 Qxd5 3. Nc3 Qa5 4. Bc4 Bf5 5. Bd3 Bxd3 6. cxd3 Nc6 7. Nb5 *";
        let g = parse_pgn(pgn).unwrap();
        let mut analysis: Vec<Vec<EngineLine>> = g
            .moves
            .iter()
            .map(|m| {
                let u = UciMove::from_move(*m, shakmaty::CastlingMode::Standard).to_string();
                vec![line(Eval::Cp(0), &[u.as_str()])]
            })
            .collect();
        analysis.push(vec![]);
        // Before 7. Nb5 the engine prefers Nf3; after it, Qxb5 wins the knight.
        analysis[12] = vec![line(Eval::Cp(0), &["g1f3"])];
        analysis[13] = vec![line(Eval::Cp(-300), &["a5b5"])];
        let r = build_review(g, &analysis);
        let c = &r.moves[12].comment;
        assert!(c.contains("knight on b5"), "{c}");
    }

    #[test]
    fn key_moments_are_the_big_swings() {
        let (_, rv) = crate::mistakes::tests::sample();
        // 2... Qh4 loses the queen, 3. d3 doesn't take it.
        assert_eq!(rv.key_moments(), [3, 4]);
        assert_eq!(rv.swing(3), "even → lost");
        let mut same = rv;
        same.evals[4] = same.evals[3];
        assert_eq!(same.swing(3), "slips, still even");
        let rv = crate::mistakes::tests::sample().1;
        assert_eq!(rv.swing(4), "winning → even");
    }
}
