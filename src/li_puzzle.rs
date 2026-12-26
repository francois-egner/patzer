//! Lichess puzzle extras: the theme and opening catalogue, batches with the source game's
//! players, the dashboard, puzzle history and "retry your mistakes".

use crate::lichess::{HOST, Puzzle, agent, bearer, error_text, get_ndjson, parse_puzzle, percent_encode};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Themes and openings (angles)
// ---------------------------------------------------------------------------

/// Puzzle themes grouped as on lichess.org/training/themes. Keys and English names come from
/// lila's `translation/source/puzzleTheme.xml`, groups from `PuzzleTheme.categorized`.
pub const THEME_GROUPS: &[(&str, &[(&str, &str)])] = &[
    ("Recommended", &[("mix", "Healthy mix")]),
    (
        "Phases",
        &[
            ("opening", "Opening"),
            ("middlegame", "Middlegame"),
            ("endgame", "Endgame"),
            ("rookEndgame", "Rook endgame"),
            ("bishopEndgame", "Bishop endgame"),
            ("pawnEndgame", "Pawn endgame"),
            ("knightEndgame", "Knight endgame"),
            ("queenEndgame", "Queen endgame"),
            ("queenRookEndgame", "Queen and Rook"),
        ],
    ),
    (
        "Motifs",
        &[
            ("advancedPawn", "Advanced pawn"),
            ("attackingF2F7", "Attacking f2 or f7"),
            ("capturingDefender", "Capture the defender"),
            ("discoveredAttack", "Discovered attack"),
            ("doubleCheck", "Double check"),
            ("exposedKing", "Exposed king"),
            ("fork", "Fork"),
            ("hangingPiece", "Hanging piece"),
            ("kingsideAttack", "Kingside attack"),
            ("pin", "Pin"),
            ("queensideAttack", "Queenside attack"),
            ("sacrifice", "Sacrifice"),
            ("skewer", "Skewer"),
            ("trappedPiece", "Trapped piece"),
        ],
    ),
    (
        "Advanced",
        &[
            ("attraction", "Attraction"),
            ("clearance", "Clearance"),
            ("collinearMove", "Collinear move"),
            ("discoveredCheck", "Discovered check"),
            ("defensiveMove", "Defensive move"),
            ("deflection", "Deflection"),
            ("interference", "Interference"),
            ("intermezzo", "Intermezzo"),
            ("quietMove", "Quiet move"),
            ("xRayAttack", "X-Ray attack"),
            ("zugzwang", "Zugzwang"),
        ],
    ),
    (
        "Mates",
        &[
            ("mate", "Checkmate"),
            ("mateIn1", "Mate in 1"),
            ("mateIn2", "Mate in 2"),
            ("mateIn3", "Mate in 3"),
            ("mateIn4", "Mate in 4"),
            ("mateIn5", "Mate in 5 or more"),
        ],
    ),
    (
        "Mate patterns",
        &[
            ("anastasiaMate", "Anastasia's mate"),
            ("arabianMate", "Arabian mate"),
            ("backRankMate", "Back rank mate"),
            ("balestraMate", "Balestra mate"),
            ("blindSwineMate", "Blind Swine mate"),
            ("bodenMate", "Boden's mate"),
            ("cornerMate", "Corner mate"),
            ("doubleBishopMate", "Double bishop mate"),
            ("dovetailMate", "Dovetail mate"),
            ("epauletteMate", "Epaulette mate"),
            ("hookMate", "Hook mate"),
            ("killBoxMate", "Kill box mate"),
            ("pillsburysMate", "Pillsbury's mate"),
            ("morphysMate", "Morphy's mate"),
            ("operaMate", "Opera mate"),
            ("swallowstailMate", "Swallow's tail mate"),
            ("triangleMate", "Triangle mate"),
            ("vukovicMate", "Vuković mate"),
            ("smotheredMate", "Smothered mate"),
        ],
    ),
    (
        "Special moves",
        &[("castling", "Castling"), ("enPassant", "En passant"), ("promotion", "Promotion"), ("underPromotion", "Underpromotion")],
    ),
    ("Goals", &[("equality", "Equality"), ("advantage", "Advantage"), ("crushing", "Crushing"), ("mate", "Checkmate")]),
    (
        "Lengths",
        &[("oneMove", "One-move puzzle"), ("short", "Short puzzle"), ("long", "Long puzzle"), ("veryLong", "Very long puzzle")],
    ),
    ("Origin", &[("master", "Master games"), ("masterVsMaster", "Master vs Master games"), ("superGM", "Super GM games")]),
];

