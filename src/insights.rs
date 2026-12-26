//! What many reviewed games say together: accuracy over time, by phase and by opening,
//! and the kinds of mistakes that keep coming back.

use crate::games::{Game, Source};
use crate::review::{Class, ErrorKind, GameReview};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};
use std::collections::BTreeMap;

pub const PHASES: [&str; 3] = ["Opening", "Middlegame", "Endgame"];
const FILE: &str = "insights.json";

/// One reviewed game in numbers, from the player's side.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub id: String,
    pub source: Source,
    pub player: String,
    pub opponent: String,
    pub date: i64,
    pub time_class: String,
    pub white: bool,
    /// Your rating in this game; 0 when unknown.
    pub rating: u32,
    /// "win", "loss" or "draw".
    pub outcome: String,
    pub opening: String,
    pub accuracy: f64,
    /// Sum of move accuracies and number of moves, per phase.
    pub phases: [(f64, u32); 3],
    pub inaccuracies: u32,
    pub mistakes: u32,
    pub blunders: u32,
    pub kinds: BTreeMap<ErrorKind, u32>,
    /// Serious errors with a known time; those played fast; those with little time left.
    pub timed: (u32, u32, u32),
}

/// 0 opening, 1 middlegame, 2 endgame (six or fewer pieces besides kings and pawns).
fn phase(pos: &Chess, ply: usize) -> usize {
    let b = pos.board();
    if (b.occupied() & !b.pawns() & !b.kings()).count() <= 6 {
        2
    } else if ply < 20 {
        0
    } else {
        1
    }
}

/// "Sicilian Defense: Najdorf Variation" -> "Sicilian Defense". chess.com writes no colon, so there
/// the name ends at its first "Defense", "Game" and so on.
pub fn family(name: &str) -> String {
    if let Some((f, _)) = name.split_once(':') {
        return f.trim().to_string();
    }
    let mut out: Vec<&str> = Vec::new();
    for w in name.split_whitespace() {
        out.push(w);
        if matches!(w, "Defense" | "Game" | "Opening" | "Gambit" | "Attack" | "System") {
            break;
        }
    }
    out.join(" ")
}

impl Facts {
    pub fn new(game: &Game, player: &str, rv: &GameReview) -> Facts {
        let white = game.user_is_white(player);
        let me = if white { Color::White } else { Color::Black };
        let mut f = Facts {
            id: game.id.clone(),
            source: game.source,
            player: player.to_lowercase(),
            opponent: if white { &game.black } else { &game.white }.username.clone(),
            rating: if white { &game.white } else { &game.black }.rating,
            date: game.end_time,
            time_class: game.time_class.clone(),
            white,
            outcome: game.outcome_for(player).into(),
            opening: rv.opening.as_deref().map(family).unwrap_or_default(),
            accuracy: rv.accuracy[if white { 0 } else { 1 }],
            ..Default::default()
        };
        for m in rv.moves.iter().filter(|m| m.color == me) {
            let p = &mut f.phases[phase(&rv.positions[m.ply], m.ply)];
            p.0 += m.accuracy;
            p.1 += 1;
            match m.class {
                Class::Inaccuracy => f.inaccuracies += 1,
                Class::Mistake | Class::Miss => f.mistakes += 1,
                Class::Blunder => f.blunders += 1,
                _ => {}
            }
            if let Some(k) = m.kind.filter(|_| m.class.is_serious()) {
                *f.kinds.entry(k).or_default() += 1;
            }
        }
        if let Some((a, b, c)) = rv.time_errors(me) {
            f.timed = (a as u32, b as u32, c as u32);
        }
        f
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    games: BTreeMap<String, Facts>,
}

impl Record {
    pub fn load() -> Record {
        crate::storage::load_json(FILE)
    }

    pub fn save(&self) {
        crate::storage::save_json(FILE, self);
    }

    pub fn insert(&mut self, f: Facts) {
        // Two of your own accounts can have played each other.
        self.games.insert(format!("{}:{}", f.id, f.player), f);
    }

    pub fn has(&self, game: &str, player: &str) -> bool {
        self.games.contains_key(&format!("{game}:{}", player.to_lowercase()))
    }

    /// Adds ratings to games reviewed before they were recorded. Returns whether anything changed.
    pub fn fill_ratings(&mut self, games: &[Game], player: &str) -> bool {
        let mut changed = false;
        for g in games {
            let rating = if g.user_is_white(player) { &g.white } else { &g.black }.rating;
            if let Some(f) = self.games.get_mut(&format!("{}:{}", g.id, player.to_lowercase())) {
                if f.rating == 0 && rating > 0 {
                    f.rating = rating;
                    changed = true;
                }
            }
        }
        changed
    }

