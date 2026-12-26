//! Games from PGN files on this Mac.

use crate::games::{Game, Player, Source};
use crate::li_explore::{pgn_header, split_pgn_games};
use crate::review;
use shakmaty::Color;

/// Most games read from one file.
pub const MAX_GAMES: usize = 1000;
/// Larger files are databases, not somebody's games.
const MAX_BYTES: u64 = 50 * 1024 * 1024;

pub struct Opened {
    /// In the order of the file.
    pub games: Vec<Game>,
    /// Games that can't be shown: another start position, a variant or broken moves.
    pub skipped: usize,
    /// More games were in the file than are read.
    pub more: bool,
}

/// A stable number for a text (FNV-1a), so a game opened again finds its review.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// "2026.12.26" as Unix seconds. 0 when the date is missing or incomplete.
fn date_of(text: &str) -> i64 {
    let mut p = text.split(['.', '-', '/']).map(|n| n.parse::<i64>().ok());
    let (Some(Some(y)), Some(Some(m)), Some(Some(d))) = (p.next(), p.next(), p.next()) else { return 0 };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(1..=9999).contains(&y) {
        return 0;
    }
    // Days-from-civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * 86_400
}

fn read_game(pgn: String) -> Option<Game> {
    let head = |k: &str| pgn_header(&pgn, k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty() && v != "?" && v != "-");
    if head("FEN").is_some() || head("Variant").is_some_and(|v| !v.eq_ignore_ascii_case("standard")) {
        return None;
    }
    let parsed = review::parse_pgn(&pgn).ok().filter(|p| !p.moves.is_empty())?;
    let player = |c: &str| Player {
        username: head(c).unwrap_or_else(|| c.to_string()),
        rating: head(&format!("{c}Elo")).and_then(|r| r.parse().ok()).unwrap_or(0),
    };
    let winner = match head("Result").as_deref() {
        Some("1-0") => Some(Color::White),
        Some("0-1") => Some(Color::Black),
        _ => None,
    };
    let moves: String = parsed.moves.iter().map(|m| crate::mistakes::uci(*m)).collect();
    let (white, black) = (player("White"), player("Black"));
    let date = head("UTCDate").or_else(|| head("Date")).unwrap_or_default();
    Some(Game {
        source: Source::File,
        id: format!("file{:016x}", hash(&format!("{}|{}|{date}|{moves}", white.username, black.username))),
        end_time: date_of(&date),
        time_class: head("Event").unwrap_or_default(),
        end_reason: head("Termination").unwrap_or_default().to_lowercase(),
        white,
        black,
        winner,
        pgn,
    })
}

pub fn games_in(text: &str) -> Opened {
    let all = split_pgn_games(text.trim_start_matches('\u{feff}'));
    let more = all.len() > MAX_GAMES;
    let total = all.len().min(MAX_GAMES);
    let games: Vec<Game> = all.into_iter().take(MAX_GAMES).filter_map(read_game).collect();
    Opened { skipped: total - games.len(), games, more }
}

pub fn read(path: &std::path::Path) -> Result<Opened, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("The file could not be read: {e}"))?.len();
    if size > MAX_BYTES {
        return Err("This file is larger than 50 MB. Split it first.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("The file could not be read: {e}"))?;
    let o = games_in(&String::from_utf8_lossy(&bytes));
    if o.games.is_empty() {
        return Err("No standard chess games were found in this file.".into());
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_games_of_a_file() {
        let text = "\u{feff}[Event \"Club night\"]\r\n[Date \"2026.12.26\"]\r\n[White \"Ann\"]\r\n[Black \"Bob\"]\r\n[WhiteElo \"1500\"]\r\n[Result \"1-0\"]\r\n\r\n1. e4 {good} e5 (1... c5) 2. Nf3 1-0\r\n\r\n\
            [White \"X\"]\n[Black \"Y\"]\n[SetUp \"1\"]\n[FEN \"8/8/8/4k3/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 *\n\n\
            [White \"Cy\"]\n[Black \"Di\"]\n[Result \"1/2-1/2\"]\n[Date \"????.??.??\"]\n\n1. d4 d5 1/2-1/2\n";
        let o = games_in(text);
        assert_eq!((o.games.len(), o.skipped, o.more), (2, 1, false));
        let g = &o.games[0];
        assert_eq!((g.white.username.as_str(), g.white.rating, g.winner), ("Ann", 1500, Some(Color::White)));
        assert_eq!(crate::chesscom::format_date(g.end_time), "2026-12-26");
        assert_eq!((o.games[1].winner, o.games[1].end_time), (None, 0));
        assert_ne!(g.id, o.games[1].id);
        assert_eq!(g.id, games_in(text).games[0].id);
        assert!(games_in("hello").games.is_empty());
    }
}