/// Opening families Lichess accepts as puzzle angles (each checked against `/api/puzzle/next`).
/// The key is the family name with spaces as "_" and apostrophes dropped.
pub const OPENINGS: &[&str] = &[
    "Sicilian_Defense",
    "French_Defense",
    "Caro-Kann_Defense",
    "Italian_Game",
    "Ruy_Lopez",
    "Scotch_Game",
    "Four_Knights_Game",
    "Three_Knights_Opening",
    "Petrovs_Defense",
    "Philidor_Defense",
    "Kings_Gambit",
    "Kings_Gambit_Accepted",
    "Kings_Gambit_Declined",
    "Vienna_Game",
    "Bishops_Opening",
    "Center_Game",
    "Danish_Gambit",
    "Ponziani_Opening",
    "Kings_Knight_Opening",
    "Kings_Pawn_Game",
    "Portuguese_Opening",
    "Elephant_Gambit",
    "Latvian_Gambit",
    "Scandinavian_Defense",
    "Alekhine_Defense",
    "Pirc_Defense",
    "Modern_Defense",
    "Owen_Defense",
    "Nimzowitsch_Defense",
    "Rat_Defense",
    "Queens_Gambit",
    "Queens_Gambit_Accepted",
    "Queens_Gambit_Declined",
    "Slav_Defense",
    "Semi-Slav_Defense",
    "Tarrasch_Defense",
    "Catalan_Opening",
    "Kings_Indian_Defense",
    "Nimzo-Indian_Defense",
    "Queens_Indian_Defense",
    "Bogo-Indian_Defense",
    "Old_Indian_Defense",
    "Grunfeld_Defense",
    "Benoni_Defense",
    "Benko_Gambit",
    "Dutch_Defense",
    "Indian_Defense",
    "Englund_Gambit",
    "Horwitz_Defense",
    "Blackmar-Diemer_Gambit",
    "London_System",
    "Colle_System",
    "Torre_Attack",
    "Trompowsky_Attack",
    "Richter-Veresov_Attack",
    "Queens_Pawn_Game",
    "Zukertort_Opening",
    "Kings_Indian_Attack",
    "Reti_Opening",
    "English_Opening",
    "Bird_Opening",
    "Polish_Opening",
    "Hungarian_Opening",
    "Mieses_Opening",
    "Grob_Opening",
    "Sokolsky_Opening",
];

/// A readable name for a theme or opening key ("" and "mix" are the healthy mix).
pub fn angle_name(key: &str) -> String {
    if key.is_empty() {
        return "Healthy mix".into();
    }
    for (_, themes) in THEME_GROUPS {
        if let Some((_, name)) = themes.iter().find(|(k, _)| *k == key) {
            return name.to_string();
        }
    }
    let spaced = key.replace('_', " ");
    if OPENINGS.contains(&key) {
        return spaced;
    }
    // Unknown camelCase theme: "fooBar" -> "Foo bar".
    let mut out = String::new();
    for (i, c) in spaced.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Themes the dashboard leaves out of strengths and weaknesses, as lichess.org does.
const IRRELEVANT: &[&str] = &[
    "oneMove", "short", "long", "veryLong", "mateIn1", "mateIn2", "mateIn3", "mateIn4", "mateIn5", "equality",
    "advantage", "crushing", "master", "masterVsMaster", "checkFirst",
];

// ---------------------------------------------------------------------------
// Puzzles with their source game
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct GamePlayer {
    pub name: String,
    pub title: Option<String>,
    pub rating: Option<u32>,
}

impl GamePlayer {
    /// "IM EricRosen (2642)".
    pub fn label(&self) -> String {
        let mut s = match &self.title {
            Some(t) => format!("{t} {}", self.name),
            None => self.name.clone(),
        };
        if let Some(r) = self.rating {
            s.push_str(&format!(" ({r})"));
        }
        s
    }
}

/// The game a puzzle comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct GameInfo {
    pub id: String,
    /// "Blitz", "Rapid"...
    pub perf: String,
    /// "3+0".
    pub clock: String,
    pub rated: bool,
    pub white: Option<GamePlayer>,
    pub black: Option<GamePlayer>,
}

