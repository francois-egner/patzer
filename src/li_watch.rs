//! Lichess TV, game streams, broadcasts, streamers.
//!
//! Network calls (all anonymous GETs) and the parsers that turn Lichess answers into
//! plain data for the Watch screen.

#![allow(dead_code)]

use crate::lichess::{self, percent_encode, s};
use serde_json::Value;
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{Board, CastlingMode, Chess, Color, FromSetup, Position, Setup, Square};
use std::sync::atomic::AtomicBool;

// ---------------------------------------------------------------------------
// Positions and moves
// ---------------------------------------------------------------------------

/// A position from a FEN, as forgiving as possible (Chess960, variants with odd material).
/// None when it can't be drawn as a chess position (e.g. a variant without a king).
pub fn position_from_fen(fen: &str) -> Option<Chess> {
    let fen = fen.trim();
    let strict = |f: Fen, mode| {
        f.into_position::<Chess>(mode)
            .or_else(|e| e.ignore_invalid_castling_rights())
            .or_else(|e| e.ignore_invalid_ep_square())
            .or_else(|e| e.ignore_too_much_material())
            .or_else(|e| e.ignore_impossible_check())
            .ok()
    };
    if let Ok(f) = Fen::from_ascii(fen.as_bytes()) {
        if let Some(p) = strict(f.clone(), CastlingMode::Standard) {
            return Some(p);
        }
        if let Some(p) = strict(f, CastlingMode::Chess960) {
            return Some(p);
        }
    }
    // Variant FENs (pockets, promoted marks, check counters): keep only the pieces.
    let mut parts = fen.split_whitespace();
    let board_part: String = parts
        .next()?
        .split('[')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| *c != '~')
        .collect();
    let board: Board = board_part.parse().ok()?;
    let turn = if parts.next() == Some("b") { Color::Black } else { Color::White };
    let mut setup = Setup::empty();
    setup.board = board;
    setup.turn = turn;
    Chess::from_setup(setup, CastlingMode::Chess960)
        .or_else(|e| e.ignore_too_much_material())
        .or_else(|e| e.ignore_impossible_check())
        .ok()
}

/// The two squares of a UCI move ("e2e4", "e7e8q", "P@e4" gives only the target).
pub fn uci_squares(uci: &str) -> (Option<Square>, Option<Square>) {
    let sq = |t: &str| t.parse::<Square>().ok();
    if uci.len() >= 4 && uci.is_char_boundary(2) && uci.is_char_boundary(4) {
        if uci.as_bytes()[1] == b'@' {
            return (None, sq(&uci[2..4]));
        }
        return (sq(&uci[0..2]), sq(&uci[2..4]));
    }
    (None, None)
}

/// SAN of a UCI move in a position; the UCI text when it can't be read.
pub fn san_of(pos: Option<&Chess>, uci: &str) -> String {
    let Some(pos) = pos else { return uci.to_string() };
    match uci.parse::<UciMove>().ok().and_then(|u| u.to_move(pos).ok()) {
        Some(m) => SanPlus::from_move(pos.clone(), m).to_string(),
        None => uci.to_string(),
    }
}

/// Side to move from a FEN.
pub fn fen_turn(fen: &str) -> Color {
    if fen.split_whitespace().nth(1) == Some("b") { Color::Black } else { Color::White }
}

/// One position of a watched game.
#[derive(Clone, Debug)]
pub struct Ply {
    pub pos: Option<Chess>,
    pub fen: String,
    /// The move that led here, in SAN (empty for the first position shown).
    pub san: String,
    /// The same move in UCI (empty for the first position).
    pub uci: String,
    /// Clocks in milliseconds after this move, when known.
    pub wc: Option<u64>,
    pub bc: Option<u64>,
}

impl Ply {
    pub fn start(fen: &str, wc: Option<u64>, bc: Option<u64>) -> Ply {
        Ply { pos: position_from_fen(fen), fen: fen.to_string(), san: String::new(), uci: String::new(), wc, bc }
    }

    /// The next position, from its FEN and the move into it.
    pub fn next(&self, fen: &str, uci: &str, wc: Option<u64>, bc: Option<u64>) -> Ply {
        Ply {
            pos: position_from_fen(fen),
            fen: fen.to_string(),
            san: san_of(self.pos.as_ref(), uci),
            uci: uci.to_string(),
            wc,
            bc,
        }
    }

    pub fn turn(&self) -> Color {
        self.pos.as_ref().map(|p| p.turn()).unwrap_or_else(|| fen_turn(&self.fen))
    }

    /// Full-move number of this position.
    pub fn fullmove(&self) -> u32 {
        self.fen.split_whitespace().nth(5).and_then(|n| n.parse().ok()).unwrap_or(1)
    }
}

// ---------------------------------------------------------------------------
// Players
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WPlayer {
    pub name: String,
    pub title: String,
    pub rating: Option<u32>,
    /// Federation (broadcasts), e.g. "NOR".
    pub fed: String,
}

