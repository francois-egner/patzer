//! Your own mistakes as exercises: every serious error of a reviewed game becomes a card
//! that comes back after 1, 3, 7 and 21 days until it is learned.

use crate::games::Game;
use crate::review::{self, GameReview, MoveReview};
use serde::{Deserialize, Serialize};
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, Move, Position};

pub const DAY: i64 = 86_400;
/// Days until a card comes back, by how often it was solved in a row.
const INTERVALS: [i64; 4] = [1, 3, 7, 21];
/// Cards come back a little early, so training at 8 one day and 7 the next works.
const EARLY: i64 = 6 * 3600;
/// Most cards one game may add: the worst mistakes first.
const PER_GAME: usize = 5;
/// A move this close to the best one (in winning chance) also solves a card.
pub const CLOSE: f64 = 5.0;

/// When something is trained next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    /// Times solved in a row; past the last interval it is learned.
    pub stage: u8,
    /// Unix seconds.
    pub due: i64,
    pub right: u32,
    pub wrong: u32,
}

impl Schedule {
    pub fn new(now: i64) -> Schedule {
        Schedule { due: now, ..Default::default() }
    }

    pub fn learned(&self) -> bool {
        self.stage as usize > INTERVALS.len()
    }

    pub fn is_due(&self, now: i64) -> bool {
        !self.learned() && now >= self.due
    }

    pub fn record(&mut self, ok: bool, now: i64) {
        if ok {
            self.right += 1;
        } else {
            self.wrong += 1;
            self.stage = 0;
        }
        self.stage += 1;
        if let Some(days) = INTERVALS.get(self.stage as usize - 1) {
            self.due = now + days * DAY - EARLY;
        }
    }

