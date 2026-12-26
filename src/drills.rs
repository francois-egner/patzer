//! Two exercises made from reviewed games: picking the safe one of two moves, and playing out
//! positions that were won but not converted.

use crate::games::Game;
use crate::learn::Rng;
use crate::mistakes::{Card, Schedule, uci, win_for};
use crate::review::{self, Class, GameReview};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};
use std::collections::BTreeSet;

const FILE: &str = "drills.json";
/// Positions in one session of "Safe or blunder".
pub const SESSION: usize = 10;
/// A losing move leaves at most this winning chance, and gives away at least `COST`.
const BAD: f64 = 45.0;
const COST: f64 = 15.0;
/// Positions one game may add, from your moves and from the opponent's.
const PER_SIDE: usize = 2;
/// Positions kept, the newest games first.
const KEEP: usize = 600;
/// From this winning chance on, a position counts as won.
pub const WINNING: f64 = 85.0;
/// Below this chance the win is gone.
pub const GONE: f64 = 60.0;

/// A position with one good move and one that loses.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pick {
    pub id: String,
    pub opponent: String,
    /// Unix seconds.
    pub date: i64,
    pub ply: usize,
    pub fen: String,
    /// The move that led here, as UCI.
    pub before: Option<String>,
    /// The line that begins with the good move, as UCI. Never empty.
    pub good: Vec<String>,
    pub bad: String,
    /// What the review says about the bad move.
    pub comment: String,
    /// You played the bad move, not the opponent.
    pub mine: bool,
    pub schedule: Schedule,
}

/// A game of yours that was won on the board and still not won in the end.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Won {
    /// The game's id.
    pub id: String,
    pub opponent: String,
    pub date: i64,
    pub ply: usize,
    pub fen: String,
    pub before: Option<String>,
    /// Your winning chance there, 0..100.
    pub win: f64,
    /// "loss" or "draw", and why.
    pub outcome: String,
    pub reason: String,
    pub tries: u32,
    pub converted: bool,
    /// Thrown out by the user.
    pub removed: bool,
}

/// What one reviewed game has to offer.
pub struct Found {
    pub game: String,
    pub picks: Vec<Pick>,
    pub won: Option<Won>,
}

pub fn extract(game: &Game, user: &str, rv: &GameReview, now: i64) -> Found {
    let white = game.user_is_white(user);
    let me = if white { Color::White } else { Color::Black };
    let opponent = if white { &game.black } else { &game.white }.username.clone();
    let before = |ply: usize| ply.checked_sub(1).map(|i| uci(rv.moves[i].mv));

    let mut picks = Vec::new();
    for side in [me, !me] {
        let mut found: Vec<_> = rv
            .moves
            .iter()
            .filter(|m| {
                m.color == side
                    && matches!(m.class, Class::Mistake | Class::Blunder)
                    && m.loss >= COST
                    && win_for(m.eval_after, side) <= BAD
                    && m.best_line.first().is_some_and(|b| *b != m.mv)
            })
            .collect();
        found.sort_by(|a, b| b.loss.total_cmp(&a.loss));
        picks.extend(found.into_iter().take(PER_SIDE).map(|m| Pick {
            id: format!("{}:{}", game.id, m.ply),
            opponent: opponent.clone(),
            date: game.end_time,
            ply: m.ply,
            fen: review::fen_of(&rv.positions[m.ply]),
            before: before(m.ply),
            good: m.best_line.iter().map(|b| uci(*b)).collect(),
            bad: uci(m.mv),
            comment: m.comment.clone(),
            mine: side == me,
            schedule: Schedule::new(now),
        }));
    }

    // The last time you were to move and clearly winning.
    let outcome = game.outcome_for(user);
    let unfinished = game.winner.is_none() && game.end_reason.is_empty();
    let won = (outcome != "win" && !unfinished)
        .then(|| {
            (0..rv.positions.len()).rev().find(|&i| {
                let p = &rv.positions[i];
                p.turn() == me && !p.is_game_over() && win_for(rv.evals[i], me) >= WINNING
            })
        })
        .flatten()
        .map(|ply| Won {
            id: game.id.clone(),
            opponent,
            date: game.end_time,
            ply,
            fen: review::fen_of(&rv.positions[ply]),
            before: before(ply),
            win: win_for(rv.evals[ply], me),
            outcome: outcome.into(),
            reason: game.end_reason.clone(),
            tries: 0,
            converted: false,
            removed: false,
        });
    Found { game: game.id.clone(), picks, won }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Drills {
    pub picks: Vec<Pick>,
    pub won: Vec<Won>,
    /// Games already looked through.
    seen: BTreeSet<String>,
}

impl Drills {
    pub fn load() -> Drills {
        crate::storage::load_json(FILE)
    }

    pub fn save(&self) {
        crate::storage::save_json(FILE, self);
    }

    pub fn has(&self, game: &str) -> bool {
        self.seen.contains(game)
    }

    pub fn add(&mut self, f: Found) {
        if !self.seen.insert(f.game) {
            return;
        }
        for p in f.picks {
            self.add_pick(p);
        }
        self.won.extend(f.won);
        self.won.sort_by_key(|w| std::cmp::Reverse(w.date));
        self.picks.sort_by_key(|p| std::cmp::Reverse(p.date));
        self.picks.truncate(KEEP);
    }

    fn add_pick(&mut self, p: Pick) {
        let board = crate::mistakes::board_part(&p.fen);
        if !self.picks.iter().any(|q| q.id == p.id || crate::mistakes::board_part(&q.fen) == board) {
            self.picks.push(p);
        }
    }

    /// Blunders collected before this exercise existed. Returns whether any were new.
    pub fn take_cards(&mut self, cards: &[Card], now: i64) -> bool {
        let n = self.picks.len();
        for c in cards {
            // A blunder costs 20 or more, so the position was lost afterwards.
            if c.removed || c.grade != Class::Blunder.name() || c.win - 20.0 > BAD || c.best.first() == Some(&c.played_uci) {
                continue;
            }
            self.add_pick(Pick {
                id: c.id.clone(),
                opponent: c.opponent.clone(),
                date: c.date,
                ply: c.ply,
                fen: c.fen.clone(),
                before: c.before.clone(),
                good: c.best.clone(),
                bad: c.played_uci.clone(),
                comment: c.comment.clone(),
                mine: true,
                schedule: Schedule::new(now),
            });
        }
        self.picks.len() > n
    }

    pub fn due(&self, now: i64) -> usize {
        self.picks.iter().filter(|p| p.schedule.is_due(now)).count()
    }

    /// Ids for one session, and whether it is only practice because nothing is waiting.
    pub fn session(&self, now: i64, rng: &mut Rng) -> (Vec<String>, bool) {
        let ids = |f: &dyn Fn(&Pick) -> bool| -> Vec<String> { self.picks.iter().filter(|p| f(p)).map(|p| p.id.clone()).collect() };
        let mut v = ids(&|p| p.schedule.is_due(now));
        let practice = v.is_empty();
        if practice {
            v = ids(&|_| true);
        }
        rng.shuffle(&mut v);
        v.truncate(SESSION);
        (v, practice)
    }

    /// Won games still to convert first, then the converted ones.
    pub fn won_list(&self) -> Vec<&Won> {
        let mut v: Vec<&Won> = self.won.iter().filter(|w| !w.removed).collect();
        v.sort_by_key(|w| w.converted);
        v
    }

    pub fn won_mut(&mut self, id: &str) -> Option<&mut Won> {
        self.won.iter_mut().find(|w| w.id == id)
    }
}

/// How a played-out position stands after your move and the answer to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Goes,
    Converted,
    Lost,
}