    /// One player's games, oldest first.
    pub fn of(&self, source: Source, player: &str) -> Vec<&Facts> {
        let mut v: Vec<&Facts> =
            self.games.values().filter(|f| f.source == source && f.player.eq_ignore_ascii_case(player)).collect();
        v.sort_by_key(|f| f.date);
        v
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct OpeningRow {
    pub name: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub accuracy: f64,
}

/// Results with one colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideRow {
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub accuracy: f64,
}

impl SideRow {
    /// Points per game in percent: a draw counts half.
    pub fn score(&self) -> f64 {
        if self.games == 0 { 0.0 } else { (self.wins as f64 + self.draws as f64 / 2.0) * 100.0 / self.games as f64 }
    }
}

/// Games of one speed with a known rating, oldest first. Ratings of different speeds don't mix:
/// without a chosen speed it is the one played most.
pub fn rated<'a>(games: &[&'a Facts], class: &str) -> (String, Vec<&'a Facts>) {
    let mut by: BTreeMap<&str, Vec<&Facts>> = BTreeMap::new();
    for g in games.iter().filter(|g| g.rating > 0 && (class.is_empty() || g.time_class == class)) {
        by.entry(&g.time_class).or_default().push(g);
    }
    by.into_iter().max_by_key(|(_, v)| v.len()).map(|(k, v)| (k.to_string(), v)).unwrap_or_default()
}

#[derive(Debug, Default)]
pub struct Summary {
    /// White, Black.
    pub sides: [SideRow; 2],
    pub games: usize,
    pub accuracy: f64,
    pub wins: u32,
    pub draws: u32,
    /// Mistakes, misses and blunders per game.
    pub errors: f64,
    /// Accuracy per phase; None without a single move there.
    pub phases: [Option<f64>; 3],
    /// Most frequent first.
    pub kinds: Vec<(ErrorKind, u32)>,
    pub openings: Vec<OpeningRow>,
    pub timed: (u32, u32, u32),
}

pub fn summarise(games: &[&Facts]) -> Summary {
    if games.is_empty() {
        return Summary::default();
    }
    let n = games.len() as f64;
    let mut s = Summary { games: games.len(), ..Default::default() };
    let mut phases = [(0.0, 0u32); 3];
    let mut kinds: BTreeMap<ErrorKind, u32> = BTreeMap::new();
    let mut openings: BTreeMap<&str, OpeningRow> = BTreeMap::new();
    for g in games {
        let (win, draw) = ((g.outcome == "win") as u32, (g.outcome == "draw") as u32);
        s.accuracy += g.accuracy / n;
        s.wins += win;
        s.draws += draw;
        let side = &mut s.sides[!g.white as usize];
        side.games += 1;
        side.wins += win;
        side.draws += draw;
        side.accuracy += g.accuracy;
        s.errors += (g.mistakes + g.blunders) as f64 / n;
        for (p, q) in phases.iter_mut().zip(g.phases) {
            p.0 += q.0;
            p.1 += q.1;
        }
        for (k, c) in &g.kinds {
            *kinds.entry(*k).or_default() += c;
        }
        if !g.opening.is_empty() {
            let o = openings.entry(&g.opening).or_default();
            o.games += 1;
            o.wins += win;
            o.draws += draw;
            o.accuracy += g.accuracy;
        }
        s.timed.0 += g.timed.0;
        s.timed.1 += g.timed.1;
        s.timed.2 += g.timed.2;
    }
    for side in s.sides.iter_mut().filter(|x| x.games > 0) {
        side.accuracy /= side.games as f64;
    }
    s.phases = phases.map(|(sum, n)| (n > 0).then(|| sum / n as f64));
    s.kinds = kinds.into_iter().collect();
    s.kinds.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
    s.openings = openings
        .into_iter()
        .map(|(name, mut o)| {
            o.accuracy /= o.games as f64;
            o.name = name.to_string();
            o
        })
        .collect();
    s.openings.sort_by_key(|o| std::cmp::Reverse(o.games));
    s
}