impl GameInfo {
    /// "Blitz 3+0 · rated"
    pub fn kind(&self) -> String {
        let mut parts = Vec::new();
        let pc = format!("{} {}", self.perf, self.clock).trim().to_string();
        if !pc.is_empty() {
            parts.push(pc);
        }
        parts.push(if self.rated { "rated".into() } else { "casual".into() });
        parts.join(" · ")
    }
}

fn game_info_of(game: &Value) -> Option<GameInfo> {
    let id = game.get("id")?.as_str()?.to_string();
    let player = |color: &str| {
        game.get("players")?.as_array()?.iter().find(|p| p.get("color").and_then(Value::as_str) == Some(color)).map(|p| {
            GamePlayer {
                name: p.get("name").and_then(Value::as_str).unwrap_or("Anonymous").to_string(),
                title: p.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
                rating: p.get("rating").and_then(Value::as_u64).map(|r| r as u32),
            }
        })
    };
    Some(GameInfo {
        id,
        perf: game.pointer("/perf/name").and_then(Value::as_str).unwrap_or_default().to_string(),
        clock: game.get("clock").and_then(Value::as_str).unwrap_or_default().to_string(),
        rated: game.get("rated").and_then(Value::as_bool).unwrap_or(false),
        white: player("white"),
        black: player("black"),
    })
}

/// A puzzle and, when Lichess sent it, its source game.
pub type FullPuzzle = (Puzzle, Option<GameInfo>);

/// Parse one puzzle answer (`/api/puzzle/next`, `/daily`, `/{id}`) with its game.
pub fn parse_full(body: &str) -> Result<FullPuzzle, String> {
    let p = parse_puzzle(body)?;
    let info = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("game").and_then(game_info_of));
    Ok((p, info))
}

/// Parse a batch answer (`GET /api/puzzle/batch/{angle}`). Puzzles that can't be read are skipped.
pub fn parse_batch(body: &str) -> Result<Vec<FullPuzzle>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("Lichess sent puzzles this app cannot read: {e}"))?;
    let list = v.get("puzzles").and_then(Value::as_array).ok_or("Lichess sent no puzzles.")?;
    Ok(list.iter().filter_map(|p| parse_full(&p.to_string()).ok()).collect())
}

/// GET a body; `Ok(None)` when Lichess answers 404 (no such puzzle, nothing to replay...).
fn get_body(path: &str, token: Option<&str>) -> Result<Option<String>, String> {
    let mut req = agent().get(&format!("{HOST}{path}")).set("Accept", "application/json");
    if let Some(t) = token {
        req = bearer(req, t);
    }
    match req.call() {
        Ok(resp) => resp.into_string().map(Some).map_err(|e| format!("Lost the connection to Lichess: {e}")),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(error_text(e)),
    }
}

fn puzzle_body(path: &str, token: Option<&str>) -> Result<String, String> {
    get_body(path, token)?.ok_or_else(|| "Lichess has no puzzle like that right now.".to_string())
}

fn json_body(path: &str, token: Option<&str>) -> Result<Option<Value>, String> {
    match get_body(path, token)? {
        Some(b) => serde_json::from_str(&b).map(Some).map_err(|e| format!("Lichess sent an answer this app cannot read: {e}")),
        None => Ok(None),
    }
}

