//! Your openings: one tree of saved moves per colour, drilled line by line, and compared
//! with the games you play.

use crate::li_explore::{self as lx, Tree};
use crate::mistakes::{Schedule, board_key, uci};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Move, Position};
use std::collections::{BTreeMap, HashMap};

/// Longest line that is saved, in half-moves.
const MAX_PLIES: usize = 60;
const FILE: &str = "openings.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    white: String,
    black: String,
    progress: BTreeMap<String, Schedule>,
}

pub struct Book {
    trees: [Tree; 2],
    /// Training progress by line.
    progress: BTreeMap<String, Schedule>,
}

/// Where a game left the saved openings.
#[derive(Debug, PartialEq)]
pub enum Departure {
    /// You played something else than you saved.
    You { ply: usize, saved: Vec<String> },
    /// The opponent's move has no saved answer.
    Opponent { ply: usize },
    /// Your saved line simply ended here.
    End { ply: usize },
}

fn side(c: Color) -> usize {
    if c == Color::White { 0 } else { 1 }
}

/// Copies everything below `from` in `src` to `to` in `dst`. Returns how many moves were new.
fn merge(src: &Tree, from: usize, dst: &mut Tree, to: usize, depth: usize) -> usize {
    if depth >= MAX_PLIES {
        return 0;
    }
    let mut n = 0;
    for &c in &src.nodes[from].children {
        if let Some(m) = src.nodes[c].mv {
            let had = dst.nodes.len();
            let id = dst.play(to, m);
            n += dst.nodes.len() - had;
            n += merge(src, c, dst, id, depth + 1);
        }
    }
    n
}

impl Default for Book {
    fn default() -> Book {
        Book { trees: [Tree::new(Chess::default()), Tree::new(Chess::default())], progress: BTreeMap::new() }
    }
}

impl Book {
    pub fn load() -> Book {
        let s: Saved = crate::storage::load_json(FILE);
        let tree = |pgn: &str| lx::parse_pgn_tree(pgn).unwrap_or_else(|_| Tree::new(Chess::default()));
        Book { trees: [tree(&s.white), tree(&s.black)], progress: s.progress }
    }

    pub fn save(&self) {
        let s = Saved {
            white: lx::write_pgn(&self.trees[0]),
            black: lx::write_pgn(&self.trees[1]),
            progress: self.progress.clone(),
        };
        crate::storage::save_json(FILE, &s);
    }

    pub fn tree(&self, c: Color) -> &Tree {
        &self.trees[side(c)]
    }

    /// Saves one line of moves from the normal start. Returns how many moves were new.
    pub fn add_line(&mut self, c: Color, moves: &[Move]) -> usize {
        let t = &mut self.trees[side(c)];
        let had = t.nodes.len();
        let mut at = 0;
        for m in moves.iter().take(MAX_PLIES) {
            at = t.play(at, *m);
        }
        t.nodes.len() - had
    }

    /// Saves every line of a PGN (several games or chapters are fine). Returns how many moves were new.
    pub fn add_pgn(&mut self, c: Color, text: &str) -> Result<usize, String> {
        let mut trees = Vec::new();
        for g in lx::split_pgn_games(text) {
            let t = lx::parse_pgn_tree(&g)?;
            if *t.root_pos() != Chess::default() {
                return Err("Openings must start from the normal start position.".into());
            }
            trees.push(t);
        }
        if trees.iter().all(|t| t.nodes.len() < 2) {
            return Err("There are no moves in that text.".into());
        }
        Ok(trees.iter().map(|t| merge(t, 0, &mut self.trees[side(c)], 0, 0)).sum())
    }

    /// Every saved line as node ids, first move to last. Lines without a move of yours are left out.
    pub fn lines(&self, c: Color) -> Vec<Vec<usize>> {
        let t = self.tree(c);
        let mut out = Vec::new();
        let mut stack = vec![0];
        while let Some(n) = stack.pop() {
            let ch = &t.nodes[n].children;
            if ch.is_empty() && n != 0 {
                let path = t.path(n);
                if path.len() > side(c) {
                    out.push(path);
                }
            }
            stack.extend(ch.iter().rev());
        }
        out
    }

    fn key(&self, c: Color, line: &[usize]) -> String {
        let t = self.tree(c);
        let mut k = String::from(if c == Color::White { "w" } else { "b" });
        for m in line.iter().filter_map(|&i| t.nodes[i].mv) {
            k.push(' ');
            k.push_str(&uci(m));
        }
        k
    }

    pub fn schedule(&self, c: Color, line: &[usize]) -> Schedule {
        self.progress.get(&self.key(c, line)).cloned().unwrap_or_default()
    }

    pub fn record(&mut self, c: Color, line: &[usize], ok: bool, now: i64) {
        self.progress.entry(self.key(c, line)).or_default().record(ok, now);
    }

    pub fn due(&self, c: Color, now: i64) -> Vec<Vec<usize>> {
        self.lines(c).into_iter().filter(|l| self.schedule(c, l).is_due(now)).collect()
    }

    /// Takes out a line, but keeps the moves other lines share with it.
    pub fn remove(&mut self, c: Color, line: &[usize]) {
        self.progress.remove(&self.key(c, line));
        let t = &mut self.trees[side(c)];
        let mut at = line.last().copied().unwrap_or(0);
        while at != 0 {
            let p = t.delete(at);
            if !t.nodes[p].children.is_empty() {
                break;
            }
            at = p;
        }
    }

