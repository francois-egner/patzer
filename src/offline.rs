//! Games against Stockfish on this Mac: no account, no internet, from any position.

use crate::games::{Game, Player, Source};
use crate::li_explore::parse_fen;
use crate::mistakes::{board_key, parse_uci, uci};
use serde::{Deserialize, Serialize};
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position};

pub struct Level {
    pub name: &'static str,
    pub about: &'static str,
    /// How many of 100 moves are picked at random. Stockfish alone can't play this badly.
    pub random: usize,
    /// Stockfish's own strength setting; None is full strength.
    pub elo: Option<u32>,
}

pub const LEVELS: [Level; 8] = [
    Level { name: "First steps", about: "Plays many moves at random.", random: 45, elo: Some(1320) },
    Level { name: "Beginner", about: "Plays every fifth move at random.", random: 20, elo: Some(1320) },
    Level { name: "Casual", about: "Stockfish set to 1320, its lowest strength.", random: 0, elo: Some(1320) },
    Level { name: "Club", about: "Stockfish set to 1600.", random: 0, elo: Some(1600) },
    Level { name: "Strong club", about: "Stockfish set to 1900.", random: 0, elo: Some(1900) },
    Level { name: "Expert", about: "Stockfish set to 2200.", random: 0, elo: Some(2200) },
    Level { name: "Master", about: "Stockfish set to 2600.", random: 0, elo: Some(2600) },
    Level { name: "Full strength", about: "Nobody beats this one.", random: 0, elo: None },
];

/// Finished games that are kept.
const KEEP: usize = 30;
const FILE: &str = "offline.json";
pub const ME: &str = "You";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ending {
    /// None for a draw.
    pub white_won: Option<bool>,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OfflineGame {
    /// Start time, which also names the game.
    pub id: i64,
    pub level: usize,
    pub me_white: bool,
    /// Set when the game began from another position than the normal start.
    pub start: Option<String>,
    /// UCI moves.
    pub moves: Vec<String>,
    pub ending: Option<Ending>,
}

impl OfflineGame {
    pub fn new(id: i64, level: usize, me_white: bool, start: Option<&Chess>) -> OfflineGame {
        let start = start.filter(|p| **p != Chess::default()).map(crate::review::fen_of);
        let mut g = OfflineGame { id, level: level.min(LEVELS.len() - 1), me_white, start, moves: Vec::new(), ending: None };
        g.ending = natural_end(&g.positions());
        g
    }

    pub fn me(&self) -> Color {
        if self.me_white { Color::White } else { Color::Black }
    }

    pub fn level(&self) -> &'static Level {
        &LEVELS[self.level.min(LEVELS.len() - 1)]
    }

    pub fn start_pos(&self) -> Chess {
        self.start.as_deref().and_then(|f| parse_fen(f).ok()).unwrap_or_default()
    }

    /// The start and the position after every move.
    pub fn positions(&self) -> Vec<Chess> {
        let mut pos = self.start_pos();
        let mut out = vec![pos.clone()];
        for u in &self.moves {
            let Some(m) = parse_uci(&pos, u) else { break };
            pos.play_unchecked(m);
            out.push(pos.clone());
        }
        out
    }

    pub fn play(&mut self, m: Move) {
        if self.ending.is_none() {
            self.moves.push(uci(m));
            self.ending = natural_end(&self.positions());
        }
    }

    pub fn resign(&mut self) {
        self.ending = Some(Ending { white_won: Some(!self.me_white), reason: "resignation".into() });
    }

    /// Takes back your last move, and Stockfish's answer to it.
    pub fn take_back(&mut self) -> bool {
        let first_is_mine = self.start_pos().turn() == self.me();
        // Index of my last move.
        let Some(i) = (0..self.moves.len()).rev().find(|i| (i % 2 == 0) == first_is_mine) else { return false };
        self.moves.truncate(i);
        self.ending = None;
        true
    }

    /// Moves as text: "1. e4", "1... e5".
    pub fn sans(&self) -> Vec<String> {
        let ps = self.positions();
        self.moves
            .iter()
            .zip(&ps)
            .filter_map(|(u, p)| Some(SanPlus::from_move(p.clone(), parse_uci(p, u)?).to_string()))
            .collect()
    }

    pub fn result_text(&self) -> String {
        match &self.ending {
            None => "Game running".into(),
            Some(Ending { white_won: None, reason }) => format!("Draw by {reason}"),
            Some(Ending { white_won: Some(w), reason }) if *w == self.me_white => format!("You won by {reason}"),
            Some(Ending { reason, .. }) => format!("You lost by {reason}"),
        }
    }

    pub fn outcome(&self) -> &'static str {
        match self.ending.as_ref().and_then(|e| e.white_won) {
            None => "draw",
            Some(w) if w == self.me_white => "win",
            _ => "loss",
        }
    }

    /// The finished game for the review screen, which only reads games from the normal start.
    pub fn to_game(&self) -> Option<Game> {
        let e = self.ending.as_ref()?;
        if self.start.is_some() || self.moves.is_empty() {
            return None;
        }
        let bot = format!("Stockfish ({})", self.level().name);
        let (white, black) = if self.me_white { (ME.to_string(), bot) } else { (bot, ME.to_string()) };
        let result = match e.white_won {
            Some(true) => "1-0",
            Some(false) => "0-1",
            None => "1/2-1/2",
        };
        let mut text = String::new();
        for (i, s) in self.sans().iter().enumerate() {
            if i % 2 == 0 {
                text += &format!("{}. ", i / 2 + 1);
            }
            text += s;
            text.push(' ');
        }
        let player = |username: String| Player { username, rating: 0 };
        Some(Game {
            source: Source::Local,
            id: format!("local{}", self.id),
            pgn: format!("[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n\n{text}{result}\n"),
            end_time: self.id,
            time_class: "untimed".into(),
            white: player(white),
            black: player(black),
            winner: e.white_won.map(|w| if w { Color::White } else { Color::Black }),
            end_reason: e.reason.clone(),
        })
    }
}