/// One puzzle by id, with its game.
pub fn by_id(id: &str, token: Option<&str>) -> Result<FullPuzzle, String> {
    let body = puzzle_body(&format!("/api/puzzle/{}", percent_encode(id.trim())), token)?;
    parse_full(&body)
}

/// Today's daily puzzle, with its game.
pub fn daily(token: Option<&str>) -> Result<FullPuzzle, String> {
    parse_full(&puzzle_body("/api/puzzle/daily", token)?)
}

/// The path of a batch request. `angle` "" means the mix.
pub fn batch_path(angle: &str, difficulty: &str, nb: u32) -> String {
    let angle = match angle.trim() {
        "" => "mix",
        a => a,
    };
    let mut path = format!("/api/puzzle/batch/{}?nb={}", percent_encode(angle), nb.clamp(1, 50));
    if !difficulty.trim().is_empty() {
        path.push_str(&format!("&difficulty={}", percent_encode(difficulty.trim())));
    }
    path
}

/// A few puzzles at once (signed in: only ones never seen). Lets "Next" start at once.
pub fn batch(angle: &str, difficulty: &str, nb: u32, token: Option<&str>) -> Result<Vec<FullPuzzle>, String> {
    let body = puzzle_body(&batch_path(angle, difficulty, nb), token)?;
    let list = parse_batch(&body)?;
    if list.is_empty() {
        return Err("Lichess has no new puzzles for this theme right now.".into());
    }
    Ok(list)
}

// ---------------------------------------------------------------------------
// Dashboard
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Results {
    pub nb: u32,
    pub first_wins: u32,
    /// Missed at first, solved when replayed.
    pub replay_wins: u32,
    pub rating_avg: u32,
    pub performance: i32,
}

impl Results {
    fn of(v: &Value) -> Results {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        Results {
            nb: n("nb"),
            first_wins: n("firstWins"),
            replay_wins: n("replayWins"),
            rating_avg: n("puzzleRatingAvg"),
            performance: v.get("performance").and_then(Value::as_i64).unwrap_or(0) as i32,
        }
    }

    /// Share solved at the first try, in percent.
    pub fn win_percent(&self) -> u32 {
        (self.first_wins * 100).checked_div(self.nb).unwrap_or(0)
    }

    /// Missed at the first try (fixed later or not).
    pub fn failed(&self) -> u32 {
        self.nb.saturating_sub(self.first_wins)
    }

