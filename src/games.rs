//! One game record for both sites, so the game list and review don't care where a game came from.

use serde::{Deserialize, Serialize};
use shakmaty::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    #[default]
    ChessCom,
    Lichess,
    /// Played against Stockfish on this Mac.
    Local,
    /// Read from a PGN file.
    File,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::ChessCom => "chess.com",
            Source::Lichess => "Lichess",
            Source::Local => crate::os::HERE,
            Source::File => "PGN file",
        }
    }
}

/// The winner as "white", "black" or nothing.
mod winner {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use shakmaty::Color;

    pub fn serialize<S: Serializer>(w: &Option<Color>, s: S) -> Result<S::Ok, S::Error> {
        w.map(|c| if c == Color::White { "white" } else { "black" }).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Color>, D::Error> {
        Ok(match Option::<String>::deserialize(d)?.as_deref() {
            Some("white") => Some(Color::White),
            Some("black") => Some(Color::Black),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Player {
    pub username: String,
    /// 0 when unknown (for example the Lichess computer).
    pub rating: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    pub source: Source,
    /// Stable id for the analysis cache. Lichess ids start with "lichess".
    pub id: String,
    pub pgn: String,
    /// Unix seconds.
    pub end_time: i64,
    /// "rapid", "blitz", ...
    pub time_class: String,
    pub white: Player,
    pub black: Player,
    /// None for a draw.
    #[serde(with = "winner")]
    pub winner: Option<Color>,
    /// Why the game ended, in plain words ("checkmate", "time", ...).
    pub end_reason: String,
}

impl Game {
    pub fn id(&self) -> String {
        self.id.clone()
    }

    pub fn end_reason(&self) -> &str {
        &self.end_reason
    }

    pub fn user_is_white(&self, user: &str) -> bool {
        self.white.username.eq_ignore_ascii_case(user)
    }

    /// "win", "loss" or "draw" from the user's point of view.
    pub fn outcome_for(&self, user: &str) -> &'static str {
        let me = if self.user_is_white(user) { Color::White } else { Color::Black };
        match self.winner {
            None => "draw",
            Some(c) if c == me => "win",
            Some(_) => "loss",
        }
    }
}