/// Mate, stalemate and the draws that end a game by themselves here.
fn natural_end(ps: &[Chess]) -> Option<Ending> {
    let pos = ps.last()?;
    let draw = |r: &str| Some(Ending { white_won: None, reason: r.into() });
    if pos.is_checkmate() {
        return Some(Ending { white_won: Some(pos.turn() == Color::Black), reason: "checkmate".into() });
    }
    if pos.is_stalemate() {
        return draw("stalemate");
    }
    if pos.is_insufficient_material() {
        return draw("insufficient material");
    }
    if pos.halfmoves() >= 100 {
        return draw("the 50-move rule");
    }
    let key = board_key(pos);
    if ps.iter().filter(|p| board_key(p) == key).count() >= 3 {
        return draw("repetition");
    }
    None
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub current: Option<OfflineGame>,
    /// Newest first.
    pub finished: Vec<OfflineGame>,
}

impl Shelf {
    pub fn load() -> Shelf {
        crate::storage::load_json(FILE)
    }

    pub fn save(&self) {
        crate::storage::save_json(FILE, self);
    }

    /// Puts the current game on the list once it is over (again, after a takeback).
    pub fn file_finished(&mut self) {
        let Some(g) = &self.current else { return };
        self.finished.retain(|f| f.id != g.id);
        if g.ending.is_some() && !g.moves.is_empty() {
            self.finished.insert(0, g.clone());
            self.finished.truncate(KEEP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(g: &mut OfflineGame, moves: &str) {
        for u in moves.split_whitespace() {
            let m = parse_uci(g.positions().last().unwrap(), u).unwrap();
            g.play(m);
        }
    }

    #[test]
    fn a_mate_ends_the_game_and_can_be_reviewed() {
        let mut g = OfflineGame::new(5, 2, false, None);
        play(&mut g, "f2f3 e7e5 g2g4 d8h4");
        assert_eq!(g.result_text(), "You won by checkmate");
        assert_eq!(g.outcome(), "win");
        let r = g.to_game().unwrap();
        assert_eq!(r.outcome_for(ME), "win");
        assert_eq!(crate::review::parse_pgn(&r.pgn).unwrap().moves.len(), 4);
        let mut s = Shelf { current: Some(g), ..Default::default() };
        s.file_finished();
        s.file_finished();
        assert_eq!(s.finished.len(), 1);
        assert!(s.current.as_mut().unwrap().take_back());
        s.file_finished();
        assert!(s.finished.is_empty());
        assert_eq!(s.current.unwrap().moves.len(), 3);
    }

    #[test]
    fn takebacks_return_to_my_move() {
        let mut g = OfflineGame::new(1, 0, true, None);
        assert!(!g.take_back());
        play(&mut g, "e2e4 e7e5 g1f3 b8c6");
        assert!(g.take_back());
        assert_eq!(g.moves, ["e2e4", "e7e5"]);
        // Also while Stockfish is still thinking.
        play(&mut g, "g1f3");
        assert!(g.take_back());
        assert_eq!(g.moves.len(), 2);
        // As Black, White's opening move stays.
        let mut g = OfflineGame::new(1, 0, false, None);
        play(&mut g, "e2e4 e7e5");
        assert!(g.take_back());
        assert_eq!(g.moves, ["e2e4"]);
        assert!(!g.take_back());
    }

    #[test]
    fn draws_and_custom_positions() {
        let mut g = OfflineGame::new(1, 0, true, None);
        play(&mut g, "g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8");
        assert_eq!(g.result_text(), "Draw by repetition");
        let pos = parse_fen("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1").unwrap();
        let mut g = OfflineGame::new(1, 0, true, Some(&pos));
        assert!(g.start.is_some());
        g.resign();
        assert!(g.to_game().is_none(), "reviews start from the normal position");
        assert_eq!(g.result_text(), "You lost by resignation");
    }

    #[test]
    fn stockfish_picks_legal_moves_at_every_strength() {
        if crate::engine::find_stockfish().is_none() {
            return;
        }
        let mut e = crate::engine::Engine::start(1, 16).unwrap();
        let fen = crate::review::fen_of(&Chess::default());
        for l in LEVELS.iter() {
            let u = e.choose_move(&fen, l.elo, 30).unwrap();
            assert!(parse_uci(&Chess::default(), &u).is_some(), "{u}");
        }
        // Analysis afterwards still searches at full strength.
        assert!(!e.analyse(&fen, true, 8, 500).unwrap().is_empty());
    }
}