    /// "1. e4 e5 2. Nf3"
    pub fn text(&self, c: Color, line: &[usize]) -> String {
        let t = self.tree(c);
        let mut out = Vec::new();
        for &id in line {
            let parent = t.nodes[id].parent.unwrap_or(0);
            if let Some(n) = lx::move_number(&t.nodes[parent].pos, false) {
                out.push(n);
            }
            out.push(t.nodes[id].san.clone());
        }
        out.join(" ")
    }

    /// Where a game left your openings as `c`. Compares positions, so another move order still counts.
    pub fn compare(&self, c: Color, positions: &[Chess], moves: &[Move]) -> Option<Departure> {
        let t = self.tree(c);
        let mut known: HashMap<String, Vec<usize>> = HashMap::new();
        let mut stack = vec![0];
        while let Some(n) = stack.pop() {
            let ch = &t.nodes[n].children;
            if !ch.is_empty() {
                known.entry(board_key(&t.nodes[n].pos)).or_default().extend(ch);
                stack.extend(ch);
            }
        }
        if known.is_empty() {
            return None;
        }
        for (ply, m) in moves.iter().enumerate() {
            let Some(next) = known.get(&board_key(&positions[ply])) else { return Some(Departure::End { ply }) };
            if next.iter().any(|&n| t.nodes[n].mv == Some(*m)) {
                continue;
            }
            if positions[ply].turn() == c {
                let mut saved: Vec<String> = next.iter().map(|&n| t.nodes[n].san.clone()).collect();
                saved.dedup();
                return Some(Departure::You { ply, saved });
            }
            return Some(Departure::Opponent { ply });
        }
        Some(Departure::End { ply: moves.len() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::parse_pgn;

    fn book() -> Book {
        let mut b = Book::default();
        let n = b.add_pgn(Color::White, "1. e4 e5 (1... c5 2. Nf3 d6 3. d4) 2. Nf3 Nc6 3. Bb5 *").unwrap();
        assert_eq!(n, 9);
        b
    }

    fn compare(b: &Book, c: Color, pgn: &str) -> Option<Departure> {
        let g = parse_pgn(pgn).unwrap();
        b.compare(c, &g.positions, &g.moves)
    }

    #[test]
    fn lines_are_listed_scheduled_and_removed() {
        let mut b = book();
        let lines = b.lines(Color::White);
        let texts: Vec<String> = lines.iter().map(|l| b.text(Color::White, l)).collect();
        assert_eq!(texts, ["1. e4 e5 2. Nf3 Nc6 3. Bb5", "1. e4 c5 2. Nf3 d6 3. d4"]);
        assert_eq!(b.due(Color::White, 10).len(), 2);
        b.record(Color::White, &lines[0], true, 10);
        assert_eq!(b.due(Color::White, 10).len(), 1);
        // The same moves again add nothing.
        assert_eq!(b.add_pgn(Color::White, "1. e4 e5 2. Nf3 *").unwrap(), 0);
        // Removing one keeps the shared 1. e4.
        b.remove(Color::White, &lines[0]);
        assert_eq!(b.lines(Color::White).len(), 1);
        assert_eq!(b.text(Color::White, &b.lines(Color::White)[0]), "1. e4 c5 2. Nf3 d6 3. d4");
        b.remove(Color::White, &lines[1]);
        assert!(b.lines(Color::White).is_empty());
        assert!(b.add_pgn(Color::White, "[FEN \"8/8/8/4k3/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 *").is_err());
        assert!(b.add_pgn(Color::White, "hello").is_err());
    }

    #[test]
    fn a_black_line_needs_a_black_move() {
        let mut b = Book::default();
        b.add_pgn(Color::Black, "1. d4 (1. e4 e5) *").unwrap();
        assert_eq!(b.lines(Color::Black).len(), 1);
    }

    #[test]
    fn games_are_compared_by_position() {
        let b = book();
        let w = Color::White;
        assert_eq!(compare(&b, w, "1. e4 e5 2. Nf3 Nc6 3. Bc4 *"), Some(Departure::You { ply: 4, saved: vec!["Bb5".into()] }));
        assert_eq!(compare(&b, w, "1. e4 e6 *"), Some(Departure::Opponent { ply: 1 }));
        assert_eq!(compare(&b, w, "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 *"), Some(Departure::End { ply: 5 }));
        // Another move order reaches the same Sicilian.
        assert_eq!(compare(&b, w, "1. e4 c5 2. Nf3 d6 3. d4 cxd4 *"), Some(Departure::End { ply: 5 }));
        assert_eq!(compare(&b, Color::Black, "1. e4 *"), None);
    }

    #[test]
    fn a_book_survives_saving() {
        let b = book();
        let pgn = lx::write_pgn(b.tree(Color::White));
        let again = lx::parse_pgn_tree(&pgn).unwrap();
        assert_eq!(again.nodes.len(), 10);
        // An empty book too.
        assert_eq!(lx::parse_pgn_tree(&lx::write_pgn(&Tree::new(Chess::default()))).unwrap().nodes.len(), 1);
    }
}
