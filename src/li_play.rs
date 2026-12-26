//! Lichess play extras: the full game stream (chat, takebacks, variants, tournaments),
//! chat, ongoing games, and starting games with variants or correspondence time.
//!
//! The basic calls (seek, challenge, board actions) live in `lichess.rs`; this file adds the
//! parts of the Board API they don't cover.

use crate::lichess::{
    self, Event, GameFull, GameState, HOST, bearer, error_text, post, read_stream, read_stream_within, s, stream_agent,
};
use serde_json::Value;
use shakmaty::Color;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Variants the board here can play (shakmaty `Chess`, with Chess960 castling).
pub fn variant_supported(key: &str) -> bool {
    matches!(key, "" | "standard" | "chess960" | "fromPosition")
}

/// "Chess960" for "chess960", and so on.
pub fn variant_name(key: &str) -> &'static str {
    match key {
        "chess960" => "Chess960",
        "fromPosition" => "From position",
        "crazyhouse" => "Crazyhouse",
        "antichess" => "Antichess",
        "atomic" => "Atomic",
        "horde" => "Horde",
        "kingOfTheHill" => "King of the Hill",
        "racingKings" => "Racing Kings",
        "threeCheck" => "Three-check",
        _ => "Standard",
    }
}

// ---------------------------------------------------------------------------
// The game stream, with everything in it
// ---------------------------------------------------------------------------

/// The parts of `gameFull` that `lichess::GameFull` leaves out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameExtra {
    /// "standard", "chess960", "fromPosition", ...
    pub variant: String,
    /// The start position, when it is not the normal one.
    pub initial_fen: Option<String>,
    /// Set for arena tournament games.
    pub tournament_id: Option<String>,
    /// Days per move, for correspondence games.
    pub days: Option<u32>,
}

/// The parts of `gameState` that `lichess::GameState` leaves out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateExtra {
    pub wtakeback: bool,
    pub btakeback: bool,
}

