//! Playing a Lichess puzzle: pure game logic, no I/O.
//!
//! Lichess puzzle data: `pgn` holds the source game's SAN moves up to and including the
//! opponent's last move, which sits at index `initial_ply` (so the PGN has
//! `initial_ply + 1` moves). The puzzle starts after that move; the first solution move is
//! the player's, then opponent and player alternate, and the solution ends on a player move.

use crate::lichess::Puzzle;
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Move, Position, Square};

/// What happened after the player tried a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Right move, more to come. The opponent's answer has already been played.
    Correct { reply: Option<Move> },
    /// Right move and the puzzle is complete.
    Solved,
    /// Not the move Lichess wants. Nothing was played; the player may try again,
    /// but the puzzle now counts as failed.
    Wrong,
}

#[derive(Clone, Debug)]
pub struct PuzzleState {
    /// Position before the opponent's last move (for animating that move in).
    pub before: Chess,
    /// Puzzle start: after the opponent's last move, player to move.
    pub start: Chess,
    /// The opponent's move that leads from `before` to `start`.
    pub last_move: Move,
    /// The side the player solves for (side to move at `start`).
    pub player: Color,
    /// Player and opponent moves, alternating, starting with the player's.
    pub solution: Vec<Move>,
    /// How many solution moves have been played (index of the next expected move).
    pub step: usize,
    /// A wrong move was tried or the solution was shown.
    pub failed: bool,
    pos: Chess,
    last: Move,
}

fn uci(m: Move) -> String {
    m.to_uci(CastlingMode::Standard).to_string()
}

/// SAN moves of a PGN move text; move numbers, results and comments are skipped.
fn san_tokens(pgn: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_comment = false;
    for tok in pgn.split_whitespace() {
        if in_comment || tok.starts_with('{') {
            in_comment = !tok.ends_with('}');
            continue;
        }
        // "12." / "12..." / "12...Nf6"
        let tok = match tok.rfind('.') {
            Some(i) => &tok[i + 1..],
            None => tok,
        };
        if tok.is_empty() || matches!(tok, "1-0" | "0-1" | "1/2-1/2" | "*") {
            continue;
        }
        out.push(tok);
    }
    out
}

/// Board, side to move, castling and en passant fields of a FEN.
fn fen_key(fen: &str) -> String {
    fen.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
}

impl PuzzleState {
    /// Rebuild the puzzle from the source game's moves.
    pub fn new(p: &Puzzle) -> Result<PuzzleState, String> {
        let sans = san_tokens(&p.pgn);
        if sans.len() < p.initial_ply + 1 {
            return Err(format!(
                "Puzzle {}: the game has {} moves, expected at least {}.",
                p.id,
                sans.len(),
                p.initial_ply + 1
            ));
        }
        let mut pos = Chess::default();
        for (i, san) in sans[..p.initial_ply].iter().enumerate() {
            let m = parse_san(&pos, san).map_err(|e| format!("Puzzle {}: move {} {e}", p.id, i + 1))?;
            pos.play_unchecked(m);
        }
        let before = pos.clone();
        let last_move = parse_san(&before, sans[p.initial_ply])
            .map_err(|e| format!("Puzzle {}: move {} {e}", p.id, p.initial_ply + 1))?;
        let state = Self::from_before(before, last_move, &p.solution).map_err(|e| format!("Puzzle {}: {e}", p.id))?;

        // Cross-check with what Lichess says, when it says it.
        if let Some(lm) = &p.last_move {
            if *lm != uci(state.last_move) {
                return Err(format!("Puzzle {}: last move {} does not match the game.", p.id, lm));
            }
        }
        if let Some(fen) = &p.fen {
            let ours = Fen::from_position(&state.start, EnPassantMode::Legal).to_string();
            if fen_key(fen) != fen_key(&ours) {
                return Err(format!("Puzzle {}: start position does not match the game.", p.id));
            }
        }
        Ok(state)
    }

    /// Build from the position before the opponent's last move, that move, and the UCI solution.
    pub fn from_before(before: Chess, last_move: Move, solution: &[String]) -> Result<PuzzleState, String> {
        if !before.is_legal(last_move) {
            return Err("the opponent's last move is not legal.".into());
        }
        let mut start = before.clone();
        start.play_unchecked(last_move);
        if solution.is_empty() {
            return Err("the solution is empty.".into());
        }
        let mut pos = start.clone();
        let mut moves = Vec::with_capacity(solution.len());
        for (i, s) in solution.iter().enumerate() {
            let m = s
                .parse::<UciMove>()
                .ok()
                .and_then(|u| u.to_move(&pos).ok())
                .ok_or_else(|| format!("solution move {} ({s}) is not legal.", i + 1))?;
            pos.play_unchecked(m);
            moves.push(m);
        }
        Ok(PuzzleState {
            player: start.turn(),
            pos: start.clone(),
            before,
            start,
            last: last_move,
            last_move,
            solution: moves,
            step: 0,
            failed: false,
        })
    }

