//! What a player's recent games say about their openings: which moves they choose, how they
//! score with them, and where they lose most.

use crate::games::Game;
use crate::insights::family;
use crate::review;
use shakmaty::san::SanPlus;
use std::collections::BTreeMap;

/// Games looked at.
pub const GAMES: usize = 200;
/// Half-moves of each game that count as opening.
pub const DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
}

impl Tally {
    pub fn add(&mut self, outcome: &str) {
        self.games += 1;
        self.wins += (outcome == "win") as u32;
        self.draws += (outcome == "draw") as u32;
    }

    pub fn losses(&self) -> u32 {
        self.games - self.wins - self.draws
    }

    /// Points per game in percent: a draw counts half.
    pub fn score(&self) -> f64 {
        if self.games == 0 { 0.0 } else { (self.wins as f64 + self.draws as f64 / 2.0) * 100.0 / self.games as f64 }
    }
}

struct Line {
    white: bool,
    outcome: &'static str,
    moves: Vec<String>,
    opening: String,
    class: String,
    reason: String,
}

/// Which games to look at: the player's colour, and the speed (empty for all).
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub white: bool,
    pub class: String,
}

pub struct Report {
    lines: Vec<Line>,
}

impl Report {
    pub fn new(games: &[Game], user: &str) -> Report {
        let lines = games
            .iter()
            .filter_map(|g| {
                let p = review::parse_pgn(&g.pgn).ok()?;
                let moves = p.moves.iter().zip(&p.positions).take(DEPTH).map(|(m, b)| SanPlus::from_move(b.clone(), *m).to_string()).collect();
                Some(Line {
                    white: g.user_is_white(user),
                    outcome: g.outcome_for(user),
                    moves,
                    opening: p.opening.as_deref().map(family).unwrap_or_default(),
                    class: g.time_class.clone(),
                    reason: g.end_reason.clone(),
                })
            })
            .collect();
        Report { lines }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn classes(&self) -> Vec<String> {
        let mut v: Vec<String> = self.lines.iter().map(|l| l.class.clone()).filter(|c| !c.is_empty()).collect();
        v.sort();
        v.dedup();
        v
    }

    fn of<'a>(&'a self, f: &'a Filter) -> impl Iterator<Item = &'a Line> {
        self.lines.iter().filter(|l| l.white == f.white && (f.class.is_empty() || l.class == f.class))
    }

    /// Games that began with these moves.
    pub fn at(&self, f: &Filter, path: &[String]) -> Tally {
        let mut t = Tally::default();
        self.of(f).filter(|l| l.moves.starts_with(path)).for_each(|l| t.add(l.outcome));
        t
    }

    /// What was played next, most frequent first.
    pub fn next(&self, f: &Filter, path: &[String]) -> Vec<(String, Tally)> {
        grouped(self.of(f).filter(|l| l.moves.starts_with(path)).filter_map(|l| Some((l.moves.get(path.len())?.as_str(), l.outcome))))
    }

    pub fn openings(&self, f: &Filter) -> Vec<(String, Tally)> {
        grouped(self.of(f).filter(|l| !l.opening.is_empty()).map(|l| (l.opening.as_str(), l.outcome)))
    }

    /// How the lost games ended, most frequent first.
    pub fn defeats(&self, f: &Filter) -> Vec<(String, u32)> {
        grouped(self.of(f).filter(|l| l.outcome == "loss" && !l.reason.is_empty()).map(|l| (l.reason.as_str(), l.outcome)))
            .into_iter()
            .map(|(r, t)| (r, t.games))
            .collect()
    }

    /// The line this player does clearly worse in than usual, if there are enough games to tell.
    pub fn weak_spot(&self, f: &Filter) -> Option<(Vec<String>, Tally)> {
        let all = self.at(f, &[]);
        let enough = (all.games / 12).max(5);
        let mut nodes: BTreeMap<&[String], Tally> = BTreeMap::new();
        for l in self.of(f) {
            for k in 2..=l.moves.len().min(10) {
                nodes.entry(&l.moves[..k]).or_default().add(l.outcome);
            }
        }
        // A few games prove little: every line starts with some games at the usual score.
        let usual = all.score();
        let fair = |t: &Tally| (t.score() * t.games as f64 + usual * 6.0) / (t.games as f64 + 6.0);
        nodes
            .into_iter()
            .filter(|(_, t)| t.games >= enough && t.games < all.games)
            .min_by(|a, b| fair(&a.1).total_cmp(&fair(&b.1)).then(b.0.len().cmp(&a.0.len())))
            .filter(|(_, t)| usual - fair(t) >= 6.0)
            .map(|(p, t)| (p.to_vec(), t))
    }
}

fn grouped<'a>(items: impl Iterator<Item = (&'a str, &'static str)>) -> Vec<(String, Tally)> {
    let mut m: BTreeMap<&str, Tally> = BTreeMap::new();
    for (k, o) in items {
        m.entry(k).or_default().add(o);
    }
    let mut v: Vec<(String, Tally)> = m.into_iter().map(|(k, t)| (k.to_string(), t)).collect();
    v.sort_by_key(|(_, t)| std::cmp::Reverse(t.games));
    v
}