impl StateExtra {
    /// The side proposing a takeback right now.
    pub fn takeback(&self) -> Option<Color> {
        if self.wtakeback {
            Some(Color::White)
        } else if self.btakeback {
            Some(Color::Black)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatLine {
    /// "player" or "spectator".
    pub room: String,
    pub user: String,
    pub text: String,
}

impl ChatLine {
    /// Messages Lichess itself writes ("White offers draw", ...).
    pub fn from_lichess(&self) -> bool {
        self.user.eq_ignore_ascii_case("lichess")
    }
}

#[derive(Clone, Debug)]
pub enum PlayMsg {
    Full(GameFull, GameExtra, StateExtra),
    State(GameState, StateExtra),
    Chat(ChatLine),
    /// The opponent left (`Some(seconds until a win or draw can be claimed)`) or came back.
    OpponentGone(Option<u64>),
}

fn state_extra(v: &Value) -> StateExtra {
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    StateExtra { wtakeback: flag("wtakeback"), btakeback: flag("btakeback") }
}

fn game_extra(v: &Value) -> GameExtra {
    let fen = s(v, "initialFen");
    let tid = s(v, "tournamentId");
    GameExtra {
        variant: v.get("variant").map(|x| s(x, "key")).unwrap_or_default(),
        initial_fen: (!fen.is_empty() && fen != "startpos").then_some(fen),
        tournament_id: (!tid.is_empty()).then_some(tid),
        days: v.get("daysPerTurn").and_then(Value::as_u64).map(|d| d as u32),
    }
}

pub fn parse_play_msg(v: &Value) -> Option<PlayMsg> {
    match v.get("type")?.as_str()? {
        "gameFull" => match lichess::parse_game_msg(v)? {
            lichess::GameMsg::Full(full) => {
                let st = v.get("state").map(state_extra).unwrap_or_default();
                Some(PlayMsg::Full(full, game_extra(v), st))
            }
            _ => None,
        },
        "gameState" => match lichess::parse_game_msg(v)? {
            lichess::GameMsg::State(st) => Some(PlayMsg::State(st, state_extra(v))),
            _ => None,
        },
        "chatLine" => Some(PlayMsg::Chat(ChatLine {
            room: s(v, "room"),
            user: s(v, "username"),
            text: s(v, "text"),
        })),
        "opponentGone" => match lichess::parse_game_msg(v)? {
            lichess::GameMsg::OpponentGone(g) => Some(PlayMsg::OpponentGone(g)),
            _ => None,
        },
        _ => None,
    }
}

/// Follow one game until it ends or `stop` is set.
pub fn stream_game(token: &str, id: &str, stop: &AtomicBool, mut on_msg: impl FnMut(PlayMsg)) -> Result<(), String> {
    let resp = bearer(stream_agent().get(&format!("{HOST}/api/board/game/stream/{id}")), token)
        .call()
        .map_err(error_text)?;
    read_stream_within(resp, stop, Some(IDLE), |v| {
        if let Some(m) = parse_play_msg(&v) {
            on_msg(m);
        }
        true
    })
}

// ---------------------------------------------------------------------------
// Chat
// ---------------------------------------------------------------------------

/// Write in the players' chat.
pub fn send_chat(token: &str, game_id: &str, text: &str) -> Result<(), String> {
    post(token, &format!("/api/board/game/{game_id}/chat"), &[("room", "player"), ("text", text)]).map(|_| ())
}

pub fn parse_chat_history(v: &Value) -> Vec<ChatLine> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|m| ChatLine { room: "player".into(), user: s(m, "user"), text: s(m, "text") })
                .filter(|m| !m.text.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// The players' chat so far (the stream only brings new lines).
pub fn fetch_chat(token: &str, game_id: &str) -> Result<Vec<ChatLine>, String> {
    lichess::get_json(&format!("/api/board/game/{game_id}/chat"), Some(token)).map(|v| parse_chat_history(&v))
}

// ---------------------------------------------------------------------------
// Events (game starts and challenges), allowing the variants the board plays
// ---------------------------------------------------------------------------

/// `lichess::parse_event` only accepts standard real-time games; widen that to what this
/// screen plays (Chess960, custom positions, correspondence) and describe the time better.
pub fn widen_event(v: &Value, ev: Event) -> Event {
    match ev {
        Event::GameStart(mut gs) => {
            let g = v.get("game").cloned().unwrap_or(Value::Null);
            let variant = g.get("variant").map(|x| s(x, "key")).unwrap_or_default();
            let board = g.get("compat").and_then(|c| c.get("board")).and_then(Value::as_bool).unwrap_or(true);
            gs.playable = board && variant_supported(&variant);
            Event::GameStart(gs)
        }
        Event::Challenge(mut c) => {
            let ch = v.get("challenge").cloned().unwrap_or(Value::Null);
            let tc = ch.get("timeControl").cloned().unwrap_or(Value::Null);
            let variant = ch.get("variant").map(|x| s(x, "key")).unwrap_or_default();
            let kind = s(&tc, "type");
            match kind.as_str() {
                "correspondence" => {
                    let d = tc.get("daysPerTurn").and_then(Value::as_u64).unwrap_or(1);
                    c.time = if d == 1 { "1 day per move".into() } else { format!("{d} days per move") };
                }
                "unlimited" => c.time = "Unlimited time".into(),
                _ => {}
            }
            if !variant.is_empty() && variant != "standard" {
                c.speed = format!("{} {}", variant_name(&variant), c.speed);
            }
            c.playable = matches!(kind.as_str(), "clock" | "correspondence" | "unlimited") && variant_supported(&variant);
            Event::Challenge(c)
        }
        other => other,
    }
}

/// Listen for game starts and challenges until `stop` is set. Reconnects after drops.
/// The board streams send a keep-alive about every 7 seconds.
const IDLE: Duration = Duration::from_secs(30);

/// `on_connect` is called each time the connection stands.
pub fn stream_events(
    token: &str,
    me: &str,
    stop: &AtomicBool,
    mut on_connect: impl FnMut(),
    mut on_event: impl FnMut(Result<Event, String>),
) {
    while !stop.load(Ordering::Relaxed) {
        let resp = bearer(stream_agent().get(&format!("{HOST}/api/stream/event")), token).call();
        let result = match resp {
            Ok(r) => {
                on_connect();
                read_stream_within(r, stop, Some(IDLE), |v| {
                    if let Some(e) = lichess::parse_event(&v, me) {
                        on_event(Ok(widen_event(&v, e)));
                    }
                    true
                })
            }
            Err(e) => Err(error_text(e)),
        };
        if let Err(e) = result {
            let fatal = e.contains("expired");
            on_event(Err(e));
            if fatal {
                return;
            }
        }
        for _ in 0..50 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

// ---------------------------------------------------------------------------
// Ongoing games
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Ongoing {
    pub id: String,
    pub opponent: String,
    pub color: Color,
    pub speed: String,
    pub variant: String,
    /// None when not known yet (the game came from the event stream).
    pub my_turn: Option<bool>,
    pub seconds_left: Option<u64>,
    /// Position now (empty when not known).
    pub fen: String,
    pub playable: bool,
}

pub fn parse_playing(v: &Value) -> Vec<Ongoing> {
    let Some(list) = v.get("nowPlaying").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .map(|g| {
            let opp = g.get("opponent").cloned().unwrap_or(Value::Null);
            let opponent = match opp.get("ai").and_then(Value::as_u64) {
                Some(l) => lichess::ai_name(l as u8),
                None => {
                    let n = s(&opp, "username");
                    if n.is_empty() { "Anonymous".into() } else { n }
                }
            };
            let variant = g.get("variant").map(|x| s(x, "key")).unwrap_or_default();
            Ongoing {
                id: s(g, "gameId"),
                opponent,
                color: if s(g, "color") == "black" { Color::Black } else { Color::White },
                speed: s(g, "speed"),
                playable: variant_supported(&variant),
                variant,
                my_turn: g.get("isMyTurn").and_then(Value::as_bool),
                seconds_left: g.get("secondsLeft").and_then(Value::as_u64),
                fen: s(g, "fen"),
            }
        })
        .filter(|g| !g.id.is_empty())
        .collect()
}

/// The user's games in progress, most urgent first.
pub fn playing(token: &str) -> Result<Vec<Ongoing>, String> {
    lichess::get_json("/api/account/playing?nb=50", Some(token)).map(|v| parse_playing(&v))
}

// ---------------------------------------------------------------------------
// Starting games with variants and correspondence time
// ---------------------------------------------------------------------------

/// What kind of game to start.
#[derive(Clone, Debug, PartialEq)]
pub struct NewGame {
    /// Clock: starting time and increment, in seconds.
    pub clock: Option<(u32, u32)>,
    /// Days per move (correspondence), used when `clock` is None.
    pub days: Option<u32>,
    pub rated: bool,
    /// "random", "white" or "black".
    pub color: String,
    /// "standard", "chess960" or "fromPosition".
    pub variant: String,
    /// Start position, for "fromPosition" (and a Chess960 rematch).
    pub fen: Option<String>,
}

/// Lichess's days-per-move choices.
pub const DAYS: [u32; 7] = [1, 2, 3, 5, 7, 10, 14];

impl NewGame {
    fn time_fields(&self, out: &mut Vec<(&'static str, String)>) {
        match (self.clock, self.days) {
            (Some((limit, inc)), _) => {
                out.push(("clock.limit", limit.to_string()));
                out.push(("clock.increment", inc.to_string()));
            }
            (None, Some(d)) => out.push(("days", d.to_string())),
            (None, None) => {}
        }
    }

    fn variant_fields(&self, out: &mut Vec<(&'static str, String)>) {
        out.push(("variant", if self.variant.is_empty() { "standard".into() } else { self.variant.clone() }));
        if let Some(f) = &self.fen {
            out.push(("fen", f.clone()));
        }
    }

    /// Form for POST /api/challenge/ai.
    pub fn ai_form(&self, level: u8) -> Vec<(&'static str, String)> {
        let mut out = vec![("level", level.to_string())];
        self.time_fields(&mut out);
        out.push(("color", self.color.clone()));
        self.variant_fields(&mut out);
        out
    }

    /// Form for POST /api/challenge/{username}.
    pub fn user_form(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        self.time_fields(&mut out);
        out.push(("rated", self.rated.to_string()));
        out.push(("color", self.color.clone()));
        self.variant_fields(&mut out);
        out.push(("keepAliveStream", "true".into()));
        out
    }

    /// Form for POST /api/board/seek (clock in minutes there).
    pub fn seek_form(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        match (self.clock, self.days) {
            (Some((limit, inc)), _) => {
                let minutes = limit as f32 / 60.0;
                out.push(("time", if limit % 60 == 0 { (limit / 60).to_string() } else { minutes.to_string() }));
                out.push(("increment", inc.to_string()));
            }
            (None, Some(d)) => out.push(("days", d.to_string())),
            (None, None) => {}
        }
        out.push(("rated", self.rated.to_string()));
        out.push(("variant", "standard".into()));
        out
    }

    /// Standard chess from the normal start: the basic calls in `lichess.rs` cover it.
    fn plain(&self) -> bool {
        (self.variant.is_empty() || self.variant == "standard") && self.fen.is_none()
    }

    /// Lichess pairs Board API seeks only at Rapid, Classical or correspondence speed.
    pub fn seek_allowed(&self) -> bool {
        match self.clock {
            Some((limit, inc)) => limit + 40 * inc >= 8 * 60,
            None => self.days.is_some(),
        }
    }

    /// "10+5", "3 days per move" or "Unlimited".
    pub fn time_words(&self) -> String {
        match (self.clock, self.days) {
            (Some((l, i)), _) => {
                if l % 60 == 0 { format!("{}+{i}", l / 60) } else { format!("{}+{i}", l as f32 / 60.0) }
            }
            (None, Some(1)) => "1 day per move".into(),
            (None, Some(d)) => format!("{d} days per move"),
            (None, None) => "Unlimited".into(),
        }
    }
}

fn form_refs<'a>(form: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    form.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

/// Start a game against the Lichess computer. Returns the game id.
pub fn challenge_ai(token: &str, level: u8, game: &NewGame) -> Result<String, String> {
    if let (Some((limit, inc)), true) = (game.clock, game.plain()) {
        return lichess::challenge_ai(token, level, limit, inc, &game.color);
    }
    let form = game.ai_form(level);
    let v = post(token, "/api/challenge/ai", &form_refs(&form))?;
    let id = s(&v, "id");
    if id.is_empty() { Err("Lichess did not start the game.".into()) } else { Ok(id) }
}

/// Challenge a player. Keeps the challenge open until it is answered or `stop` is set;
/// `on_id` gets the challenge id as soon as it is known. Returns "accepted", "declined"
/// or "cancelled".
pub fn challenge_user(
    token: &str,
    user: &str,
    game: &NewGame,
    stop: &AtomicBool,
    mut on_id: impl FnMut(String),
) -> Result<String, String> {
    let user = user.trim();
    if user.is_empty() {
        return Err("Type your friend's Lichess username.".into());
    }
    if let (Some((limit, inc)), true) = (game.clock, game.plain()) {
        return lichess::challenge_user(token, user, limit, inc, game.rated, &game.color, stop, on_id);
    }
    let form = game.user_form();
    let resp = bearer(stream_agent().post(&format!("{HOST}/api/challenge/{user}")), token)
        .send_form(&form_refs(&form))
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => format!("No Lichess player called {user}."),
            other => error_text(other),
        })?;
    let mut outcome = "cancelled".to_string();
    let mut id = String::new();
    read_stream(resp, stop, |v| {
        if id.is_empty() {
            let c = v.get("challenge").unwrap_or(&v);
            let found = s(c, "id");
            if !found.is_empty() {
                id = found.clone();
                on_id(found);
            }
        }
        if let Some(done) = v.get("done").and_then(Value::as_str) {
            outcome = done.to_string();
            return false;
        }
        true
    })?;
    if stop.load(Ordering::Relaxed) && !id.is_empty() {
        let _ = post(token, &format!("/api/challenge/{id}/cancel"), &[]);
    }
    Ok(outcome)
}

/// Look for a random opponent. A real-time seek blocks until someone accepts or `stop` is
/// set (Ok(None)); a correspondence seek is posted and returns its id at once.
pub fn seek(token: &str, game: &NewGame, stop: &AtomicBool) -> Result<Option<String>, String> {
    if let Some((limit, inc)) = game.clock.filter(|(l, _)| l % 60 == 0) {
        return lichess::seek(token, limit / 60, inc, game.rated, stop).map(|_| None);
    }
    let form = game.seek_form();
    if game.clock.is_none() {
        let v = post(token, "/api/board/seek", &form_refs(&form))?;
        let id = s(&v, "id");
        return Ok(Some(id));
    }
    let resp = bearer(stream_agent().post(&format!("{HOST}/api/board/seek")), token)
        .send_form(&form_refs(&form))
        .map_err(error_text)?;
    read_stream(resp, stop, |_| true).map(|_| None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    // Example answers from the Lichess API spec (doc/specs/examples).
    const GAME_FULL: &str = r#"{
        "id": "umaa1cYl",
        "variant": { "key": "standard", "name": "Standard", "short": "Std" },
        "speed": "blitz", "perf": { "name": "Blitz" }, "rated": false, "createdAt": 1796185037532,
        "white": { "id": "kenneth", "name": "Kenneth", "title": null, "rating": 716 },
        "black": { "id": "salma", "name": "Salma", "title": null, "rating": 752, "provisional": true },
        "initialFen": "startpos", "clock": { "initial": 300000, "increment": 0 }, "type": "gameFull",
        "state": { "type": "gameState", "moves": "", "wtime": 300000, "btime": 300000, "winc": 0, "binc": 0, "status": "started" }
    }"#;

    #[test]
    fn parses_game_full_with_extras() {
        let Some(PlayMsg::Full(full, extra, st)) = parse_play_msg(&json(GAME_FULL)) else { panic!() };
        assert_eq!(full.id, "umaa1cYl");
        assert_eq!(full.white.name, "Kenneth");
        assert_eq!(extra.variant, "standard");
        assert_eq!(extra.initial_fen, None);
        assert_eq!(extra.tournament_id, None);
        assert_eq!(extra.days, None);
        assert_eq!(st, StateExtra::default());

        // A Chess960 arena game with a custom start.
        let mut v = json(GAME_FULL);
        v["variant"]["key"] = "chess960".into();
        v["initialFen"] = "bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w KQkq - 0 1".into();
        v["tournamentId"] = "x9ab12cd".into();
        let Some(PlayMsg::Full(_, extra, _)) = parse_play_msg(&v) else { panic!() };
        assert_eq!(extra.variant, "chess960");
        assert!(extra.initial_fen.as_deref().unwrap().starts_with("bqnbrkrn"));
        assert_eq!(extra.tournament_id.as_deref(), Some("x9ab12cd"));

        // Correspondence.
        let mut v = json(GAME_FULL);
        v.as_object_mut().unwrap().remove("clock");
        v["daysPerTurn"] = 3.into();
        let Some(PlayMsg::Full(full, extra, _)) = parse_play_msg(&v) else { panic!() };
        assert_eq!(full.clock, None);
        assert_eq!(extra.days, Some(3));
    }

    #[test]
    fn parses_state_takeback_chat_and_gone() {
        let v = json(r#"{ "type": "gameState", "moves": "e2e4", "wtime": 300000, "btime": 300000, "winc": 0, "binc": 0, "status": "started" }"#);
        let Some(PlayMsg::State(st, ex)) = parse_play_msg(&v) else { panic!() };
        assert_eq!(st.moves, "e2e4");
        assert_eq!(ex.takeback(), None);
        let v = json(r#"{ "type": "gameState", "moves": "e2e4 e7e5", "wtime": 1, "btime": 1, "winc": 0, "binc": 0, "status": "started", "btakeback": true, "wdraw": true }"#);
        let Some(PlayMsg::State(st, ex)) = parse_play_msg(&v) else { panic!() };
        assert!(st.wdraw);
        assert_eq!(ex.takeback(), Some(Color::Black));

        let v = json(r#"{ "type": "chatLine", "room": "player", "username": "Kenneth", "text": "Good luck" }"#);
        let Some(PlayMsg::Chat(c)) = parse_play_msg(&v) else { panic!() };
        assert_eq!((c.room.as_str(), c.user.as_str(), c.text.as_str()), ("player", "Kenneth", "Good luck"));
        assert!(!c.from_lichess());

        let v = json(r#"{ "type": "opponentGone", "gone": true, "claimWinInSeconds": 50 }"#);
        assert!(matches!(parse_play_msg(&v), Some(PlayMsg::OpponentGone(Some(50)))));
        assert!(parse_play_msg(&json(r#"{"type":"other"}"#)).is_none());
    }

    #[test]
    fn parses_chat_history() {
        let v = json(r#"[{ "text": "Good luck", "user": "kenneth" }, { "text": "", "user": "x" }]"#);
        let lines = parse_chat_history(&v);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].user, "kenneth");
        assert_eq!(lines[0].room, "player");
    }

    #[test]
    fn parses_ongoing_games() {
        let user = json(r#"{ "nbMyTurn": 0, "nowPlaying": [ { "color": "black",
            "fen": "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2", "fullId": "8NaxZT0YAMgv",
            "gameId": "8NaxZT0Y", "hasMoved": true, "isMyTurn": false, "lastMove": "e7e5",
            "opponent": { "id": "mary", "rating": 1007, "username": "Mary" }, "perf": "blitz", "rated": false,
            "rating": 1700, "secondsLeft": 300, "source": "friend", "speed": "blitz",
            "status": { "id": 20, "name": "started" }, "variant": { "key": "standard", "name": "Standard" } } ] }"#);
        let g = &parse_playing(&user)[0];
        assert_eq!(g.id, "8NaxZT0Y");
        assert_eq!(g.opponent, "Mary");
        assert_eq!(g.color, Color::Black);
        assert_eq!(g.my_turn, Some(false));
        assert_eq!(g.seconds_left, Some(300));
        assert!(g.playable);

        let ai = json(r#"{ "nbMyTurn": 1, "nowPlaying": [ { "color": "white",
            "fen": "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1", "fullId": "Qw8FX7qveVKJ",
            "gameId": "Qw8FX7qv", "hasMoved": true, "isMyTurn": true, "lastMove": "e2e4",
            "opponent": { "ai": 1, "id": null, "username": "Stockfish level 1" }, "perf": "blitz",
            "rated": false, "rating": 1700, "secondsLeft": 300, "source": "ai", "speed": "correspondence",
            "status": { "id": 20, "name": "started" }, "variant": { "key": "atomic", "name": "Atomic" } } ] }"#);
        let g = &parse_playing(&ai)[0];
        assert_eq!(g.opponent, lichess::ai_name(1));
        assert_eq!(g.my_turn, Some(true));
        assert!(!g.playable, "atomic needs a board this app does not have");
        assert!(parse_playing(&json("{}")).is_empty());
    }

    #[test]
    fn widens_events_to_chess960_and_correspondence() {
        let v = json(r#"{"type":"gameStart","game":{"gameId":"abc","color":"white","speed":"correspondence",
            "variant":{"key":"chess960"},"opponent":{"username":"Mary"},"compat":{"board":true}}}"#);
        let ev = lichess::parse_event(&v, "me").unwrap();
        let Event::GameStart(gs) = widen_event(&v, ev) else { panic!() };
        assert!(gs.playable);

        let v = json(r#"{"type":"challenge","challenge":{"id":"c1","direction":"in","rated":false,
            "speed":"correspondence","variant":{"key":"chess960"},"challenger":{"name":"Mary","rating":1500},
            "timeControl":{"type":"correspondence","daysPerTurn":3}}}"#);
        let ev = lichess::parse_event(&v, "me").unwrap();
        let Event::Challenge(c) = widen_event(&v, ev) else { panic!() };
        assert!(c.playable);
        assert_eq!(c.time, "3 days per move");
        assert_eq!(c.speed, "Chess960 correspondence");

        let v = json(r#"{"type":"challenge","challenge":{"id":"c2","direction":"in","speed":"blitz",
            "variant":{"key":"crazyhouse"},"challenger":{"name":"Mary"},"timeControl":{"type":"clock","show":"3+2"}}}"#);
        let ev = lichess::parse_event(&v, "me").unwrap();
        let Event::Challenge(c) = widen_event(&v, ev) else { panic!() };
        assert!(!c.playable);
    }

    #[test]
    fn builds_forms() {
        let g = NewGame {
            clock: Some((600, 5)),
            days: None,
            rated: false,
            color: "white".into(),
            variant: "chess960".into(),
            fen: None,
        };
        let f = g.ai_form(3);
        assert!(f.contains(&("level", "3".into())));
        assert!(f.contains(&("clock.limit", "600".into())));
        assert!(f.contains(&("variant", "chess960".into())));
        assert!(!f.iter().any(|(k, _)| *k == "days"));
        assert!(g.user_form().contains(&("keepAliveStream", "true".into())));
        assert!(g.seek_form().contains(&("time", "10".into())));
        assert!(g.seek_allowed());
        assert_eq!(g.time_words(), "10+5");

        let c = NewGame { clock: None, days: Some(3), ..g.clone() };
        let f = c.user_form();
        assert!(f.contains(&("days", "3".into())));
        assert!(!f.iter().any(|(k, _)| k.starts_with("clock")));
        assert!(c.seek_form().contains(&("days", "3".into())));
        assert!(c.seek_allowed());
        assert_eq!(c.time_words(), "3 days per move");

        let blitz = NewGame { clock: Some((180, 2)), ..g };
        assert!(!blitz.seek_allowed());
    }
}