    /// The current position.
    pub fn position(&self) -> &Chess {
        &self.pos
    }

    /// Side to move now.
    pub fn turn(&self) -> Color {
        self.pos.turn()
    }

    pub fn is_solved(&self) -> bool {
        self.step >= self.solution.len()
    }

    /// The move the solution wants next (player's or opponent's), if any.
    pub fn expected_move(&self) -> Option<Move> {
        self.solution.get(self.step).copied()
    }

    /// From-square of the expected move, for a hint.
    pub fn hint_square(&self) -> Option<Square> {
        self.expected_move().and_then(Move::from)
    }

    /// The move last played on the board (at the start: the opponent's last move).
    pub fn last_played(&self) -> Option<Move> {
        Some(self.last)
    }

    /// Number of moves the player has to find.
    pub fn player_moves_total(&self) -> usize {
        self.solution.len().div_ceil(2)
    }

    /// Number of player moves already played.
    pub fn player_moves_done(&self) -> usize {
        self.step.div_ceil(2)
    }

    fn play(&mut self, m: Move) {
        self.pos.play_unchecked(m);
        self.last = m;
        self.step += 1;
    }

    /// The player tries `m`. Accepted if it is the expected move, or if it is the final
    /// move and gives checkmate (Lichess accepts any mate there).
    pub fn try_move(&mut self, m: &Move) -> Outcome {
        let m = *m;
        let Some(expected) = self.expected_move() else {
            return Outcome::Solved;
        };
        if self.pos.turn() != self.player || !self.pos.is_legal(m) {
            self.failed = true;
            return Outcome::Wrong;
        }
        let is_final = self.step + 1 == self.solution.len();
        let right = uci(m) == uci(expected)
            || (is_final && {
                let mut after = self.pos.clone();
                after.play_unchecked(m);
                after.is_checkmate()
            });
        if !right {
            self.failed = true;
            return Outcome::Wrong;
        }
        self.play(m);
        if self.is_solved() {
            return Outcome::Solved;
        }
        let reply = self.expected_move();
        if let Some(r) = reply {
            self.play(r);
        }
        Outcome::Correct { reply }
    }

    /// Play the next solution move ("Show solution"). Showing a player move marks the
    /// puzzle as failed, as on Lichess.
    pub fn apply_next(&mut self) -> Option<Move> {
        let m = self.expected_move()?;
        if self.pos.turn() == self.player {
            self.failed = true;
        }
        self.play(m);
        Some(m)
    }
}