/// "1. e4 c5 2. Nf3"
pub fn line_text(moves: &[String]) -> String {
    let mut out = String::new();
    for (i, m) in moves.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if i % 2 == 0 {
            out.push_str(&format!("{}. ", i / 2 + 1));
        }
        out.push_str(m);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::{Player, Source};
    use shakmaty::Color;

    fn game(moves: &str, white: &str, winner: Option<Color>) -> Game {
        let black = if white == "Zed" { "Ann" } else { "Zed" };
        Game {
            source: Source::Lichess,
            id: "x".into(),
            pgn: format!("[Opening \"Sicilian Defense: Najdorf\"]\n\n{moves} *"),
            end_time: 1,
            time_class: "blitz".into(),
            white: Player { username: white.into(), rating: 1500 },
            black: Player { username: black.into(), rating: 1500 },
            winner,
            end_reason: "time".into(),
        }
    }

    #[test]
    fn moves_results_and_the_weak_spot() {
        let w = Some(Color::White);
        let b = Some(Color::Black);
        let mut games = vec![game("1. d4 d5", "Ann", w)];
        // Zed wins the Sicilian as White, and loses against 1... e5.
        games.extend((0..10).map(|_| game("1. e4 c5 2. Nf3", "Zed", w)));
        games.extend((0..8).map(|_| game("1. e4 e5 2. Nf3", "Zed", b)));
        games.push(game("nonsense", "Zed", w));
        let r = Report::new(&games, "zed");
        assert_eq!((r.len(), r.classes()), (19, vec!["blitz".to_string()]));
        let f = Filter { white: true, class: String::new() };
        let e4 = vec!["e4".to_string()];
        let next = r.next(&f, &e4);
        assert_eq!(next[0], ("c5".into(), Tally { games: 10, wins: 10, draws: 0 }));
        assert_eq!((next[1].0.as_str(), next[1].1.losses(), next[1].1.score()), ("e5", 8, 0.0));
        assert_eq!(r.at(&f, &e4).games, 18);
        let (line, t) = r.weak_spot(&f).unwrap();
        assert_eq!((line_text(&line), t.games), ("1. e4 e5 2. Nf3".into(), 8));
        assert_eq!(r.defeats(&f), [("time".to_string(), 8)]);
        assert_eq!(r.openings(&f)[0].0, "Sicilian Defense");
        // As Black there is one game: too little to say anything.
        let f = Filter { white: false, class: "blitz".into() };
        assert_eq!(r.at(&f, &[]), Tally { games: 1, wins: 0, draws: 0 });
        assert!(r.weak_spot(&f).is_none());
        assert_eq!(r.at(&Filter { class: "rapid".into(), ..f }, &[]).games, 0);
    }
}