/// Moves of yours after which a win that is still there counts, and the most a try may take.
pub const HOLD: u32 = 12;
const LONGEST: u32 = 40;

/// `win` is your winning chance after your move number `moves`.
pub fn judge(win: f64, moves: u32) -> Verdict {
    if win < GONE || (moves >= LONGEST && win < WINNING) {
        Verdict::Lost
    } else if moves >= HOLD && win >= WINNING {
        Verdict::Converted
    } else {
        Verdict::Goes
    }
}

/// Whether the last position is a draw by repetition or the 50-move rule.
pub fn drawn(history: &[Chess]) -> bool {
    let Some(p) = history.last() else { return false };
    let key = crate::mistakes::board_key(p);
    p.is_stalemate()
        || p.is_insufficient_material()
        || p.halfmoves() >= 100
        || history.iter().filter(|q| crate::mistakes::board_key(q) == key).count() >= 3
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mistakes::tests::sample;

    #[test]
    fn a_game_offers_picks_and_a_won_position() {
        let (game, rv) = sample();
        // Bob (Black) blundered with 2...Qh4; Ann missed the queen, which is a miss and no blunder.
        let f = extract(&game, "bob", &rv, 5);
        assert_eq!(f.picks.len(), 1);
        let p = &f.picks[0];
        assert!(p.mine && p.bad == "d8h4" && p.good[0] == "b8c6" && p.before.as_deref() == Some("g1f3"));
        assert!(f.won.is_none(), "Bob never stood better");
        // For Ann the same position is the opponent's blunder. She won, so nothing was thrown away.
        let f = extract(&game, "Ann", &rv, 5);
        assert!(!f.picks[0].mine && f.won.is_none());
        // Had she only drawn, move 3 was the time to win.
        let drawn = Game { winner: None, end_reason: "agreement".into(), ..game.clone() };
        let w = extract(&drawn, "Ann", &rv, 5).won.unwrap();
        assert_eq!((w.ply, w.outcome.as_str(), w.opponent.as_str()), (4, "draw", "Bob"));
        assert!(w.win >= WINNING);
        // A game without a result was not thrown away either.
        let open = Game { winner: None, end_reason: String::new(), ..game };
        assert!(extract(&open, "Ann", &rv, 5).won.is_none());
    }

    #[test]
    fn games_and_old_cards_are_taken_once() {
        let (game, rv) = sample();
        let mut deck = crate::mistakes::Deck::default();
        deck.add_game(&game, Color::Black, &rv, 5);
        let mut d = Drills::default();
        assert!(d.take_cards(&deck.cards, 5) && !d.take_cards(&deck.cards, 5));
        d.add(extract(&game, "bob", &rv, 5));
        d.add(extract(&game, "bob", &rv, 5));
        assert_eq!(d.picks.len(), 1);
        assert!(d.has(&game.id));
        let mut rng = Rng::new(1);
        assert_eq!((d.due(5), d.session(5, &mut rng)), (1, (vec![d.picks[0].id.clone()], false)));
        d.picks[0].schedule.record(true, 5);
        assert_eq!(d.session(5, &mut rng).1, true, "nothing waiting: practice");
        let again: Drills = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(again.has(&game.id) && again.picks.len() == 1);
    }

    #[test]
    fn a_win_has_to_be_kept() {
        assert_eq!(judge(95.0, 3), Verdict::Goes);
        assert_eq!(judge(95.0, HOLD), Verdict::Converted);
        assert_eq!(judge(70.0, HOLD), Verdict::Goes);
        assert_eq!(judge(50.0, 2), Verdict::Lost);
        assert_eq!(judge(70.0, LONGEST), Verdict::Lost);
        let p = Chess::default();
        assert!(!drawn(&[p.clone(), p.clone()]) && drawn(&[p.clone(), p.clone(), p]));
    }
}