/// Puzzle themes that train what goes wrong most often: the theme, the kind of mistake and how
/// many times it happened. Kinds without a clear pattern to practise are left out.
pub fn weak_themes(games: &[&Facts]) -> Vec<(&'static str, ErrorKind, u32)> {
    let mut out: Vec<(&'static str, ErrorKind, u32)> = Vec::new();
    for (k, n) in summarise(games).kinds {
        if matches!(k, ErrorKind::Positional | ErrorKind::Opening) {
            continue;
        }
        match out.iter_mut().find(|t| t.0 == k.puzzle_theme()) {
            Some(t) => t.2 += n,
            None => out.push((k.puzzle_theme(), k, n)),
        }
    }
    out.retain(|t| t.2 >= 2);
    out.sort_by_key(|t| std::cmp::Reverse(t.2));
    out.truncate(3);
    out
}

impl Summary {
    /// The mistake most worth training: the most frequent one with a clear pattern to practise.
    pub fn main_weakness(&self) -> Option<(ErrorKind, u32)> {
        self.kinds
            .iter()
            .copied()
            .find(|(k, c)| *c >= 3 && !matches!(k, ErrorKind::Positional | ErrorKind::Opening))
    }

    pub fn weakest_phase(&self) -> Option<&'static str> {
        let known: Vec<(usize, f64)> = self.phases.iter().enumerate().filter_map(|(i, p)| Some((i, (*p)?))).collect();
        let worst = known.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
        (known.len() > 1).then_some(PHASES[worst.0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_themes_are_counted_by_theme() {
        let f = |kinds: &[(ErrorKind, u32)]| Facts { kinds: kinds.iter().copied().collect(), ..Facts::default() };
        let a = f(&[(ErrorKind::LostPiece, 2), (ErrorKind::Positional, 9), (ErrorKind::AllowedFork, 1)]);
        let b = f(&[(ErrorKind::MissedMaterial, 2), (ErrorKind::MissedFork, 2)]);
        let got: Vec<_> = weak_themes(&[&a, &b]).iter().map(|t| (t.0, t.2)).collect();
        assert_eq!(got, [("hangingPiece", 4), ("fork", 3)]);
        assert!(weak_themes(&[]).is_empty());
    }

    #[test]
    fn a_game_becomes_facts() {
        let (game, rv) = crate::mistakes::tests::sample();
        let f = Facts::new(&game, "bob", &rv);
        assert!(!f.white);
        assert_eq!((f.outcome.as_str(), f.opponent.as_str(), f.blunders), ("loss", "Ann", 1));
        assert_eq!(f.kinds.get(&ErrorKind::LostPiece), Some(&1));
        assert_eq!(f.phases[0].1, 3);
        // 2...Qh4 took two seconds of a ten-minute game.
        assert_eq!(f.timed, (1, 1, 0));
        // Survives saving, map keys included.
        let again: Facts = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(again.kinds, f.kinds);
    }

    #[test]
    fn games_add_up() {
        let g = |date, outcome: &str, opening: &str, acc: f64| Facts {
            id: format!("g{date}"),
            player: "bob".into(),
            date,
            outcome: outcome.into(),
            opening: opening.into(),
            accuracy: acc,
            phases: [(acc, 1), (50.0, 1), (0.0, 0)],
            kinds: [(ErrorKind::MissedFork, 2), (ErrorKind::Positional, 5)].into(),
            mistakes: 2,
            ..Default::default()
        };
        let mut r = Record::default();
        r.insert(g(2, "win", "Italian Game", 90.0));
        r.insert(g(1, "loss", "Italian Game", 70.0));
        r.insert(g(1, "loss", "Italian Game", 70.0));
        let v = r.of(Source::ChessCom, "Bob");
        assert_eq!(v.iter().map(|f| f.date).collect::<Vec<_>>(), [1, 2]);
        assert!(r.has("g1", "BOB") && !r.has("g3", "bob"));
        let s = summarise(&v);
        assert_eq!((s.games, s.wins, s.errors), (2, 1, 2.0));
        assert!((s.accuracy - 80.0).abs() < 1e-9);
        assert_eq!(s.phases[2], None);
        assert_eq!(s.weakest_phase(), Some("Middlegame"));
        assert_eq!(s.main_weakness(), Some((ErrorKind::MissedFork, 4)));
        assert_eq!((s.openings[0].games, s.openings[0].accuracy), (2, 80.0));
        assert_eq!(summarise(&[]).games, 0);
    }

    #[test]
    fn ratings_and_colours() {
        let f = |date, class: &str, rating, white, outcome: &str| Facts {
            id: format!("g{date}"),
            player: "bob".into(),
            date,
            time_class: class.into(),
            rating,
            white,
            outcome: outcome.into(),
            accuracy: 80.0,
            ..Default::default()
        };
        let all = [f(1, "blitz", 1500, true, "win"), f(2, "rapid", 1700, true, "draw"), f(3, "blitz", 1508, false, "loss"), f(4, "bullet", 0, false, "win")];
        let v: Vec<&Facts> = all.iter().collect();
        let (class, r) = rated(&v, "");
        assert_eq!((class.as_str(), r.iter().map(|g| g.rating).collect::<Vec<_>>()), ("blitz", vec![1500, 1508]));
        assert_eq!(rated(&v, "rapid").1.len(), 1);
        assert!(rated(&v, "bullet").1.is_empty());
        let s = summarise(&v);
        assert_eq!((s.sides[0].games, s.sides[0].score(), s.sides[1].score()), (2, 75.0, 50.0));
        assert_eq!(s.sides[1].accuracy, 80.0);
        // Old records get their rating later.
        let (game, rv) = crate::mistakes::tests::sample();
        let mut r = Record::default();
        r.insert(Facts { rating: 0, ..Facts::new(&game, "bob", &rv) });
        let mut g = game.clone();
        g.black.rating = 1234;
        assert!(r.fill_ratings(&[g.clone()], "Bob") && !r.fill_ratings(&[g.clone()], "Bob"));
        assert_eq!(r.of(Source::Lichess, "BOB")[0].rating, 1234);
    }

    #[test]
    fn opening_families() {
        assert_eq!(family("Sicilian Defense: Najdorf Variation"), "Sicilian Defense");
        assert_eq!(family("Italian Game Two Knights Defense"), "Italian Game");
        assert_eq!(family("Ruy Lopez"), "Ruy Lopez");
    }
}
