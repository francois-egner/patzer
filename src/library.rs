//! Your own games, kept so that a position can be looked up in them.

use crate::games::Game;
use crate::mistakes::board_key;
use crate::review;
use crate::scout::Tally;
use serde::{Deserialize, Serialize};
use shakmaty::Chess;
use shakmaty::san::SanPlus;
use std::collections::HashSet;

const FILE: &str = "library.json";
/// Games kept, the newest first.
const KEEP: usize = 3000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub game: Game,
    /// The name you played it under.
    pub user: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub games: Vec<Entry>,
}

/// One game that reached the position.
pub struct Hit {
    pub entry: Entry,
    /// Half-moves before the position.
    pub ply: usize,
    /// What was played there, in SAN; `None` when the game ended.
    pub next: Option<String>,
}

#[derive(Default)]
pub struct Matches {
    /// Newest first.
    pub hits: Vec<Hit>,
    /// What was played from there, most frequent first.
    pub next: Vec<(String, Tally)>,
}

impl Library {
    pub fn load() -> Library {
        crate::storage::load_json(FILE)
    }

    pub fn save(&self) {
        crate::storage::save_json(FILE, self);
    }

    /// Adds games of yours. Returns whether any were new.
    pub fn add<'a>(&mut self, games: impl IntoIterator<Item = &'a Game>, user: &str) -> bool {
        let mut have: HashSet<(&'static str, String)> = self.games.iter().map(|e| (e.game.source.name(), e.game.id.clone())).collect();
        let before = self.games.len();
        for g in games {
            if have.insert((g.source.name(), g.id.clone())) {
                self.games.push(Entry { game: g.clone(), user: user.to_string() });
            }
        }
        if self.games.len() == before {
            return false;
        }
        self.games.sort_by_key(|e| std::cmp::Reverse(e.game.end_time));
        self.games.truncate(KEEP);
        true
    }
}

/// The games that reached this position, by any order of moves.
pub fn find(games: &[Entry], pos: &Chess) -> Matches {
    let key = board_key(pos);
    let mut out = Matches::default();
    let mut tallies: Vec<(String, Tally)> = Vec::new();
    for e in games {
        let Ok(p) = review::parse_pgn(&e.game.pgn) else { continue };
        let Some(ply) = p.positions.iter().position(|q| board_key(q) == key) else { continue };
        let next = p.moves.get(ply).map(|m| SanPlus::from_move(p.positions[ply].clone(), *m).to_string());
        if let Some(san) = &next {
            let i = tallies.iter().position(|t| t.0 == *san).unwrap_or_else(|| {
                tallies.push((san.clone(), Tally::default()));
                tallies.len() - 1
            });
            tallies[i].1.add(e.game.outcome_for(&e.user));
        }
        out.hits.push(Hit { entry: e.clone(), ply, next });
    }
    tallies.sort_by_key(|t| std::cmp::Reverse(t.1.games));
    out.next = tallies;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::{Player, Source};
    use shakmaty::{Color, Position};

    #[test]
    fn a_position_is_found_by_any_move_order() {
        let game = |id: &str, moves: &str, date, winner| Game {
            source: Source::Lichess,
            id: id.into(),
            pgn: format!("{moves} *"),
            end_time: date,
            time_class: "blitz".into(),
            white: Player { username: "Ann".into(), rating: 0 },
            black: Player { username: "Bob".into(), rating: 0 },
            winner,
            end_reason: String::new(),
        };
        let games = [
            game("a", "1. e4 e5 2. Nf3 Nc6", 1, Some(Color::White)),
            game("b", "1. Nf3 e5 2. e4 d6", 3, Some(Color::Black)),
            game("c", "1. d4 d5", 2, None),
        ];
        let mut lib = Library::default();
        assert!(lib.add(&games, "ann"));
        assert!(!lib.add(&games, "ann"));
        assert_eq!(lib.games.iter().map(|e| e.game.id.as_str()).collect::<String>(), "bca");
        let p = review::parse_pgn("1. e4 e5 2. Nf3 *").unwrap();
        let m = find(&lib.games, p.positions.last().unwrap());
        assert_eq!(m.hits.iter().map(|h| (h.entry.game.id.as_str(), h.ply)).collect::<Vec<_>>(), [("b", 3), ("a", 3)]);
        assert_eq!(m.next.len(), 2);
        assert_eq!(find(&lib.games, &Chess::default()).hits.len(), 3);
        let mut after = Chess::default();
        after.play_unchecked(p.moves[0]);
        assert_eq!(find(&lib.games, &after).next[0].0, "e5");
    }
}