fn parse_san(pos: &Chess, san: &str) -> Result<Move, String> {
    SanPlus::from_ascii(san.as_bytes())
        .map_err(|_| format!("\"{san}\" is not a chess move."))?
        .san
        .to_move(pos)
        .map_err(|_| format!("\"{san}\" is not legal here."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lichess::{fixtures, parse_puzzle};

    fn mv(pos: &Chess, u: &str) -> Move {
        u.parse::<UciMove>().unwrap().to_move(pos).unwrap()
    }

    fn from_fen(fen: &str, last: &str, solution: &[&str]) -> PuzzleState {
        let before: Chess = fen.parse::<Fen>().unwrap().into_position(CastlingMode::Standard).unwrap();
        let last = mv(&before, last);
        let sol: Vec<String> = solution.iter().map(|s| s.to_string()).collect();
        PuzzleState::from_before(before, last, &sol).unwrap()
    }

    #[test]
    fn rebuilds_fixture_positions() {
        for (body, player) in [(fixtures::NEXT, Color::White), (fixtures::DAILY, Color::White)] {
            let p = parse_puzzle(body).unwrap();
            let st = PuzzleState::new(&p).unwrap();
            let ours = Fen::from_position(&st.start, EnPassantMode::Legal).to_string();
            assert_eq!(fen_key(&ours), fen_key(p.fen.as_deref().unwrap()));
            assert_eq!(uci(st.last_move), p.last_move.clone().unwrap());
            assert_eq!(st.player, player);
            assert_eq!(st.turn(), player);
            assert_eq!(st.before.turn(), !player);
            assert_eq!(st.solution.len(), p.solution.len());
            assert_eq!(st.last_played(), Some(st.last_move));
        }
    }

    #[test]
    fn rebuilds_without_fen_and_rejects_bad_data() {
        let mut p = parse_puzzle(fixtures::NEXT).unwrap();
        p.fen = None;
        p.last_move = None;
        assert!(PuzzleState::new(&p).is_ok());
        let mut bad = p.clone();
        bad.initial_ply = 60; // past the end of the PGN
        assert!(PuzzleState::new(&bad).is_err());
        let mut bad = p.clone();
        bad.solution = vec!["a1a8".into()];
        assert!(PuzzleState::new(&bad).is_err());
        let mut bad = parse_puzzle(fixtures::NEXT).unwrap();
        bad.fen = Some("8/8/8/8/8/8/8/K6k w - - 0 1".into());
        assert!(PuzzleState::new(&bad).is_err());
        assert_eq!(san_tokens("1. e4 e5 2. Nf3 {x y} 2...Nc6 1-0"), ["e4", "e5", "Nf3", "Nc6"]);
    }

    #[test]
    fn plays_through_fixture() {
        let p = parse_puzzle(fixtures::NEXT).unwrap();
        let mut st = PuzzleState::new(&p).unwrap();
        assert_eq!((st.player_moves_total(), st.player_moves_done()), (2, 0));
        assert_eq!(st.hint_square(), Some(Square::C6));
        assert_eq!(uci(st.expected_move().unwrap()), "c6c5");

        // Wrong but legal move: nothing played, puzzle marked failed.
        let wrong = mv(st.position(), "c6c8");
        assert_eq!(st.try_move(&wrong), Outcome::Wrong);
        assert!(st.failed);
        assert_eq!(st.step, 0);

        let right = mv(st.position(), "c6c5");
        match st.try_move(&right) {
            Outcome::Correct { reply: Some(r) } => assert_eq!(uci(r), "c8c5"),
            other => panic!("{other:?}"),
        }
        assert_eq!(st.step, 2);
        assert_eq!(uci(st.last_played().unwrap()), "c8c5");
        assert_eq!(st.player_moves_done(), 1);
        assert_eq!(st.turn(), Color::White);

        let last = mv(st.position(), "c1c3");
        assert_eq!(st.try_move(&last), Outcome::Solved);
        assert!(st.is_solved());
        assert_eq!(st.player_moves_done(), 2);
        assert_eq!(st.expected_move(), None);
        assert_eq!(st.hint_square(), None);
    }

    #[test]
    fn show_solution_steps_through() {
        let p = parse_puzzle(fixtures::DAILY).unwrap();
        let mut st = PuzzleState::new(&p).unwrap();
        let shown: Vec<String> = std::iter::from_fn(|| st.apply_next()).map(uci).collect();
        assert_eq!(shown, p.solution);
        assert!(st.is_solved() && st.failed);
    }

    #[test]
    fn any_mate_counts_on_the_final_move() {
        // Back rank: both Ra8# and Rb8# mate; the solution says Ra8.
        let fen = "6k1/5ppp/8/8/4n3/8/1R3PPP/R5K1 b - - 0 1";
        let mut st = from_fen(fen, "e4c3", &["a1a8"]);
        let not_mate = mv(st.position(), "a1a7");
        assert_eq!(st.try_move(&not_mate), Outcome::Wrong);
        let other_mate = mv(st.position(), "b2b8");
        assert_eq!(st.try_move(&other_mate), Outcome::Solved);
        assert_eq!(st.last_played(), Some(other_mate));

        // The expected one works too.
        let mut st = from_fen(fen, "e4c3", &["a1a8"]);
        let m = mv(st.position(), "a1a8");
        assert_eq!(st.try_move(&m), Outcome::Solved);
        assert!(!st.failed);
    }

    #[test]
    fn alternative_mate_only_on_the_final_move() {
        // Same mates available, but the solution wants a quiet first move: Rb8# is wrong here.
        let fen = "6k1/5ppp/8/8/4n3/8/1R3PPP/R5K1 b - - 0 1";
        let mut st = from_fen(fen, "e4c3", &["h2h3", "c3e4", "a1a8"]);
        let mate = mv(st.position(), "b2b8");
        assert_eq!(st.try_move(&mate), Outcome::Wrong);
    }

    #[test]
    fn promotion_in_solution() {
        let fen = "6k1/1P6/8/8/8/8/6PP/6K1 b - - 0 1";
        let mut st = from_fen(fen, "g8h8", &["b7b8q", "h8h7", "b8b1"]);
        assert_eq!(st.hint_square(), Some(Square::B7));
        let knight = mv(st.position(), "b7b8n");
        assert_eq!(st.try_move(&knight), Outcome::Wrong);
        let queen = mv(st.position(), "b7b8q");
        assert!(matches!(st.try_move(&queen), Outcome::Correct { reply: Some(_) }));
        let q = mv(st.position(), "b8b1");
        assert_eq!(st.try_move(&q), Outcome::Solved);
    }

    #[test]
    fn castling_in_solution() {
        let fen = "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1";
        let mut st = from_fen(fen, "h8h7", &["e1g1", "e8c8", "f1f8"]);
        // The UI may hand over the legal-move form of castling.
        let castle = st
            .position()
            .legal_moves()
            .into_iter()
            .find(|m| m.is_castle() && m.to() == Square::H1)
            .unwrap();
        match st.try_move(&castle) {
            Outcome::Correct { reply: Some(r) } => assert!(r.is_castle()),
            other => panic!("{other:?}"),
        }
        let k = mv(st.position(), "f1f8");
        assert_eq!(st.try_move(&k), Outcome::Solved);
    }
}