    /// "due now", "tomorrow", "in 6 days", "learned".
    pub fn when(&self, now: i64) -> String {
        if self.learned() {
            return "Learned".into();
        }
        match self.due - now {
            ..=0 => "Due now".into(),
            s if s <= DAY => "Tomorrow".into(),
            s => format!("In {} days", (s + EARLY) / DAY),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card {
    /// Game id and move, so a game never adds a mistake twice.
    pub id: String,
    pub game: String,
    pub opponent: String,
    /// Unix seconds.
    pub date: i64,
    pub ply: usize,
    /// Position before the mistake.
    pub fen: String,
    /// The opponent's move that led here, as UCI.
    pub before: Option<String>,
    pub played: String,
    pub played_uci: String,
    pub grade: String,
    /// The better line, as UCI. Never empty.
    pub best: Vec<String>,
    /// A second move that is about as good.
    pub also: Option<String>,
    /// Winning chance of the best move, 0..100.
    pub win: f64,
    pub comment: String,
    pub schedule: Schedule,
    /// Thrown out by the user: kept, so reviewing the game again doesn't bring it back.
    #[serde(default)]
    pub removed: bool,
}

impl Card {
    pub fn position(&self) -> Option<Chess> {
        crate::li_explore::parse_fen(&self.fen).ok()
    }

    pub fn move_no(&self) -> String {
        format!("{}{}", self.ply / 2 + 1, if self.ply % 2 == 0 { "." } else { "..." })
    }

    pub fn is_solution(&self, uci: &str) -> bool {
        self.best.first().is_some_and(|b| b == uci) || self.also.as_deref() == Some(uci)
    }
}

pub fn uci(m: Move) -> String {
    UciMove::from_move(m, CastlingMode::Standard).to_string()
}

pub fn parse_uci(pos: &Chess, u: &str) -> Option<Move> {
    u.parse::<UciMove>().ok()?.to_move(pos).ok()
}

/// Winning chance of `color`, 0..100.
pub fn win_for(e: crate::engine::Eval, color: Color) -> f64 {
    let w = e.white_win_pct();
    if color == Color::White { w } else { 100.0 - w }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Deck {
    pub cards: Vec<Card>,
}

const FILE: &str = "mistakes.json";

impl Deck {
    pub fn load() -> Deck {
        crate::storage::load_json(FILE)
    }

    pub fn save(&self) {
        crate::storage::save_json(FILE, self);
    }

    /// Adds the serious mistakes of one side. Returns how many were new.
    pub fn add_game(&mut self, game: &Game, me: Color, rv: &GameReview, now: i64) -> usize {
        let mut found: Vec<&MoveReview> = rv
            .moves
            .iter()
            .filter(|m| m.color == me && m.class.is_serious() && !m.best_line.is_empty())
            .collect();
        found.sort_by(|a, b| b.loss.total_cmp(&a.loss));
        found.truncate(PER_GAME);
        found.sort_by_key(|m| m.ply);
        let opponent = if me == Color::White { &game.black } else { &game.white };
        let mut added = 0;
        for m in found {
            let id = format!("{}:{}", game.id, m.ply);
            let fen = review::fen_of(&rv.positions[m.ply]);
            // The same opening mistake in several games is one exercise.
            if self.cards.iter().any(|c| c.id == id || board_part(&c.fen) == board_part(&fen)) {
                continue;
            }
            // The best move is worth what the played one was, plus what that gave away.
            let win = (win_for(m.eval_after, me) + m.loss).clamp(0.0, 100.0);
            self.cards.push(Card {
                id,
                game: game.id.clone(),
                opponent: opponent.username.clone(),
                date: game.end_time,
                ply: m.ply,
                fen,
                before: m.ply.checked_sub(1).map(|i| uci(rv.moves[i].mv)),
                played: m.san.clone(),
                played_uci: uci(m.mv),
                grade: m.class.name().to_string(),
                best: m.best_line.iter().map(|b| uci(*b)).collect(),
                also: m.second.map(uci),
                win,
                comment: m.comment.clone(),
                schedule: Schedule::new(now),
                removed: false,
            });
            added += 1;
        }
        added
    }

    pub fn active(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(|c| !c.removed)
    }

    /// Ids of the cards to train now, the longest waiting first.
    pub fn due(&self, now: i64) -> Vec<String> {
        let mut v: Vec<&Card> = self.active().filter(|c| c.schedule.is_due(now)).collect();
        v.sort_by_key(|c| c.schedule.due);
        v.into_iter().map(|c| c.id.clone()).collect()
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.id == id)
    }
}

/// Pieces, side to move, castling and en passant: a FEN without its move counters.
pub fn board_part(fen: &str) -> &str {
    match fen.match_indices(' ').nth(3) {
        Some((i, _)) => &fen[..i],
        None => fen,
    }
}

pub fn board_key(pos: &Chess) -> String {
    board_part(&review::fen_of(pos)).to_string()
}

/// The side that has to find the move.
pub fn solver(pos: &Chess) -> Color {
    pos.turn()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::engine::{EngineLine, Eval};
    use crate::games::{Player, Source};

    /// Black hangs the queen with 2...Qh4, White misses it with 3. d3.
    pub fn sample() -> (Game, GameReview) {
        let pgn = "[TimeControl \"600\"]\n\n1. e4 {[%clk 0:10:00]} e5 {[%clk 0:10:00]} 2. Nf3 {[%clk 0:09:50]} Qh4 {[%clk 0:09:58]} 3. d3 {[%clk 0:09:20]} Qd8 {[%clk 0:09:30]} *";
        let game = Game {
            source: Source::Lichess,
            id: "lichessabc".into(),
            pgn: pgn.into(),
            end_time: 1_000_000,
            time_class: "rapid".into(),
            white: Player { username: "Ann".into(), rating: 1500 },
            black: Player { username: "Bob".into(), rating: 1400 },
            winner: Some(Color::White),
            end_reason: "resignation".into(),
        };
        let l = |cp: i32, pv: &str| vec![EngineLine { eval: Eval::Cp(cp), pv: vec![pv.into()] }];
        let analysis = vec![
            l(30, "e2e4"), l(30, "e7e5"), l(30, "g1f3"), l(30, "b8c6"), l(900, "f3h4"), l(40, "d8d8"), l(40, "g1f3"),
        ];
        let rv = review::build_review(review::parse_pgn(pgn).unwrap(), &analysis);
        (game, rv)
    }

    #[test]
    fn mistakes_become_cards_once() {
        let (game, rv) = sample();
        let mut d = Deck::default();
        assert_eq!(d.add_game(&game, Color::Black, &rv, 100), 1);
        assert_eq!(d.add_game(&game, Color::Black, &rv, 100), 0, "not twice");
        let c = d.cards[0].clone();
        assert_eq!((c.played.as_str(), c.move_no().as_str(), c.opponent.as_str()), ("Qh4", "2...", "Ann"));
        assert!(c.is_solution("b8c6") && !c.is_solution("d8h4"));
        assert_eq!(c.before.as_deref(), Some("g1f3"));
        let pos = c.position().unwrap();
        assert_eq!(solver(&pos), Color::Black);
        assert!(parse_uci(&pos, &c.best[0]).is_some());
        assert!((c.win - win_for(Eval::Cp(30), Color::Black)).abs() < 0.01, "{}", c.win);
        // White's missed queen is a card for White.
        assert_eq!(d.add_game(&game, Color::White, &rv, 100), 1);
        assert_eq!(d.cards[1].best, ["f3h4"]);
        // A removed card stays away.
        d.cards[0].removed = true;
        assert_eq!(d.add_game(&game, Color::Black, &rv, 100), 0);
        assert_eq!(d.due(100).len(), 1);
    }

    #[test]
    fn cards_come_back_after_1_3_7_21_days() {
        let mut s = Schedule::new(0);
        assert!(s.is_due(0));
        let mut now = 0;
        for days in [1, 3, 7, 21] {
            s.record(true, now);
            assert!(!s.is_due(now + (days - 1) * DAY), "{days}");
            now += days * DAY;
            assert!(s.is_due(now), "{days}");
        }
        s.record(true, now);
        assert!(s.learned() && !s.is_due(now + 1000 * DAY));
        // A miss starts over from one day.
        let mut s = Schedule { stage: 3, ..Default::default() };
        s.record(false, 0);
        assert!(s.is_due(DAY) && s.when(0) == "Tomorrow");
        s.record(true, DAY);
        assert_eq!(s.when(DAY), "In 3 days");
    }
}