impl WPlayer {
    /// From a Lichess player object: {user: {name, title}, rating, aiLevel}.
    pub fn from_lichess(p: &Value) -> WPlayer {
        let user = p.get("user");
        let name = match (user, p.get("aiLevel").and_then(Value::as_u64)) {
            (Some(u), _) => s(u, "name"),
            (None, Some(l)) => lichess::ai_name(l as u8),
            _ => p.get("name").and_then(Value::as_str).unwrap_or("Anonymous").to_string(),
        };
        WPlayer {
            name,
            title: user.map(|u| s(u, "title")).unwrap_or_default(),
            rating: p.get("rating").and_then(Value::as_u64).map(|r| r as u32),
            fed: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// TV
// ---------------------------------------------------------------------------

/// TV channels in the order shown: (API key, label).
pub const CHANNELS: [(&str, &str); 16] = [
    ("best", "Top rated"),
    ("bullet", "Bullet"),
    ("blitz", "Blitz"),
    ("rapid", "Rapid"),
    ("classical", "Classical"),
    ("ultraBullet", "UltraBullet"),
    ("chess960", "Chess960"),
    ("crazyhouse", "Crazyhouse"),
    ("kingOfTheHill", "King of the Hill"),
    ("threeCheck", "Three-check"),
    ("antichess", "Antichess"),
    ("atomic", "Atomic"),
    ("horde", "Horde"),
    ("racingKings", "Racing Kings"),
    ("bot", "Bot"),
    ("computer", "Computer"),
];

#[derive(Clone, Debug)]
pub struct TvChannel {
    pub key: String,
    pub label: String,
    /// The best-rated player of the channel's current game.
    pub player: WPlayer,
    pub game_id: String,
}

pub fn parse_channels(v: &Value) -> Vec<TvChannel> {
    let mut out = Vec::new();
    for (key, label) in CHANNELS {
        if let Some(c) = v.get(key) {
            out.push(TvChannel {
                key: key.to_string(),
                label: label.to_string(),
                player: WPlayer::from_lichess(c),
                game_id: s(c, "gameId"),
            });
        }
    }
    // Channels this app doesn't know yet go last.
    if let Some(o) = v.as_object() {
        for (k, c) in o {
            if !CHANNELS.iter().any(|(key, _)| key == k) && c.is_object() {
                out.push(TvChannel { key: k.clone(), label: k.clone(), player: WPlayer::from_lichess(c), game_id: s(c, "gameId") });
            }
        }
    }
    out
}

pub fn tv_channels() -> Result<Vec<TvChannel>, String> {
    Ok(parse_channels(&lichess::get_json("/api/tv/channels", None)?))
}

/// One line of the TV feed.
#[derive(Clone, Debug)]
pub enum FeedMsg {
    /// A new game is on: players (white, black) with their clock seconds, and the position.
    Featured { id: String, flipped: bool, white: (WPlayer, Option<u64>), black: (WPlayer, Option<u64>), fen: String },
    /// A move: position, last move, clocks in seconds.
    Fen { fen: String, lm: String, wc: Option<u64>, bc: Option<u64> },
}

pub fn parse_feed(v: &Value) -> Option<FeedMsg> {
    let d = v.get("d")?;
    match v.get("t")?.as_str()? {
        "featured" => {
            let mut white = (WPlayer::default(), None);
            let mut black = (WPlayer::default(), None);
            for p in d.get("players")?.as_array()? {
                let entry = (WPlayer::from_lichess(p), p.get("seconds").and_then(Value::as_u64));
                if s(p, "color") == "black" { black = entry } else { white = entry }
            }
            Some(FeedMsg::Featured {
                id: s(d, "id"),
                flipped: s(d, "orientation") == "black",
                white,
                black,
                fen: s(d, "fen"),
            })
        }
        "fen" => Some(FeedMsg::Fen {
            fen: s(d, "fen"),
            lm: s(d, "lm"),
            wc: d.get("wc").and_then(Value::as_u64),
            bc: d.get("bc").and_then(Value::as_u64),
        }),
        _ => None,
    }
}

/// Follow a TV channel ("best" is the main channel) until `stop` or the stream ends.
pub fn stream_tv(channel: &str, stop: &AtomicBool, mut on_msg: impl FnMut(FeedMsg)) -> Result<(), String> {
    let path = if channel == "best" { "/api/tv/feed".to_string() } else { format!("/api/tv/{channel}/feed") };
    lichess::stream_json(&path, None, stop, |v| {
        if let Some(m) = parse_feed(&v) {
            on_msg(m);
        }
        true
    })
}

// ---------------------------------------------------------------------------
// Game streams
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct GameInfo {
    pub id: String,
    pub variant: String,
    pub speed: String,
    pub rated: bool,
    pub white: WPlayer,
    pub black: WPlayer,
    /// Set when the game is over: Lichess status name ("mate", "resign", ...).
    pub status: Option<String>,
    pub winner: Option<Color>,
    /// Initial time and increment in seconds, when known.
    pub clock: Option<(u64, u64)>,
}

#[derive(Clone, Debug)]
pub enum GameLine {
    Info(GameInfo),
    Pos { fen: String, lm: String, wc: Option<u64>, bc: Option<u64> },
}

fn status_name(v: &Value) -> String {
    match v.get("status") {
        Some(Value::Object(o)) => o.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        Some(Value::String(st)) => st.clone(),
        _ => String::new(),
    }
}

/// Status names of games still being played.
pub fn is_playing_status(st: &str) -> bool {
    matches!(st, "" | "created" | "started")
}

pub fn parse_game_info(v: &Value) -> GameInfo {
    let variant = match v.get("variant") {
        Some(Value::Object(o)) => o.get("key").and_then(Value::as_str).unwrap_or("standard").to_string(),
        Some(Value::String(st)) => st.clone(),
        _ => "standard".into(),
    };
    let st = status_name(v);
    let players = v.get("players");
    let player = |c: &str| players.and_then(|p| p.get(c)).map(WPlayer::from_lichess).unwrap_or_default();
    GameInfo {
        id: s(v, "id"),
        variant,
        speed: s(v, "speed"),
        rated: v.get("rated").and_then(Value::as_bool).unwrap_or(false),
        white: player("white"),
        black: player("black"),
        status: (!is_playing_status(&st)).then_some(st),
        winner: match s(v, "winner").as_str() {
            "white" => Some(Color::White),
            "black" => Some(Color::Black),
            _ => None,
        },
        clock: v.get("clock").and_then(|c| {
            Some((c.get("initial")?.as_u64()?, c.get("increment")?.as_u64()?))
        }),
    }
}

pub fn parse_game_line(v: &Value) -> Option<GameLine> {
    if v.get("id").is_some() && v.get("players").is_some() {
        return Some(GameLine::Info(parse_game_info(v)));
    }
    let fen = v.get("fen")?.as_str()?.to_string();
    Some(GameLine::Pos {
        fen,
        lm: s(v, "lm"),
        wc: v.get("wc").and_then(Value::as_u64),
        bc: v.get("bc").and_then(Value::as_u64),
    })
}

/// Stream any Lichess game: its description, every position so far, then each new move,
/// and a final description when it ends.
pub fn stream_game(id: &str, stop: &AtomicBool, mut on_line: impl FnMut(GameLine)) -> Result<(), String> {
    lichess::stream_json(&format!("/api/stream/game/{id}"), None, stop, |v| {
        if let Some(l) = parse_game_line(&v) {
            on_line(l);
        }
        true
    })
}

/// A Lichess game id from what the user pasted: a link, or the 8- or 12-letter id.
pub fn parse_game_id(input: &str) -> Option<String> {
    let t = input.trim().trim_end_matches('/');
    let t = t.split(['?', '#']).next().unwrap_or_default();
    let ok = |w: &str| (w.len() == 8 || w.len() == 12) && w.chars().all(|c| c.is_ascii_alphanumeric());
    let segments: Vec<&str> = if t.contains("lichess.org") {
        t.split("lichess.org").nth(1).unwrap_or_default().split('/').filter(|w| !w.is_empty()).collect()
    } else {
        vec![t]
    };
    // lichess.org/{id}, lichess.org/{id}/black, lichess.org/embed/game/{id}
    segments.iter().find(|w| ok(w)).map(|w| w[..8].to_string())
}

/// The game a user is playing now (or their last game): its id and whether it is still going.
pub fn current_game(username: &str) -> Result<(String, bool), String> {
    let name = username.trim();
    if name.is_empty() {
        return Err("Type a Lichess username first.".into());
    }
    let path = format!("/api/user/{}/current-game?moves=false&tags=false&clocks=false&evals=false&opening=false", percent_encode(name));
    let v = lichess::get_json(&path, None).map_err(|e| {
        if e.contains("404") || e.contains("not found") || e.contains("Not found") {
            format!("{name} has no games on Lichess, or the name is wrong.")
        } else {
            e
        }
    })?;
    parse_current_game(&v).ok_or_else(|| format!("{name} has no game to watch."))
}

pub fn parse_current_game(v: &Value) -> Option<(String, bool)> {
    let id = s(v, "id");
    if id.is_empty() {
        return None;
    }
    Some((id, is_playing_status(&status_name(v))))
}

// ---------------------------------------------------------------------------
// Streamers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Streamer {
    /// Lichess username.
    pub user: String,
    pub title: String,
    /// Name on their streamer page.
    pub display: String,
    pub headline: String,
    /// The title of the stream.
    pub status: String,
    pub service: String,
    pub url: String,
    pub lang: String,
}

pub fn parse_streamers(v: &Value) -> Vec<Streamer> {
    let Some(arr) = v.as_array() else { return Vec::new() };
    arr.iter()
        .map(|x| {
            let stream = x.get("stream").cloned().unwrap_or(Value::Null);
            let streamer = x.get("streamer").cloned().unwrap_or(Value::Null);
            let service = s(&stream, "service");
            let mut url = s(&streamer, &service);
            if url.is_empty() {
                url = [s(&streamer, "twitch"), s(&streamer, "youtube")].into_iter().find(|u| !u.is_empty()).unwrap_or_default();
            }
            if url.is_empty() {
                url = format!("{}/streamer/{}", lichess::HOST, s(x, "id"));
            }
            Streamer {
                user: s(x, "name"),
                title: s(x, "title"),
                display: s(&streamer, "name"),
                headline: s(&streamer, "headline"),
                status: s(&stream, "status"),
                service,
                url,
                lang: s(&stream, "lang"),
            }
        })
        .collect()
}

pub fn live_streamers() -> Result<Vec<Streamer>, String> {
    Ok(parse_streamers(&lichess::get_json("/api/streamer/live", None)?))
}

// ---------------------------------------------------------------------------
// Broadcasts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Broadcast {
    pub tour_id: String,
    pub name: String,
    /// Format, time control and place in one line.
    pub info: String,
    pub tier: u32,
    /// A round is being played now.
    pub live: bool,
    /// The round shown in the list (current or next).
    pub round_name: String,
    pub round_id: String,
    pub starts_at: Option<i64>,
}

fn parse_broadcast_entry(x: &Value) -> Option<Broadcast> {
    let tour = x.get("tour")?;
    let round = x.get("round").cloned().unwrap_or(Value::Null);
    let info = tour.get("info").cloned().unwrap_or(Value::Null);
    let parts: Vec<String> =
        ["format", "tc", "location"].iter().map(|k| s(&info, k)).filter(|t| !t.is_empty()).collect();
    Some(Broadcast {
        tour_id: s(tour, "id"),
        name: s(tour, "name"),
        info: parts.join(" · "),
        tier: tour.get("tier").and_then(Value::as_u64).unwrap_or(0) as u32,
        live: round.get("ongoing").and_then(Value::as_bool).unwrap_or(false),
        round_name: s(&round, "name"),
        round_id: s(&round, "id"),
        starts_at: round.get("startsAt").and_then(Value::as_i64),
    })
}

/// /api/broadcast/top: the active broadcasts (live ones first), then recent past ones.
pub fn parse_broadcast_top(v: &Value) -> (Vec<Broadcast>, Vec<Broadcast>) {
    let list = |a: Option<&Value>| -> Vec<Broadcast> {
        a.and_then(Value::as_array).map(|a| a.iter().filter_map(parse_broadcast_entry).collect()).unwrap_or_default()
    };
    let mut active = list(v.get("active"));
    active.sort_by_key(|b| !b.live); // stable: keeps Lichess order otherwise
    let past = list(v.get("past").and_then(|p| p.get("currentPageResults")));
    (active, past)
}

pub fn broadcast_top() -> Result<(Vec<Broadcast>, Vec<Broadcast>), String> {
    Ok(parse_broadcast_top(&lichess::get_json("/api/broadcast/top", None)?))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub id: String,
    pub name: String,
    pub ongoing: bool,
    pub finished: bool,
    pub starts_at: Option<i64>,
}

fn parse_round(r: &Value) -> Round {
    Round {
        id: s(r, "id"),
        name: s(r, "name"),
        ongoing: r.get("ongoing").and_then(Value::as_bool).unwrap_or(false),
        finished: r.get("finished").and_then(Value::as_bool).unwrap_or(false),
        starts_at: r.get("startsAt").and_then(Value::as_i64),
    }
}

#[derive(Clone, Debug)]
pub struct Tour {
    pub id: String,
    pub name: String,
    pub info: String,
    pub url: String,
    pub rounds: Vec<Round>,
    pub default_round: Option<String>,
}

pub fn parse_tour(v: &Value) -> Option<Tour> {
    let t = v.get("tour")?;
    let b = parse_broadcast_entry(v)?;
    let rounds: Vec<Round> = v.get("rounds").and_then(Value::as_array).map(|a| a.iter().map(parse_round).collect()).unwrap_or_default();
    let default_round = v
        .get("defaultRoundId")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| rounds.iter().find(|r| r.ongoing).map(|r| r.id.clone()))
        .or_else(|| rounds.iter().rev().find(|r| r.finished).map(|r| r.id.clone()))
        .or_else(|| rounds.first().map(|r| r.id.clone()));
    Some(Tour { id: b.tour_id, name: b.name, info: b.info, url: s(t, "url"), rounds, default_round })
}