    /// Missed and not solved since: these can be replayed.
    pub fn unfixed(&self) -> u32 {
        self.nb.saturating_sub(self.first_wins + self.replay_wins)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeResults {
    pub key: String,
    pub name: String,
    pub results: Results,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dashboard {
    pub days: u32,
    pub global: Results,
    /// Most played first.
    pub themes: Vec<ThemeResults>,
}

impl Dashboard {
    fn relevant(&self) -> Vec<&ThemeResults> {
        let mut all: Vec<&ThemeResults> = self
            .themes
            .iter()
            .filter(|t| !IRRELEVANT.contains(&t.key.as_str()) && t.results.nb > self.global.nb / 40)
            .collect();
        all.sort_by_key(|t| (t.results.performance, -(t.results.nb as i64)));
        all
    }

    /// Themes to improve, weakest first (lichess.org's rule: 3+ misses, below your performance).
    pub fn weak(&self) -> Vec<&ThemeResults> {
        self.relevant()
            .into_iter()
            .filter(|t| t.results.failed() >= 3 && t.results.performance < self.global.performance)
            .take(8)
            .collect()
    }

    /// Strongest themes first (3+ first-try wins, above your performance).
    pub fn strong(&self) -> Vec<&ThemeResults> {
        let mut s: Vec<&ThemeResults> = self
            .relevant()
            .into_iter()
            .filter(|t| t.results.first_wins >= 3 && t.results.performance > self.global.performance)
            .collect();
        s.reverse();
        s.truncate(8);
        s
    }
}

pub fn parse_dashboard(v: &Value) -> Result<Dashboard, String> {
    let global = v.get("global").ok_or("Lichess sent a dashboard this app cannot read.")?;
    let mut themes: Vec<ThemeResults> = v
        .get("themes")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .map(|(k, t)| ThemeResults {
                    key: k.clone(),
                    name: t.get("theme").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| angle_name(k)),
                    results: t.get("results").map(Results::of).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    themes.sort_by(|a, b| b.results.nb.cmp(&a.results.nb).then(a.name.cmp(&b.name)));
    Ok(Dashboard { days: v.get("days").and_then(Value::as_u64).unwrap_or(0) as u32, global: Results::of(global), themes })
}

/// `GET /api/puzzle/dashboard/{days}`. None when no puzzle was played in that time.
pub fn dashboard(token: &str, days: u32) -> Result<Option<Dashboard>, String> {
    match json_body(&format!("/api/puzzle/dashboard/{}", days.max(1)), Some(token))? {
        None | Some(Value::Null) => Ok(None),
        Some(v) => parse_dashboard(&v).map(|d| (d.global.nb > 0).then_some(d)),
    }
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    /// Milliseconds since 1970.
    pub date: i64,
    pub win: bool,
    pub id: String,
    pub rating: u32,
    pub themes: Vec<String>,
    /// Puzzle start position.
    pub fen: Option<String>,
}

pub fn parse_activity(v: &Value) -> Option<Activity> {
    let p = v.get("puzzle")?;
    Some(Activity {
        date: v.get("date").and_then(Value::as_i64)?,
        win: v.get("win").and_then(Value::as_bool).unwrap_or(false),
        id: p.get("id")?.as_str()?.to_string(),
        rating: p.get("rating").and_then(Value::as_u64).unwrap_or(0) as u32,
        themes: p
            .get("themes")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default(),
        fen: p.get("fen").and_then(Value::as_str).filter(|f| !f.is_empty()).map(str::to_string),
    })
}

/// The latest `max` puzzles played, newest first; `before` (ms) pages further back.
pub fn activity(token: &str, max: usize, before: Option<i64>) -> Result<Vec<Activity>, String> {
    let mut path = format!("/api/puzzle/activity?max={max}");
    if let Some(b) = before {
        path.push_str(&format!("&before={b}"));
    }
    Ok(get_ndjson(&path, Some(token), max)?.iter().filter_map(parse_activity).collect())
}

/// "Today", "Yesterday", "5 days ago" or "2026-03-01", from ms timestamps.
pub fn when(date_ms: i64, now_ms: i64) -> String {
    let day = |ms: i64| ms.div_euclid(86_400_000);
    match day(now_ms) - day(date_ms) {
        i64::MIN..=0 => "Today".into(),
        1 => "Yesterday".into(),
        n @ 2..=6 => format!("{n} days ago"),
        _ => {
            // Civil date from days since 1970 (Howard Hinnant's algorithm).
            let z = day(date_ms) + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            format!("{y}-{m:02}-{d:02}")
        }
    }
}

// ---------------------------------------------------------------------------
// Retry your mistakes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub days: u32,
    pub theme: String,
    pub theme_name: String,
    /// Puzzles missed in that time (the total of the replay).
    pub nb: u32,
    /// Ids still to solve.
    pub remaining: Vec<String>,
}

pub fn parse_replay(v: &Value) -> Option<Replay> {
    let r = v.get("replay")?;
    let theme = r.get("theme").and_then(Value::as_str).unwrap_or("mix").to_string();
    Some(Replay {
        days: r.get("days").and_then(Value::as_u64).unwrap_or(0) as u32,
        theme_name: v.pointer("/angle/name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| angle_name(&theme)),
        theme,
        nb: r.get("nb").and_then(Value::as_u64).unwrap_or(0) as u32,
        remaining: r
            .get("remaining")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default(),
    })
}

/// `GET /api/puzzle/replay/{days}/{theme}`. None when there is nothing left to retry.
pub fn replay(token: &str, days: u32, theme: &str) -> Result<Option<Replay>, String> {
    let theme = if theme.trim().is_empty() { "mix" } else { theme.trim() };
    let v = json_body(&format!("/api/puzzle/replay/{}/{}", days.max(1), percent_encode(theme)), Some(token))?;
    Ok(v.as_ref().and_then(parse_replay).filter(|r| !r.remaining.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `GET /api/puzzle/PSjmf` (real answer, the API docs' example puzzle).
    const BY_ID: &str = r#"{"game":{"id":"AHGPPS44","perf":{"key":"blitz","name":"Blitz"},"rated":true,"players":[{"name":"EricRosen","title":"IM","flair":"travel-places.ambulance","patron":true,"patronColor":10,"id":"ericrosen","color":"white","rating":2642},{"name":"Anton_Volovikov","title":"FM","id":"anton_volovikov","color":"black","rating":2619}],"pgn":"d4 d5 Bf4 Bf5 Nf3 e6 c4 Nf6 Nc3 Bd6 Bg3 Nbd7 e3 O-O c5 Bxg3 hxg3 h6 Bd3 Ne4 Qc2 Ndf6 Nd2 Nxc3 Bxf5 exf5 bxc3 Ne4 Nxe4 fxe4 Rb1 b6 Rh5 bxc5 Rb5 cxd4 cxd4 c6 Qxc6 Rc8 Qxd5 Qf6 Qxe4 Rc1+ Ke2 Qa6 Qd5 Rc2+ Kf3 g6 Rxh6 Qf6+ Ke4","clock":"3+0"},"puzzle":{"id":"PSjmf","rating":2703,"plays":885,"solution":["g8g7","d5e5","f6e5"],"themes":["endgame","master","short","masterVsMaster","crushing"],"fen":"5rk1/p4p2/5qpR/1R1Q4/3PK3/4P1P1/P1r2PP1/8 b - - 1 1","lastMove":"f3e4","initialPly":52}}"#;

    /// `GET /api/puzzle/batch/{angle}` (the API docs' example; no fen/lastMove in batches).
    const BATCH: &str = r#"{"puzzles":[{"game":{"id":"FIF9BikS","perf":{"key":"classical","name":"Classical"},"rated":true,"players":[{"name":"Lola","title":"WFM","flair":"people.vampire-medium-skin-tone","id":"lola","color":"white","rating":1742},{"name":"Jacob","id":"jacob","color":"black","rating":1729}],"pgn":"e4 d6 Nf3 Nf6 Nc3 g6 d4 Bg7 Bg5 h6 Bxf6 exf6 Bc4 O-O Qd2 g5 h4 g4 Nh2 Nc6 d5 Ne5 Be2 h5 f4 Ng6 f5 Ne5 O-O-O Kh7 Kb1 Bh6 Qe1 a5 Nxg4 Nxg4 Bxg4 hxg4 Qe2 Rg8 Rd3 Rg7 Rg3 Qg8 Nd1 b6 Nf2 Ba6 c4 Bf4 Nxg4 Rxg4","clock":"15+15"},"puzzle":{"id":"8fcPS","rating":1080,"plays":25912,"solution":["g3g4","g8h8","g4f4"],"themes":["middlegame","fork","short","crushing"],"initialPly":51}},{"game":{"id":"aUMZz9lY","perf":{"key":"classical","name":"Classical"},"rated":true,"players":[{"name":"Ikem","id":"ikem","color":"white","rating":1685},{"name":"Yulia","title":"WNM","flair":"objects.optical-disk","id":"yulia","color":"black","rating":1681}],"pgn":"d4 b6 c4 Bb7 Nc3 e6 Bd2 Nc6 Nf3 Nf6 e4 Na5 d5 exd5 cxd5 Bb4 Bd3 Bxc3 Bxc3 c5 b3 Qe7 Qe2 O-O O-O Rfe8 Ng5 h6 Bxf6 Qxf6 Nh7 Kxh7","clock":"15+15"},"puzzle":{"id":"9RkvX","rating":1052,"plays":16492,"solution":["e4e5","h7g8","e5f6","e8e2","d3e2"],"themes":["middlegame","discoveredAttack","long","advantage"],"initialPly":31}}],"glicko":{"rating":1656,"deviation":57.35}}"#;

    /// `GET /api/puzzle/dashboard/30` (the API docs' example, shortened).
    const DASHBOARD: &str = r#"{"days":30,"global":{"nb":2184,"firstWins":1091,"replayWins":1,"puzzleRatingAvg":1546,"performance":1546},"themes":{"middlegame":{"theme":"Middlegame","results":{"nb":1264,"firstWins":637,"replayWins":1,"puzzleRatingAvg":1602,"performance":1606}},"endgame":{"theme":"Endgame","results":{"nb":661,"firstWins":319,"replayWins":0,"puzzleRatingAvg":1458,"performance":1441}},"fork":{"theme":"Fork","results":{"nb":523,"firstWins":271,"replayWins":1,"puzzleRatingAvg":1404,"performance":1422}},"pin":{"theme":"Pin","results":{"nb":148,"firstWins":77,"replayWins":0,"puzzleRatingAvg":1585,"performance":1605}},"hangingPiece":{"theme":"Hanging piece","results":{"nb":134,"firstWins":74,"replayWins":0,"puzzleRatingAvg":1537,"performance":1589}},"mate":{"theme":"Checkmate","results":{"nb":120,"firstWins":52,"replayWins":0,"puzzleRatingAvg":1306,"performance":1239}},"defensiveMove":{"theme":"Defensive move","results":{"nb":88,"firstWins":45,"replayWins":0,"puzzleRatingAvg":1787,"performance":1798}},"short":{"theme":"Short puzzle","results":{"nb":900,"firstWins":500,"replayWins":0,"puzzleRatingAvg":1500,"performance":1700}},"doubleCheck":{"theme":"Double check","results":{"nb":5,"firstWins":0,"replayWins":0,"puzzleRatingAvg":1695,"performance":1195}}}}"#;

    /// Two lines of `GET /api/puzzle/activity` (the first is the API docs' example).
    const ACTIVITY: [&str; 2] = [
        r#"{"date":1796166880580,"win":false,"puzzle":{"id":"1XuvU","rating":2187,"plays":26463,"solution":["e3h3","c4d3","h3d3"],"themes":["middlegame","short","crushing"],"fen":"r4r2/1pp2p1k/p2p3p/b2n1P2/2qP2Q1/2P1R3/P4PPP/2R4K w - - 1 1","lastMove":"f4d5"}}"#,
        r#"{"date":1796166800000,"win":true,"puzzle":{"id":"PSjmf","rating":2703,"plays":885,"solution":["g8g7","d5e5","f6e5"],"themes":["endgame"],"fen":"5rk1/p4p2/5qpR/1R1Q4/3PK3/4P1P1/P1r2PP1/8 b - - 1 1","lastMove":"f3e4"}}"#,
    ];

    /// `GET /api/puzzle/replay/90/mix` (the API docs' example, shortened).
    const REPLAY: &str = r#"{"replay":{"days":90,"theme":"mix","nb":1092,"remaining":["5eqse","AIqmp","CnM29"]},"angle":{"key":"mix","name":"Healthy mix","desc":"A bit of everything."}}"#;

    #[test]
    fn reads_puzzle_with_game() {
        let (p, g) = parse_full(BY_ID).unwrap();
        assert_eq!(p.id, "PSjmf");
        assert!(crate::puzzle::PuzzleState::new(&p).is_ok());
        let g = g.unwrap();
        assert_eq!(g.id, "AHGPPS44");
        assert_eq!(g.kind(), "Blitz 3+0 · rated");
        assert_eq!(g.white.unwrap().label(), "IM EricRosen (2642)");
        assert_eq!(g.black.unwrap().label(), "FM Anton_Volovikov (2619)");
        // The older fixtures (no players) still work.
        let (_, g) = parse_full(crate::lichess::fixtures::NEXT).unwrap();
        let g = g.unwrap();
        assert_eq!((g.white, g.black), (None, None));
    }

    #[test]
    fn reads_batch() {
        let list = parse_batch(BATCH).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].0.id, "8fcPS");
        assert_eq!(list[1].1.as_ref().unwrap().black.as_ref().unwrap().label(), "WNM Yulia (1681)");
        // Batches have no fen/lastMove; the position is rebuilt from the PGN.
        for (p, _) in &list {
            assert!(p.fen.is_none());
            assert!(crate::puzzle::PuzzleState::new(p).is_ok());
        }
        assert!(parse_batch("{}").is_err());
        assert_eq!(batch_path("", "normal", 5), "/api/puzzle/batch/mix?nb=5&difficulty=normal");
        assert_eq!(batch_path("fork", "", 99), "/api/puzzle/batch/fork?nb=50");
    }

    #[test]
    fn reads_dashboard() {
        let d = parse_dashboard(&serde_json::from_str(DASHBOARD).unwrap()).unwrap();
        assert_eq!(d.days, 30);
        assert_eq!(d.global.nb, 2184);
        assert_eq!(d.global.win_percent(), 49);
        assert_eq!(d.themes[0].key, "middlegame");
        let fork = d.themes.iter().find(|t| t.key == "fork").unwrap();
        assert_eq!(fork.results.unfixed(), 523 - 271 - 1);
        let weak: Vec<&str> = d.weak().iter().map(|t| t.key.as_str()).collect();
        // "doubleCheck" is played too little (5 <= 2184/40), "short" is never a weakness or strength.
        assert_eq!(weak, ["mate", "fork", "endgame"]);
        let strong: Vec<&str> = d.strong().iter().map(|t| t.key.as_str()).collect();
        assert_eq!(strong, ["defensiveMove", "middlegame", "pin", "hangingPiece"]);
    }

    #[test]
    fn reads_activity() {
        let a: Vec<Activity> =
            ACTIVITY.iter().filter_map(|l| parse_activity(&serde_json::from_str(l).unwrap())).collect();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].id, "1XuvU");
        assert!(!a[0].win && a[1].win);
        assert_eq!(a[0].rating, 2187);
        assert!(a[0].fen.as_deref().unwrap().starts_with("r4r2"));
        assert!(parse_activity(&serde_json::json!({"win": true})).is_none());
    }

    #[test]
    fn reads_replay() {
        let r = parse_replay(&serde_json::from_str(REPLAY).unwrap()).unwrap();
        assert_eq!((r.days, r.nb, r.theme.as_str(), r.theme_name.as_str()), (90, 1092, "mix", "Healthy mix"));
        assert_eq!(r.remaining, ["5eqse", "AIqmp", "CnM29"]);
    }

    #[test]
    fn names_and_dates() {
        assert_eq!(angle_name("mateIn5"), "Mate in 5 or more");
        assert_eq!(angle_name(""), "Healthy mix");
        assert_eq!(angle_name("Caro-Kann_Defense"), "Caro-Kann Defense");
        assert_eq!(angle_name("newThing"), "New thing");
        let day = 86_400_000;
        let now = 1_796_166_880_580;
        assert_eq!(when(now - 1000, now), "Today");
        assert_eq!(when(now - day, now), "Yesterday");
        assert_eq!(when(now - 3 * day, now), "3 days ago");
        assert_eq!(when(0, now), "1970-01-01");
        assert_eq!(when(1_709_251_200_000, now), "2024-03-01");
        // Every theme key in the catalogue is unique within its group.
        for (_, themes) in THEME_GROUPS {
            for (i, (k, _)) in themes.iter().enumerate() {
                assert!(!themes[..i].iter().any(|(x, _)| x == k));
            }
        }
    }

    /// Checks the live answers still parse. Run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_anonymous() {
        let (p, g) = by_id("PSjmf", None).unwrap();
        assert_eq!(p.id, "PSjmf");
        assert!(g.unwrap().white.is_some());
        let list = batch("fork", "normal", 3, None).unwrap();
        assert!(!list.is_empty());
        assert!(!batch("Sicilian_Defense", "", 1, None).unwrap().is_empty());
    }
}
