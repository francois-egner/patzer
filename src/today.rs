//! "Today's 10 minutes": a short mixed session made from what is waiting.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Mistakes,
    Picks,
    Openings,
    Won,
    Puzzles,
}

/// Puzzles in a session.
pub const PUZZLES: usize = 5;

impl Step {
    pub fn title(self) -> &'static str {
        match self {
            Step::Mistakes => "Your mistakes",
            Step::Picks => "Safe or blunder",
            Step::Openings => "Your openings",
            Step::Won => "Win the won game",
            Step::Puzzles => "Puzzles",
        }
    }

    pub fn amount(self, n: usize) -> String {
        let (one, many) = match self {
            Step::Mistakes | Step::Picks => ("position", "positions"),
            Step::Openings => ("line", "lines"),
            Step::Won => ("game", "games"),
            Step::Puzzles => ("puzzle", "puzzles"),
        };
        format!("{n} {}", if n == 1 { one } else { many })
    }
}

/// The steps of a session, each with how much of it. Puzzles are always there.
pub fn plan(mistakes: usize, picks: usize, openings: usize, won: usize) -> Vec<(Step, usize)> {
    [(Step::Mistakes, mistakes.min(5)), (Step::Picks, picks.min(5)), (Step::Openings, openings.min(3)), (Step::Won, won.min(1)), (Step::Puzzles, PUZZLES)]
        .into_iter()
        .filter(|s| s.1 > 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_waiting_and_not_too_much() {
        assert_eq!(plan(0, 0, 0, 0), [(Step::Puzzles, 5)]);
        assert_eq!(plan(12, 2, 0, 4), [(Step::Mistakes, 5), (Step::Picks, 2), (Step::Won, 1), (Step::Puzzles, 5)]);
        assert_eq!(Step::Openings.amount(1), "1 line");
    }
}