pub fn broadcast_tour(id: &str) -> Result<Tour, String> {
    parse_tour(&lichess::get_json(&format!("/api/broadcast/{id}"), None)?)
        .ok_or_else(|| "Lichess sent a broadcast this app can't read.".into())
}

#[derive(Clone, Debug)]
pub struct BPlayer {
    pub player: WPlayer,
    /// Clock in milliseconds at the last move.
    pub clock: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct BGame {
    pub id: String,
    pub fen: String,
    pub pos: Option<Chess>,
    pub white: BPlayer,
    pub black: BPlayer,
    pub last_move: String,
    /// Seconds the side to move has been thinking.
    pub think: Option<u64>,
    /// "*" while playing, else "1-0", "0-1", "½-½".
    pub status: String,
}

impl BGame {
    pub fn playing(&self) -> bool {
        self.status == "*" || self.status.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct RoundGames {
    pub round: Round,
    pub games: Vec<BGame>,
}

fn parse_bplayer(p: Option<&Value>) -> BPlayer {
    let Some(p) = p else { return BPlayer { player: WPlayer::default(), clock: None } };
    BPlayer {
        player: WPlayer {
            name: s(p, "name"),
            title: s(p, "title"),
            rating: p.get("rating").and_then(Value::as_u64).map(|r| r as u32),
            fed: s(p, "fed"),
        },
        // Broadcast clocks are in centiseconds.
        clock: p.get("clock").and_then(Value::as_u64).map(|c| c * 10),
    }
}

pub fn parse_round_games(v: &Value) -> Option<RoundGames> {
    let round = parse_round(v.get("round")?);
    let games = v
        .get("games")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|g| {
                    let players = g.get("players").and_then(Value::as_array);
                    let fen = g.get("fen").and_then(Value::as_str).unwrap_or(START_FEN).to_string();
                    BGame {
                        id: s(g, "id"),
                        pos: position_from_fen(&fen),
                        fen,
                        white: parse_bplayer(players.and_then(|p| p.first())),
                        black: parse_bplayer(players.and_then(|p| p.get(1))),
                        last_move: s(g, "lastMove"),
                        think: g.get("thinkTime").and_then(Value::as_u64),
                        status: s(g, "status"),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Some(RoundGames { round, games })
}

pub fn broadcast_round(round_id: &str) -> Result<RoundGames, String> {
    parse_round_games(&lichess::get_json(&format!("/api/broadcast/-/-/{round_id}"), None)?)
        .ok_or_else(|| "Lichess sent a round this app can't read.".into())
}

/// One game of a broadcast round with all its moves (the round is a study, the game a chapter).
pub fn broadcast_game_pgn(round_id: &str, game_id: &str) -> Result<PgnGame, String> {
    let text = lichess::get_text(&format!("/api/study/{round_id}/{game_id}.pgn?clocks=true&comments=false"), None)?;
    parse_pgn(&text)
}

// ---------------------------------------------------------------------------
// PGN
// ---------------------------------------------------------------------------

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

#[derive(Clone, Debug)]
pub struct PgnGame {
    pub tags: Vec<(String, String)>,
    /// Every position, the first one being the start.
    pub plies: Vec<Ply>,
    pub result: String,
}

impl PgnGame {
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// Splits a text with several PGN games into one text per game.
pub fn split_pgns(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_moves = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('[') && in_moves {
            out.push(std::mem::take(&mut cur));
            in_moves = false;
        }
        if !t.is_empty() && !t.starts_with('[') {
            in_moves = true;
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// "[%clk 1:30:55]" inside a comment, in milliseconds.
fn clock_in(comment: &str) -> Option<u64> {
    let i = comment.find("%clk")?;
    let t = comment[i + 4..].trim_start();
    let t: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == ':' || *c == '.').collect();
    let mut secs = 0.0f64;
    for part in t.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some((secs * 1000.0).round() as u64)
}

/// Reads one PGN game: tags, moves (with %clk clocks), result. Variations are skipped.
/// Stops quietly at a move it can't read, keeping what came before.
pub fn parse_pgn(text: &str) -> Result<PgnGame, String> {
    let mut tags = Vec::new();
    let mut movetext = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') && movetext.trim().is_empty() {
            let inner = &t[1..t.len() - 1];
            if let Some((k, v)) = inner.split_once(' ') {
                tags.push((k.to_string(), v.trim().trim_matches('"').replace("\\\"", "\"")));
            }
        } else {
            movetext.push_str(line);
            movetext.push('\n');
        }
    }
    if tags.is_empty() && movetext.trim().is_empty() {
        return Err("The game record is empty.".into());
    }
    let tag = |k: &str| tags.iter().find(|(key, _)| key == k).map(|(_, v): &(String, String)| v.clone());
    let start_fen = tag("FEN").unwrap_or_else(|| START_FEN.to_string());
    let mut plies = vec![Ply::start(&start_fen, None, None)];
    let mut result = tag("Result").unwrap_or_else(|| "*".into());

    // Tokens: comments, variations and moves.
    let chars: Vec<char> = movetext.chars().collect();
    let mut i = 0;
    let mut depth = 0usize;
    let mut broken = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' {
            let end = chars[i..].iter().position(|&x| x == '}').map(|p| i + p).unwrap_or(chars.len());
            if depth == 0 {
                let comment: String = chars[i + 1..end.min(chars.len())].iter().collect();
                if let (Some(ms), Some(last)) = (clock_in(&comment), plies.last_mut()) {
                    if !last.uci.is_empty() {
                        // The clock belongs to the side that just moved.
                        if last.turn() == Color::Black { last.wc = Some(ms) } else { last.bc = Some(ms) }
                    }
                }
            }
            i = end + 1;
            continue;
        }
        if c == ';' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '(' {
            depth += 1;
            i += 1;
            continue;
        }
        if c == ')' {
            depth = depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], '{' | '(' | ')' | ';') {
            i += 1;
        }
        if depth > 0 || broken {
            continue;
        }
        let tok: String = chars[start..i].iter().collect();
        if matches!(tok.as_str(), "1-0" | "0-1" | "1/2-1/2" | "½-½" | "*") {
            result = tok;
            continue;
        }
        let tok = tok.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let tok = tok.trim_end_matches(['!', '?']);
        if tok.is_empty() || tok.starts_with('$') {
            continue;
        }
        let prev = plies.last().unwrap();
        let Some(pos) = prev.pos.clone() else {
            broken = true;
            continue;
        };
        let Some(m) = tok.parse::<SanPlus>().ok().and_then(|san| san.san.to_move(&pos).ok()) else {
            broken = true;
            continue;
        };
        let san = SanPlus::from_move(pos.clone(), m).to_string();
        let uci = UciMove::from_standard(m).to_string();
        let next = pos.play(m).map_err(|_| format!("Could not play '{tok}'."))?;
        let fen = Fen::from_position(&next, shakmaty::EnPassantMode::Legal).to_string();
        let (wc, bc) = (prev.wc, prev.bc);
        plies.push(Ply { pos: Some(next), fen, san, uci, wc, bc });
    }
    Ok(PgnGame { tags, plies, result })
}

/// Result in plain words, from a PGN result or broadcast status.
pub fn result_words(result: &str) -> Option<&'static str> {
    match result {
        "1-0" => Some("White won"),
        "0-1" => Some("Black won"),
        "1/2-1/2" | "½-½" => Some("Draw"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNELS_JSON: &str = r#"{"chess960":{"user":{"name":"pacherock","id":"pacherock"},"rating":2278,"gameId":"g4iCeJ5E","color":"black"},"best":{"user":{"name":"Amirreza_p","title":"GM","flair":"objects.crown","id":"amirreza_p"},"rating":3094,"gameId":"fvKTi5O4","color":"black"},"computer":{"user":{"name":"ANGRYDOGCHESS","id":"angrydogchess"},"rating":2151,"gameId":"fs3ZUDQR","color":"black"},"bot":{"user":{"name":"cinder-bot","title":"BOT","flair":"nature.fire","id":"cinder-bot"},"rating":2998,"gameId":"ukpuHzwy","color":"white"},"newThing":{"user":{"name":"x","id":"x"},"rating":1500,"gameId":"abcdefgh","color":"white"}}"#;

    #[test]
    fn channels() {
        let c = parse_channels(&serde_json::from_str(CHANNELS_JSON).unwrap());
        assert_eq!(c[0].key, "best");
        assert_eq!(c[0].label, "Top rated");
        assert_eq!(c[0].player.name, "Amirreza_p");
        assert_eq!(c[0].player.title, "GM");
        assert_eq!(c[0].player.rating, Some(3094));
        assert_eq!(c[0].game_id, "fvKTi5O4");
        assert_eq!(c[1].key, "chess960");
        assert_eq!(c.last().unwrap().key, "newThing");
        assert_eq!(c.len(), 5);
    }

    #[test]
    fn feed_lines() {
        let f: Value = serde_json::from_str(r#"{"t":"featured","d":{"id":"QFjOEfh3","orientation":"black","players":[{"color":"white","user":{"name":"canc3111","flair":"nature.fire","id":"canc3111"},"rating":2788,"seconds":180},{"color":"black","user":{"name":"MrLion3000","title":"IM","id":"mrlion3000"},"rating":2885,"seconds":175}],"fen":"1rbqr1k1/p1b2pp1/2p2n1p/8/3P4/2N2B1P/PPP2PP1/R1BQR1K1 b - - 3 13"}}"#).unwrap();
        match parse_feed(&f).unwrap() {
            FeedMsg::Featured { id, flipped, white, black, fen } => {
                assert_eq!(id, "QFjOEfh3");
                assert!(flipped);
                assert_eq!(white.0.name, "canc3111");
                assert_eq!(white.1, Some(180));
                assert_eq!(black.0.title, "IM");
                assert_eq!(black.1, Some(175));
                assert!(position_from_fen(&fen).is_some());
            }
            _ => panic!("expected featured"),
        }
        let m: Value = serde_json::from_str(r#"{"t":"fen","d":{"fen":"1rbq2k1/p1b2pp1/2p2n1p/8/3P4/2N2B1P/PPP2PP1/R1BQr1K1 w - - 0 14","lm":"e8e1","wc":158,"bc":162}}"#).unwrap();
        match parse_feed(&m).unwrap() {
            FeedMsg::Fen { lm, wc, bc, .. } => {
                assert_eq!(lm, "e8e1");
                assert_eq!((wc, bc), (Some(158), Some(162)));
            }
            _ => panic!("expected fen"),
        }
    }

    #[test]
    fn plies_and_san() {
        let start = Ply::start("1rbqr1k1/p1b2pp1/2p2n1p/8/3P4/2N2B1P/PPP2PP1/R1BQR1K1 b - - 3 13", None, None);
        let next = start.next("1rbq2k1/p1b2pp1/2p2n1p/8/3P4/2N2B1P/PPP2PP1/R1BQr1K1 w - - 0 14", "e8e1", Some(158_000), Some(162_000));
        assert_eq!(next.san, "Rxe1+");
        assert_eq!(next.turn(), Color::White);
        assert_eq!(next.fullmove(), 14);
        assert_eq!(uci_squares("e8e1"), (Some(Square::E8), Some(Square::E1)));
        assert_eq!(uci_squares("P@e4"), (None, Some(Square::E4)));
        // Castling as sent by Lichess (king two squares).
        let p = Ply::start("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", None, None);
        assert_eq!(p.next("r3k2r/8/8/8/8/8/8/R4RK1 b kq - 1 1", "e1g1", None, None).san, "O-O");
    }

    #[test]
    fn variant_fens() {
        assert!(position_from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR[] w KQkq - 0 1").is_some());
        assert!(position_from_fen("bbqnrkrn/pppppppp/8/8/8/8/PPPPPPPP/BBQNRKRN w GEge - 0 1").is_some());
        assert!(position_from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 3+3 0 1").is_some());
        assert!(position_from_fen("garbage").is_none());
    }

    const STREAM: &str = r#"{"id":"fvKTi5O4","variant":{"key":"standard","name":"Standard","short":"Std"},"speed":"bullet","perf":"bullet","rated":true,"source":"pool","createdAt":1797286528529,"players":{"white":{"user":{"name":"Amirreza_p","title":"GM","flair":"objects.crown","id":"amirreza_p"},"rating":3094,"ratingDiff":7},"black":{"user":{"name":"Hripach007","title":"IM","flair":"smileys.face-savoring-food","id":"hripach007"},"rating":3150,"ratingDiff":-6}}}
{"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","wc":60,"bc":60}
{"fen":"rnbqkbnr/pppppppp/8/8/2P5/8/PP1PPPPP/RNBQKBNR b KQkq - 0 1","lm":"c2c4","wc":60,"bc":60}
{"id":"fvKTi5O4","variant":{"key":"standard","name":"Standard","short":"Std"},"speed":"bullet","perf":"bullet","rated":true,"source":"pool","createdAt":1797286528529,"fen":"8/5b1p/pr3k2/R7/5N1P/4P3/1p2PK2/1B6 b - - 2 39","turns":77,"status":{"id":31,"name":"resign"},"winner":"white","players":{"white":{"user":{"name":"Amirreza_p","title":"GM","id":"amirreza_p"},"rating":3094,"ratingDiff":7},"black":{"user":{"name":"Hripach007","title":"IM","id":"hripach007"},"rating":3150,"ratingDiff":-6}}}"#;

    #[test]
    fn game_stream_lines() {
        let lines: Vec<GameLine> =
            STREAM.lines().map(|l| parse_game_line(&serde_json::from_str(l).unwrap()).unwrap()).collect();
        match &lines[0] {
            GameLine::Info(g) => {
                assert_eq!(g.id, "fvKTi5O4");
                assert_eq!(g.speed, "bullet");
                assert!(g.rated);
                assert_eq!(g.white.name, "Amirreza_p");
                assert_eq!(g.black.rating, Some(3150));
                assert_eq!(g.status, None);
            }
            _ => panic!(),
        }
        match &lines[2] {
            GameLine::Pos { lm, wc, .. } => {
                assert_eq!(lm, "c2c4");
                assert_eq!(*wc, Some(60));
            }
            _ => panic!(),
        }
        match &lines[3] {
            GameLine::Info(g) => {
                assert_eq!(g.status.as_deref(), Some("resign"));
                assert_eq!(g.winner, Some(Color::White));
            }
            _ => panic!(),
        }
        // A computer opponent.
        let ai: Value = serde_json::from_str(r#"{"id":"fs3ZUDQR","variant":{"key":"standard"},"speed":"rapid","rated":false,"players":{"white":{"aiLevel":8},"black":{"user":{"name":"ANGRYDOGCHESS","id":"angrydogchess"},"rating":2151}}}"#).unwrap();
        assert_eq!(parse_game_info(&ai).white.name, "Lichess AI level 8");
    }

    #[test]
    fn game_ids() {
        assert_eq!(parse_game_id("https://lichess.org/fvKTi5O4").as_deref(), Some("fvKTi5O4"));
        assert_eq!(parse_game_id("lichess.org/fvKTi5O4/black").as_deref(), Some("fvKTi5O4"));
        assert_eq!(parse_game_id("https://lichess.org/fvKTi5O4abcd").as_deref(), Some("fvKTi5O4"));
        assert_eq!(parse_game_id("https://lichess.org/embed/game/fvKTi5O4?theme=auto").as_deref(), Some("fvKTi5O4"));
        assert_eq!(parse_game_id("  fvKTi5O4 ").as_deref(), Some("fvKTi5O4"));
        assert_eq!(parse_game_id("https://lichess.org/@/someone"), None);
        assert_eq!(parse_game_id("hello"), None);
    }

    #[test]
    fn current_game_json() {
        let v: Value = serde_json::from_str(r#"{"id":"fvKTi5O4","rated":true,"variant":"standard","speed":"bullet","status":"resign","players":{}}"#).unwrap();
        assert_eq!(parse_current_game(&v), Some(("fvKTi5O4".into(), false)));
        let v: Value = serde_json::from_str(r#"{"id":"abcdefgh","status":"started"}"#).unwrap();
        assert_eq!(parse_current_game(&v), Some(("abcdefgh".into(), true)));
    }

    #[test]
    fn streamers() {
        let v: Value = serde_json::from_str(r#"[{"name":"Sissa-Chess","flair":"objects.stopwatch","patron":true,"id":"sissa-chess","stream":{"service":"youtube","status":"Round 2 live","lang":"es"},"streamer":{"name":"Sissa Chess","headline":"Disfrutando siempre de la magia del ajedrez","youtube":"https://www.youtube.com/channel/UChY/live","image":"https://image.lichess.org/x"}},{"name":"Someone","title":"GM","id":"someone","stream":{"service":"twitch","status":"Blitz","lang":"en"},"streamer":{"name":"Some One","twitch":"https://www.twitch.tv/someone"}}]"#).unwrap();
        let s = parse_streamers(&v);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].user, "Sissa-Chess");
        assert_eq!(s[0].url, "https://www.youtube.com/channel/UChY/live");
        assert_eq!(s[0].status, "Round 2 live");
        assert_eq!(s[1].title, "GM");
        assert_eq!(s[1].url, "https://www.twitch.tv/someone");
    }

    #[test]
    fn broadcast_lists() {
        let v: Value = serde_json::from_str(r#"{"active":[{"tour":{"id":"XksmkCyx","name":"Sunway Sitges 2026 | Group A","slug":"s","info":{"format":"10-round Swiss","tc":"90 min / 40 moves + 30 min + 30 sec / move","location":"Sitges, Spain"},"tier":4},"round":{"id":"bE8qvbKg","name":"Round 4","slug":"round-4","startsAt":1797349500000}},{"tour":{"id":"YYYYYYYY","name":"COPA MERCOSUR 2026 - ITT","info":{}},"round":{"id":"n0popexB","name":"Round 2","ongoing":true}}],"upcoming":[],"past":{"currentPage":1,"currentPageResults":[{"tour":{"id":"ycVtl2B5","name":"FIDE World Rapid","info":{"tc":"5 min + 3 sec/move"}},"round":{"id":"r1","name":"Round 9","finished":true}}]}}"#).unwrap();
        let (active, past) = parse_broadcast_top(&v);
        assert_eq!(active.len(), 2);
        assert!(active[0].live);
        assert_eq!(active[0].round_id, "n0popexB");
        assert_eq!(active[1].info, "10-round Swiss · 90 min / 40 moves + 30 min + 30 sec / move · Sitges, Spain");
        assert_eq!(active[1].starts_at, Some(1797349500000));
        assert_eq!(past.len(), 1);
        assert_eq!(past[0].name, "FIDE World Rapid");
    }

    #[test]
    fn tour_and_round() {
        let t: Value = serde_json::from_str(r#"{"tour":{"id":"33Q3suhK","name":"Magistral Szmetan-Giardelli 2026","info":{"format":"10-player round-robin","tc":"90 min + 30 min"},"url":"https://lichess.org/broadcast/m/33Q3suhK"},"rounds":[{"id":"BlO9e45R","name":"Round 1","finished":true,"startsAt":1797183000000},{"id":"pqF0TBAK","name":"Round 2","finished":true},{"id":"esoJGrUR","name":"Round 3","startsAt":1797357600000}],"defaultRoundId":"pqF0TBAK"}"#).unwrap();
        let tour = parse_tour(&t).unwrap();
        assert_eq!(tour.rounds.len(), 3);
        assert_eq!(tour.default_round.as_deref(), Some("pqF0TBAK"));
        assert!(tour.rounds[0].finished);

        let r: Value = serde_json::from_str(r##"{"round":{"id":"n0popexB","name":"Round 2","ongoing":true},"tour":{},"games":[{"id":"D6sbirRp","name":"Silva, Luca - Ribeiro","fen":"r3kbnr/ppqb1ppp/4p3/3pP3/1n1P4/3BBN2/PP3PPP/RN1Q1RK1 b kq - 4 9","players":[{"name":"Silva, Luca","title":"FM","rating":2282,"fideId":147370,"fed":"ARG","clock":550800},{"name":"Ribeiro, Matheus","title":"FM","rating":2413,"fed":"BRA","clock":507300}],"lastMove":"e1h1","thinkTime":153,"status":"*"},{"id":"1cqNYRlI","fen":"3b1B2/5p1k/1p4R1/3pP2Q/q1r4p/7P/6PK/8 b - - 3 47","players":[{"name":"Tari, Aryan","rating":2650,"clock":43900},{"name":"Perez Ponsa","clock":5200}],"lastMove":"h6f8","check":"#","status":"1-0"}]}"##).unwrap();
        let rg = parse_round_games(&r).unwrap();
        assert!(rg.round.ongoing);
        assert_eq!(rg.games.len(), 2);
        let g = &rg.games[0];
        assert!(g.playing());
        assert!(g.pos.is_some());
        assert_eq!(g.white.player.fed, "ARG");
        assert_eq!(g.white.clock, Some(5_508_000));
        assert_eq!(g.think, Some(153));
        assert!(!rg.games[1].playing());
        assert_eq!(result_words(&rg.games[1].status), Some("White won"));
    }

    const PGN2: &str = r#"[Event "Round 2: Tari, Aryan - Perez Ponsa, Federico"]
[Site "https://lichess.org/broadcast/m/round-2/pqF0TBAK/1cqNYRlI"]
[White "Tari, Aryan"]
[Black "Perez Ponsa, Federico"]
[Result "1-0"]
[WhiteElo "2650"]

1. e4 { [%eval 0.18] [%clk 1:30:55] } 1... c5 { [%eval 0.32] [%clk 1:28:52] } 2. Nf3 { [%clk 1:31:11] } 2... d6 (2... Nc6 3. d4) 3. d4?! { Inaccuracy. } { [%clk 1:31:31] } 3... cxd4 $1 4. Nxd4 Nf6 5. Nc3 a6 6. O-O-O 1-0


[Event "Round 2: Shirov, Alexei - Cheparinov, Ivan"]
[White "Shirov, Alexei"]
[Black "Cheparinov, Ivan"]
[Result "*"]

1. d4 Nf6 *
"#;

    #[test]
    fn pgn() {
        let games = split_pgns(PGN2);
        assert_eq!(games.len(), 2);
        let g = parse_pgn(&games[0]).unwrap();
        assert_eq!(g.tag("White"), Some("Tari, Aryan"));
        assert_eq!(g.result, "1-0");
        // 10 legal moves, then the illegal O-O-O stops the reading.
        assert_eq!(g.plies.len(), 11);
        assert_eq!(g.plies[1].san, "e4");
        assert_eq!(g.plies[1].wc, Some(5_455_000));
        assert_eq!(g.plies[2].bc, Some(5_332_000));
        assert_eq!(g.plies[2].wc, Some(5_455_000));
        assert_eq!(g.plies[4].san, "d6");
        assert_eq!(g.plies[5].san, "d4");
        assert_eq!(g.plies[6].san, "cxd4");
        assert_eq!(g.plies[1].uci, "e2e4");
        let g2 = parse_pgn(&games[1]).unwrap();
        assert_eq!(g2.plies.len(), 3);
        assert_eq!(g2.result, "*");
        assert_eq!(g2.tag("Black"), Some("Cheparinov, Ivan"));
    }

    #[test]
    fn pgn_from_fen_and_empty() {
        let g = parse_pgn("[FEN \"r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1\"]\n\n1. O-O O-O-O *\n").unwrap();
        assert_eq!(g.plies.len(), 3);
        assert_eq!(g.plies[2].san, "O-O-O");
        let empty = parse_pgn("[White \"A\"]\n[Black \"B\"]\n\n*\n").unwrap();
        assert_eq!(empty.plies.len(), 1);
        assert!(parse_pgn("").is_err());
    }

    #[test]
    #[ignore]
    fn live_endpoints() {
        assert!(!tv_channels().unwrap().is_empty());
        let (active, past) = broadcast_top().unwrap();
        assert!(!active.is_empty() || !past.is_empty());
        let b = active.first().or(past.first()).unwrap();
        let tour = broadcast_tour(&b.tour_id).unwrap();
        let rid = tour.default_round.clone().unwrap();
        let rg = broadcast_round(&rid).unwrap();
        if let Some(g) = rg.games.first() {
            broadcast_game_pgn(&rid, &g.id).unwrap();
        }
        live_streamers().unwrap();
    }
}
