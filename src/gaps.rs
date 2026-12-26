//! Replies people really play that your saved openings have no answer to.

use crate::li_explore::Tree;
use crate::mistakes::{board_key, uci};
use shakmaty::{Color, Move, Position};
use std::collections::HashSet;

/// Rarer than once in this many games is not worth a line.
const RARE: f64 = 0.01;
/// Positions looked up at most: Lichess asks apps to go easy on it.
pub const LOOKUPS: usize = 40;
pub const SHOWN: usize = 12;

#[derive(Clone, Debug)]
pub struct Gap {
    /// Your moves and theirs, up to the reply without an answer.
    pub line: Vec<Move>,
    /// How often a game of yours gets there, 0..1.
    pub chance: f64,
}

impl Gap {
    pub fn one_in(&self) -> u32 {
        (1.0 / self.chance).round().max(1.0) as u32
    }
}

pub struct Found {
    /// Most frequent first.
    pub gaps: Vec<Gap>,
    /// Set when the search ended early.
    pub error: Option<String>,
}

/// Walks through the saved lines, the most frequent positions first. `replies` tells how often
/// each move (UCI) is played after these moves.
pub fn find(tree: &Tree, me: Color, mut replies: impl FnMut(&[String]) -> Result<Vec<(String, u64)>, String>) -> Found {
    // Another move order may reach a position that has an answer.
    let answered: HashSet<String> = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(i, n)| n.pos.turn() == me && !n.children.is_empty() && (*i == 0 || is_linked(tree, *i)))
        .map(|(_, n)| board_key(&n.pos))
        .collect();
    let mut open = vec![(0usize, 1.0f64)];
    let mut gaps: Vec<Gap> = Vec::new();
    let mut found: HashSet<String> = HashSet::new();
    let mut lookups = 0;
    let mut error = None;
    while let Some(i) = (0..open.len()).max_by(|&a, &b| open[a].1.total_cmp(&open[b].1)) {
        let (at, chance) = open.swap_remove(i);
        if chance < RARE {
            break;
        }
        let node = &tree.nodes[at];
        // The end of a line: nothing is prepared from here on, which is no gap.
        if node.children.is_empty() {
            continue;
        }
        if node.pos.turn() == me {
            let share = chance / node.children.len() as f64;
            open.extend(node.children.iter().map(|&c| (c, share)));
            continue;
        }
        if lookups == LOOKUPS {
            break;
        }
        lookups += 1;
        let played = match replies(&tree.path_uci(at)) {
            Ok(p) => p,
            Err(e) => {
                error = Some(e);
                break;
            }
        };
        let total: u64 = played.iter().map(|p| p.1).sum();
        if total == 0 {
            continue;
        }
        for (u, n) in played {
            let share = chance * n as f64 / total as f64;
            if let Some(&c) = node.children.iter().find(|&&c| tree.nodes[c].mv.is_some_and(|m| uci(m) == u)) {
                // Their move is saved, but no answer to it: still a gap.
                if !tree.nodes[c].children.is_empty() {
                    open.push((c, share));
                    continue;
                }
            }
            let Some(m) = crate::mistakes::parse_uci(&node.pos, &u).filter(|_| share >= RARE) else { continue };
            let mut after = node.pos.clone();
            after.play_unchecked(m);
            let key = board_key(&after);
            if answered.contains(&key) || !found.insert(key) {
                continue;
            }
            let line = tree.path(at).into_iter().filter_map(|i| tree.nodes[i].mv).chain([m]).collect();
            gaps.push(Gap { line, chance: share });
        }
    }
    gaps.sort_by(|a, b| b.chance.total_cmp(&a.chance));
    gaps.truncate(SHOWN);
    Found { gaps, error }
}

/// Removed lines stay in the list of nodes without a parent that knows them.
fn is_linked(tree: &Tree, mut at: usize) -> bool {
    while let Some(p) = tree.nodes[at].parent {
        if !tree.nodes[p].children.contains(&at) {
            return false;
        }
        at = p;
    }
    true
}

/// The Lichess rating groups around a rating, as the opening explorer names them.
pub fn rating_groups(rating: u32) -> String {
    const GROUPS: [u32; 9] = [0, 1000, 1200, 1400, 1600, 1800, 2000, 2200, 2500];
    let i = GROUPS.iter().rposition(|g| *g <= rating).unwrap_or(0);
    let v: Vec<String> = GROUPS[i.saturating_sub(1)..(i + 2).min(GROUPS.len())].iter().map(u32::to_string).collect();
    v.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repertoire::Book;

    /// Shares of replies after "e2e4" and after "e2e4 e7e5 g1f3".
    fn people(play: &[String]) -> Result<Vec<(String, u64)>, String> {
        let r = |v: &[(&str, u64)]| Ok(v.iter().map(|(u, n)| (u.to_string(), *n)).collect());
        match play.join(" ").as_str() {
            "e2e4" => r(&[("e7e5", 50), ("c7c5", 30), ("e7e6", 19), ("a7a5", 1), ("h7h6", 0)]),
            "e2e4 e7e5 g1f3" => r(&[("b8c6", 80), ("d7d6", 20)]),
            other => panic!("asked for {other}"),
        }
    }

    #[test]
    fn unanswered_replies_are_ranked() {
        let mut b = Book::default();
        b.add_pgn(Color::White, "1. e4 e5 (1... c5 2. Nf3) 2. Nf3 Nc6 3. Bb5 *").unwrap();
        let f = find(b.tree(Color::White), Color::White, people);
        let lines: Vec<String> = f.gaps.iter().map(|g| g.line.iter().map(|m| uci(*m)).collect::<Vec<_>>().join(" ")).collect();
        assert_eq!(lines, ["e2e4 e7e6", "e2e4 e7e5 g1f3 d7d6", "e2e4 a7a5"]);
        assert_eq!((f.gaps[0].one_in(), f.gaps[1].one_in()), (5, 10));
        // Lichess refuses: what was found so far stays.
        let mut n = 0;
        let f = find(b.tree(Color::White), Color::White, |p| {
            n += 1;
            if n > 1 { Err("slow down".into()) } else { people(p) }
        });
        assert_eq!((f.gaps.len(), f.error.as_deref()), (2, Some("slow down")));
        // An answer closes the gap; an empty book has none.
        b.add_pgn(Color::White, "1. e4 e6 2. d4 *").unwrap();
        assert_eq!(find(b.tree(Color::White), Color::White, people).gaps.len(), 2);
        assert!(find(b.tree(Color::Black), Color::Black, people).gaps.is_empty());
    }

    #[test]
    fn a_removed_line_is_a_gap_again() {
        let mut b = Book::default();
        b.add_pgn(Color::White, "1. e4 e5 (1... c5 2. Nf3) 2. Nf3 *").unwrap();
        let gone = b.lines(Color::White)[1].clone();
        b.remove(Color::White, &gone);
        let f = find(b.tree(Color::White), Color::White, people);
        assert_eq!(uci(f.gaps[0].line[1]), "c7c5");
    }

    #[test]
    fn groups_around_a_rating() {
        assert_eq!(rating_groups(1530), "1200,1400,1600");
        assert_eq!(rating_groups(700), "0,1000");
        assert_eq!(rating_groups(2700), "2200,2500");
    }
}
