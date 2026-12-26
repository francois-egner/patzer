//! Fetches games from the public chess.com API (no login needed).

use crate::games::{self, Source};
use serde::Deserialize;
use shakmaty::Color;

const UA: &str = concat!("ChessAnalyzer/", env!("CARGO_PKG_VERSION"), " (personal desktop game review tool)");

#[derive(Clone, Debug, Deserialize)]
struct Player {
    username: String,
    #[serde(default)]
    rating: u32,
    #[serde(default)]
    result: String,
}

#[derive(Clone, Debug, Deserialize)]
struct Game {
    url: String,
    #[serde(default)]
    pgn: String,
    #[serde(default)]
    end_time: i64,
    #[serde(default)]
    time_class: String,
    #[serde(default)]
    rules: String,
    white: Player,
    black: Player,
}

impl Game {
    /// Stable id used for the analysis cache.
    fn id(&self) -> String {
        self.url.rsplit('/').next().unwrap_or("game").to_string()
    }

    fn winner(&self) -> Option<Color> {
        match (self.white.result.as_str(), self.black.result.as_str()) {
            ("win", _) => Some(Color::White),
            (_, "win") => Some(Color::Black),
            _ => None,
        }
    }

    /// Why the game ended, in plain words.
    fn end_reason(&self) -> String {
        let loser = if self.white.result == "win" { &self.black } else { &self.white };
        let r = if self.white.result == "win" || self.black.result == "win" {
            loser.result.as_str()
        } else {
            self.white.result.as_str()
        };
        match r {
            "checkmated" => "checkmate",
            "resigned" => "resignation",
            "timeout" => "time",
            "abandoned" => "abandonment",
            "agreed" => "agreement",
            "repetition" => "repetition",
            "stalemate" => "stalemate",
            "insufficient" | "timevsinsufficient" => "insufficient material",
            "50move" => "50-move rule",
            other => other,
        }
        .to_string()
    }

    fn into_game(self) -> games::Game {
        games::Game {
            source: Source::ChessCom,
            id: self.id(),
            end_time: self.end_time,
            winner: self.winner(),
            end_reason: self.end_reason(),
            time_class: self.time_class.clone(),
            white: games::Player { username: self.white.username.clone(), rating: self.white.rating },
            black: games::Player { username: self.black.username.clone(), rating: self.black.rating },
            pgn: self.pgn,
        }
    }
}

#[derive(Deserialize)]
struct Archives {
    archives: Vec<String>,
}

#[derive(Deserialize)]
struct MonthGames {
    games: Vec<Game>,
}

fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::get(url)
        .set("User-Agent", UA)
        .set("Accept", "application/json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "No chess.com player with that username.".to_string(),
            ureq::Error::Status(code, _) => format!("chess.com answered with error {code}."),
            other => format!("Could not reach chess.com: {other}"),
        })
}

/// Fetch the user's most recent standard-chess games, newest first.
pub fn fetch_recent_games(username: &str, max_games: usize) -> Result<Vec<games::Game>, String> {
    let user = username.trim().to_lowercase();
    if user.is_empty() {
        return Err("Type your chess.com username first.".into());
    }
    let archives: Archives = get(&format!(
        "https://api.chess.com/pub/player/{user}/games/archives"
    ))?
    .into_json()
    .map_err(|e| e.to_string())?;

    let mut games = Vec::new();
    for month_url in archives.archives.iter().rev() {
        let month: MonthGames = get(month_url)?.into_json().map_err(|e| e.to_string())?;
        let mut month_games: Vec<Game> = month
            .games
            .into_iter()
            .filter(|g| g.rules == "chess" && !g.pgn.is_empty())
            .collect();
        month_games.sort_by_key(|g| std::cmp::Reverse(g.end_time));
        games.extend(month_games);
        if games.len() >= max_games {
            break;
        }
    }
    games.truncate(max_games);
    if games.is_empty() {
        return Err("No finished standard games found for this chess.com account yet.".into());
    }
    Ok(games.into_iter().map(Game::into_game).collect())
}

/// Format a unix timestamp as "2026-12-14".
pub fn format_date(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates() {
        assert_eq!(format_date(0), "1970-01-01");
        assert_eq!(format_date(1_765_670_400), "2025-12-14");
    }
}
