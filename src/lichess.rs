//! Everything that talks to lichess.org: game download, sign-in, live play (Board API) and puzzles.
//!
//! Lichess rules for apps like this one: no engine help during a game, random opponents
//! only at Rapid or Classical speed, Blitz only against the computer or a friend.

use crate::games::{self, Source};
use serde::Deserialize;
use serde_json::Value;
use shakmaty::Color;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) const HOST: &str = "https://lichess.org";
const UA: &str = concat!("ChessReview/", env!("CARGO_PKG_VERSION"), " (personal desktop chess app)");
const CLIENT_ID: &str = "chess-review-desktop";
/// `puzzle:write` lets solved puzzles count toward the puzzle rating.
/// The rest unlock studies, following, messages, teams and tournaments.
pub const SCOPES: &str = "board:play challenge:read challenge:write puzzle:read puzzle:write study:read study:write follow:read follow:write msg:write team:read team:write tournament:write preference:read";

// ---------------------------------------------------------------------------
// HTTP helpers
// ---------------------------------------------------------------------------

pub(crate) fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::AgentBuilder::new()
            .user_agent(UA)
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(30))
            .build()
    })
}

/// Streams wake up every few seconds so a stop request is noticed quickly.
/// (Lichess sends a keep-alive line at least every 7 seconds.)
pub(crate) fn stream_agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::AgentBuilder::new()
            .user_agent(UA)
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(3))
            .build()
    })
}

pub(crate) fn bearer(req: ureq::Request, token: &str) -> ureq::Request {
    req.set("Authorization", &format!("Bearer {token}"))
}

pub(crate) fn error_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let body: Option<Value> = resp.into_json().ok();
            let msg = body.as_ref().and_then(|b| {
                b.get("error")
                    .and_then(|v| {
                        v.as_str().map(str::to_string).or_else(|| {
                            // Field errors come as {"error": {"field": ["message"]}}.
                            v.as_object().and_then(|o| {
                                o.values().next().and_then(|m| {
                                    m.as_array()
                                        .and_then(|a| a.first())
                                        .and_then(|x| x.as_str())
                                        .map(str::to_string)
                                })
                            })
                        })
                    })
            });
            match code {
                401 => "Your Lichess sign-in has expired. Sign in again.".into(),
                429 => "Lichess asks us to slow down. Wait one minute, then try again.".into(),
                _ => match msg {
                    Some(m) => format!("Lichess: {m}"),
                    None => format!("Lichess answered with error {code}."),
                },
            }
        }
        other => format!("Could not reach Lichess: {other}"),
    }
}

/// POST a form, return the JSON answer (or null when there is none).
pub(crate) fn post(token: &str, path: &str, form: &[(&str, &str)]) -> Result<Value, String> {
    let req = bearer(agent().post(&format!("{HOST}{path}")), token);
    let resp = req.send_form(form).map_err(error_text)?;
    Ok(resp.into_json().unwrap_or(Value::Null))
}

/// Read a newline-delimited JSON stream until it ends, `stop` is set, or `on_line` returns false.
pub(crate) fn read_stream(
    resp: ureq::Response,
    stop: &AtomicBool,
    on_line: impl FnMut(Value) -> bool,
) -> Result<(), String> {
    read_stream_within(resp, stop, None, on_line)
}

/// Like `read_stream`, for streams that send keep-alive lines: after `idle` without a byte
/// the connection counts as lost (a sleeping Mac or a changed network leaves no error).
pub(crate) fn read_stream_within(
    resp: ureq::Response,
    stop: &AtomicBool,
    idle: Option<Duration>,
    mut on_line: impl FnMut(Value) -> bool,
) -> Result<(), String> {
    let mut reader = BufReader::new(resp.into_reader());
    let mut buf = Vec::new();
    let mut heard = std::time::Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => return Ok(()),
            Ok(_) => {
                heard = std::time::Instant::now();
                if buf.ends_with(b"\n") {
                    let line = String::from_utf8_lossy(&buf).trim().to_string();
                    buf.clear();
                    if line.is_empty() {
                        continue; // keep-alive
                    }
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        if !on_line(v) {
                            return Ok(());
                        }
                    }
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                if idle.is_some_and(|d| heard.elapsed() > d) {
                    return Err("Lost the connection to Lichess.".into());
                }
            }
            Err(e) => return Err(format!("Lost the connection to Lichess: {e}")),
        }
    }
}

/// GET a JSON answer from Lichess; `token` adds the sign-in when there is one.
pub(crate) fn get_json(path: &str, token: Option<&str>) -> Result<Value, String> {
    let mut req = agent().get(&format!("{HOST}{path}")).set("Accept", "application/json");
    if let Some(t) = token {
        req = bearer(req, t);
    }
    req.call().map_err(error_text)?.into_json().map_err(|e| e.to_string())
}

/// GET a newline-delimited JSON answer (a finite list) and collect up to `max` lines.
pub(crate) fn get_ndjson(path: &str, token: Option<&str>, max: usize) -> Result<Vec<Value>, String> {
    let mut req = agent().get(&format!("{HOST}{path}")).set("Accept", "application/x-ndjson");
    if let Some(t) = token {
        req = bearer(req, t);
    }
    let resp = req.call().map_err(error_text)?;
    let mut out = Vec::new();
    for line in BufReader::new(resp.into_reader()).lines() {
        let line = line.map_err(|e| format!("Lost the connection to Lichess: {e}"))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            out.push(v);
            if out.len() >= max {
                break;
            }
        }
    }
    Ok(out)
}

/// GET plain text (PGN and the like).
pub(crate) fn get_text(path: &str, token: Option<&str>) -> Result<String, String> {
    let mut req = agent().get(&format!("{HOST}{path}"));
    if let Some(t) = token {
        req = bearer(req, t);
    }
    req.call().map_err(error_text)?.into_string().map_err(|e| e.to_string())
}

/// Open a long-lived newline-delimited JSON stream and hand each line to `on_line`
/// until it ends, `stop` is set, or `on_line` returns false.
pub(crate) fn stream_json(
    path: &str,
    token: Option<&str>,
    stop: &AtomicBool,
    on_line: impl FnMut(Value) -> bool,
) -> Result<(), String> {
    let mut req = stream_agent().get(&format!("{HOST}{path}")).set("Accept", "application/x-ndjson");
    if let Some(t) = token {
        req = bearer(req, t);
    }
    read_stream(req.call().map_err(error_text)?, stop, on_line)
}

pub(crate) fn s(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn color_of(v: &Value) -> Option<Color> {
    match v.as_str()? {
        "white" => Some(Color::White),
        "black" => Some(Color::Black),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Game download (no sign-in needed)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct LiUser {
    name: String,
}

#[derive(Deserialize)]
struct LiPlayer {
    user: Option<LiUser>,
    #[serde(default)]
    rating: u32,
    #[serde(rename = "aiLevel")]
    ai_level: Option<u8>,
}

#[derive(Deserialize)]
struct LiPlayers {
    white: LiPlayer,
    black: LiPlayer,
}

#[derive(Deserialize)]
struct LiGame {
    id: String,
    variant: String,
    #[serde(default)]
    speed: String,
    #[serde(rename = "lastMoveAt", default)]
    last_move_at: i64,
    status: String,
    players: LiPlayers,
    winner: Option<String>,
    #[serde(default)]
    pgn: String,
    #[serde(default)]
    moves: String,
}

pub fn ai_name(level: u8) -> String {
    format!("Lichess AI level {level}")
}

fn player_of(p: LiPlayer) -> games::Player {
    let username = match (p.user, p.ai_level) {
        (Some(u), _) => u.name,
        (None, Some(l)) => ai_name(l),
        _ => "Anonymous".into(),
    };
    games::Player { username, rating: p.rating }
}

/// Lichess game status in plain words.
pub fn status_words(status: &str) -> &'static str {
    match status {
        "mate" => "checkmate",
        "resign" => "resignation",
        "outoftime" => "time",
        "timeout" => "abandonment",
        "draw" => "agreement",
        "stalemate" => "stalemate",
        "insufficientMaterialClaim" => "insufficient material",
        "aborted" => "abort",
        "cheat" => "fair-play ruling",
        "noStart" => "no start",
        _ => "game end",
    }
}

fn into_game(g: LiGame) -> Option<games::Game> {
    let finished = !matches!(g.status.as_str(), "created" | "started" | "aborted" | "noStart");
    if g.variant != "standard" || !finished || g.moves.is_empty() || g.pgn.is_empty() {
        return None;
    }
    Some(games::Game {
        source: Source::Lichess,
        id: format!("lichess{}", g.id),
        end_time: g.last_move_at / 1000,
        time_class: g.speed,
        winner: g.winner.as_deref().and_then(|w| color_of(&Value::String(w.into()))),
        end_reason: status_words(&g.status).to_string(),
        white: player_of(g.players.white),
        black: player_of(g.players.black),
        pgn: g.pgn,
    })
}

/// Parse the NDJSON game export.
pub fn parse_games(body: &str) -> Vec<games::Game> {
    body.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<LiGame>(l).ok())
        .filter_map(into_game)
        .collect()
}

/// The user's most recent finished standard games, newest first.
pub fn fetch_recent_games(
    username: &str,
    max_games: usize,
    token: Option<&str>,
) -> Result<Vec<games::Game>, String> {
    let user = username.trim();
    if user.is_empty() {
        return Err("Type your Lichess username first.".into());
    }
    // Ask for a few extra: aborted games and variants are skipped.
    let url = format!(
        "{HOST}/api/games/user/{user}?max={}&pgnInJson=true&clocks=true&finished=true",
        max_games + 20
    );
    let mut req = agent().get(&url).set("Accept", "application/x-ndjson");
    if let Some(t) = token {
        req = bearer(req, t);
    }
    let resp = req.call().map_err(|e| match e {
        // Signed out, Lichess answers 404 for every name.
        ureq::Error::Status(404, _) if token.is_none() => {
            "Lichess only sends games to signed-in apps. Sign in to Lichess, then try again.".to_string()
        }
        ureq::Error::Status(404, _) => "No Lichess player with that username.".to_string(),
        other => error_text(other),
    })?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    let mut games = parse_games(&body);
    games.truncate(max_games);
    if games.is_empty() {
        return Err("No finished standard games found for this Lichess account yet.".into());
    }
    Ok(games)
}

// ---------------------------------------------------------------------------
// Sign-in: OAuth with PKCE, no app registration needed
// ---------------------------------------------------------------------------

fn random_token(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| format!("Could not create a sign-in code: {e}"))?;
    Ok(b64url(&buf))
}

fn b64url(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// BASE64URL(SHA256(verifier)), as PKCE's S256 method requires.
pub fn pkce_challenge(verifier: &str) -> String {
    use sha2::{Digest, Sha256};
    b64url(&Sha256::digest(verifier.as_bytes()))
}

pub(crate) fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Query parameter from a request target like "/?code=abc&state=xyz".
fn query_param(target: &str, key: &str) -> Option<String> {
    let q = target.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

pub struct Account {
    pub token: String,
    pub username: String,
}

fn reply(stream: &mut TcpStream, status: &str, text: &str) {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Chess Review</title>\
         <body style=\"font:18px -apple-system,sans-serif;background:#0f1a2c;color:#f3eee2;\
         display:flex;align-items:center;justify-content:center;height:90vh\"><p>{text}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// Wait for the browser to come back with the sign-in result. Returns the authorization code.
fn wait_for_code(listener: &TcpListener, state: &str, cancel: &AtomicBool) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if Instant::now() > deadline {
            return Err("Sign-in took too long. Try again.".into());
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut first = String::new();
        if BufReader::new(&stream).read_line(&mut first).is_err() {
            continue;
        }
        // "GET /?code=...&state=... HTTP/1.1"
        let target = first.split_whitespace().nth(1).unwrap_or("").to_string();
        if !target.starts_with("/?") {
            reply(&mut stream, "404 Not Found", "Not found.");
            continue;
        }
        if query_param(&target, "state").as_deref() != Some(state) {
            reply(&mut stream, "400 Bad Request", "This sign-in link is out of date. Start again from the app.");
            continue;
        }
        if let Some(err) = query_param(&target, "error") {
            reply(&mut stream, "200 OK", "Sign-in cancelled. You can close this tab.");
            return Err(if err == "access_denied" {
                "Sign-in was cancelled on Lichess.".into()
            } else {
                format!("Lichess refused the sign-in: {err}")
            });
        }
        match query_param(&target, "code") {
            Some(code) => {
                reply(&mut stream, "200 OK", "Signed in. You can close this tab and go back to Chess Review.");
                return Ok(code);
            }
            None => reply(&mut stream, "400 Bad Request", "No sign-in code received."),
        }
    }
}

/// Open the Lichess sign-in page in the browser and wait for the result.
/// `user` tells Lichess which account should sign in.
pub fn sign_in(cancel: &AtomicBool, user: Option<&str>) -> Result<Account, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/");
    let verifier = random_token(48)?;
    let state = random_token(16)?;
    let mut url = format!(
        "{HOST}/oauth?response_type=code&client_id={}&redirect_uri={}&code_challenge_method=S256&code_challenge={}&scope={}&state={}",
        percent_encode(CLIENT_ID),
        percent_encode(&redirect),
        pkce_challenge(&verifier),
        percent_encode(SCOPES),
        state
    );
    if let Some(user) = user {
        url.push_str(&format!("&username={}", percent_encode(user)));
    }
    std::process::Command::new("open")
        .arg(&url)
        .status()
        .map_err(|e| format!("Could not open the browser: {e}"))?;

    let code = wait_for_code(&listener, &state, cancel)?;

    #[derive(Deserialize)]
    struct TokenResp {
        access_token: String,
    }
    let tok: TokenResp = agent()
        .post(&format!("{HOST}/api/token"))
        .send_form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("code_verifier", &verifier),
            ("redirect_uri", &redirect),
            ("client_id", CLIENT_ID),
        ])
        .map_err(error_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    let username = account_name(&tok.access_token)?;
    Ok(Account { token: tok.access_token, username })
}

/// The username the token belongs to.
pub fn account_name(token: &str) -> Result<String, String> {
    let v: Value = bearer(agent().get(&format!("{HOST}/api/account")), token)
        .call()
        .map_err(error_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    let name = s(&v, "username");
    if name.is_empty() { Err("Lichess did not say who is signed in.".into()) } else { Ok(name) }
}

/// Revoke the token on Lichess.
pub fn sign_out(token: &str) {
    let _ = bearer(agent().delete(&format!("{HOST}/api/token")), token).call();
}

// ---------------------------------------------------------------------------
// Live play: events
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct GameStart {
    pub id: String,
    pub opponent: String,
    pub color: Color,
    pub speed: String,
    /// Standard chess that the Board API may play.
    pub playable: bool,
    /// Where the game comes from: "arena", "swiss", "friend", "ai", "lobby"...
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct Challenge {
    pub id: String,
    pub from: String,
    pub rating: u32,
    pub incoming: bool,
    pub rated: bool,
    pub speed: String,
    /// "10+5"
    pub time: String,
    /// Standard chess with a real-time clock.
    pub playable: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    GameStart(GameStart),
    GameFinish(String),
    Challenge(Challenge),
    /// Cancelled or declined. `declined_by_them` is set when our own challenge was declined.
    ChallengeGone { id: String, declined_by_them: bool, reason: String },
}

pub fn parse_event(v: &Value, me: &str) -> Option<Event> {
    match v.get("type")?.as_str()? {
        "gameStart" => {
            let g = v.get("game")?;
            let id = s(g, "gameId");
            let id = if id.is_empty() { s(g, "id") } else { id };
            let opp = g.get("opponent").cloned().unwrap_or(Value::Null);
            let opponent = match opp.get("ai").and_then(Value::as_u64) {
                Some(l) => ai_name(l as u8),
                None => s(&opp, "username"),
            };
            let variant = g.get("variant").map(|v| s(v, "key")).unwrap_or_default();
            let board = g
                .get("compat")
                .and_then(|c| c.get("board"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            Some(Event::GameStart(GameStart {
                id,
                opponent,
                color: color_of(g.get("color")?).unwrap_or(Color::White),
                speed: s(g, "speed"),
                source: s(g, "source"),
                playable: board && (variant.is_empty() || variant == "standard"),
            }))
        }
        "gameFinish" => {
            let g = v.get("game")?;
            let id = s(g, "gameId");
            Some(Event::GameFinish(if id.is_empty() { s(g, "id") } else { id }))
        }
        "challenge" => {
            let c = v.get("challenge")?;
            let challenger = c.get("challenger").cloned().unwrap_or(Value::Null);
            let dest = c.get("destUser").cloned().unwrap_or(Value::Null);
            let incoming = match c.get("direction").and_then(Value::as_str) {
                Some(d) => d == "in",
                None => s(&dest, "id").eq_ignore_ascii_case(me) || s(&dest, "name").eq_ignore_ascii_case(me),
            };
            let tc = c.get("timeControl").cloned().unwrap_or(Value::Null);
            let variant = c.get("variant").map(|v| s(v, "key")).unwrap_or_default();
            Some(Event::Challenge(Challenge {
                id: s(c, "id"),
                from: s(&challenger, "name"),
                rating: challenger.get("rating").and_then(Value::as_u64).unwrap_or(0) as u32,
                incoming,
                rated: c.get("rated").and_then(Value::as_bool).unwrap_or(false),
                speed: s(c, "speed"),
                time: s(&tc, "show"),
                playable: s(&tc, "type") == "clock" && variant == "standard",
            }))
        }
        t @ ("challengeCanceled" | "challengeDeclined") => {
            let c = v.get("challenge")?;
            Some(Event::ChallengeGone {
                id: s(c, "id"),
                declined_by_them: t == "challengeDeclined",
                reason: s(c, "declineReason"),
            })
        }
        _ => None,
    }
}

/// Listen for game starts and challenges until `stop` is set. Reconnects after drops.
#[allow(dead_code)]
pub fn stream_events(token: &str, me: &str, stop: &AtomicBool, mut on_event: impl FnMut(Result<Event, String>)) {
    while !stop.load(Ordering::Relaxed) {
        let resp = bearer(stream_agent().get(&format!("{HOST}/api/stream/event")), token).call();
        let result = match resp {
            Ok(r) => read_stream(r, stop, |v| {
                if let Some(e) = parse_event(&v, me) {
                    on_event(Ok(e));
                }
                true
            }),
            Err(e) => Err(error_text(e)),
        };
        if let Err(e) = result {
            let fatal = e.contains("expired");
            on_event(Err(e));
            if fatal {
                return;
            }
        }
        // Wait before reconnecting (longer if Lichess may be rate limiting).
        for _ in 0..50 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

// ---------------------------------------------------------------------------
// Live play: starting games
// ---------------------------------------------------------------------------

/// Look for a random opponent. Blocks until someone accepts (Ok) or `stop` is set (closing
/// the connection cancels the seek on Lichess).
pub fn seek(token: &str, minutes: u32, increment: u32, rated: bool, stop: &AtomicBool) -> Result<(), String> {
    let resp = bearer(stream_agent().post(&format!("{HOST}/api/board/seek")), token)
        .send_form(&[
            ("time", &minutes.to_string()),
            ("increment", &increment.to_string()),
            ("rated", if rated { "true" } else { "false" }),
            ("variant", "standard"),
        ])
        .map_err(error_text)?;
    read_stream(resp, stop, |_| true)
}

/// Start a game against the Lichess computer. Returns the game id.
pub fn challenge_ai(token: &str, level: u8, limit_s: u32, increment: u32, color: &str) -> Result<String, String> {
    let v = post(
        token,
        "/api/challenge/ai",
        &[
            ("level", &level.to_string()),
            ("clock.limit", &limit_s.to_string()),
            ("clock.increment", &increment.to_string()),
            ("color", color),
            ("variant", "standard"),
        ],
    )?;
    let id = s(&v, "id");
    if id.is_empty() { Err("Lichess did not start the game.".into()) } else { Ok(id) }
}

/// Challenge a player by username. Keeps the challenge open until it is answered or `stop`
/// is set. Calls `on_id` with the challenge id as soon as it is known.
/// Returns "accepted", "declined" or "cancelled".
pub fn challenge_user(
    token: &str,
    user: &str,
    limit_s: u32,
    increment: u32,
    rated: bool,
    color: &str,
    stop: &AtomicBool,
    mut on_id: impl FnMut(String),
) -> Result<String, String> {
    let user = user.trim();
    if user.is_empty() {
        return Err("Type your friend's Lichess username.".into());
    }
    let resp = bearer(stream_agent().post(&format!("{HOST}/api/challenge/{user}")), token)
        .send_form(&[
            ("clock.limit", &limit_s.to_string()),
            ("clock.increment", &increment.to_string()),
            ("rated", if rated { "true" } else { "false" }),
            ("color", color),
            ("variant", "standard"),
            ("keepAliveStream", "true"),
        ])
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

/// "accept", "decline" or "cancel" a challenge.
pub fn challenge_action(token: &str, id: &str, action: &str) -> Result<(), String> {
    post(token, &format!("/api/challenge/{id}/{action}"), &[]).map(|_| ())
}

// ---------------------------------------------------------------------------
// Live play: one game
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Side {
    pub name: String,
    pub rating: u32,
    pub ai_level: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct GameState {
    /// UCI moves separated by spaces.
    pub moves: String,
    pub wtime_ms: u64,
    pub btime_ms: u64,
    pub status: String,
    pub winner: Option<Color>,
    pub wdraw: bool,
    pub bdraw: bool,
}

#[derive(Clone, Debug)]
pub struct GameFull {
    pub id: String,
    pub white: Side,
    pub black: Side,
    pub rated: bool,
    pub speed: String,
    /// Starting time and increment, in milliseconds.
    pub clock: Option<(u64, u64)>,
    pub standard_start: bool,
    pub state: GameState,
}

#[derive(Clone, Debug)]
pub enum GameMsg {
    Full(GameFull),
    State(GameState),
    /// The opponent left (`Some(seconds until a win can be claimed)`) or came back (`None`).
    OpponentGone(Option<u64>),
}

fn parse_side(v: &Value) -> Side {
    match v.get("aiLevel").and_then(Value::as_u64) {
        Some(l) => Side { name: ai_name(l as u8), rating: 0, ai_level: Some(l as u8) },
        None => Side {
            name: {
                let n = s(v, "name");
                if n.is_empty() { "Anonymous".into() } else { n }
            },
            rating: v.get("rating").and_then(Value::as_u64).unwrap_or(0) as u32,
            ai_level: None,
        },
    }
}

fn parse_state(v: &Value) -> GameState {
    let ms = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    GameState {
        moves: s(v, "moves"),
        wtime_ms: ms("wtime"),
        btime_ms: ms("btime"),
        status: s(v, "status"),
        winner: v.get("winner").and_then(color_of),
        wdraw: flag("wdraw"),
        bdraw: flag("bdraw"),
    }
}

pub fn parse_game_msg(v: &Value) -> Option<GameMsg> {
    match v.get("type")?.as_str()? {
        "gameFull" => {
            let clock = v.get("clock").and_then(|c| {
                Some((c.get("initial")?.as_u64()?, c.get("increment")?.as_u64()?))
            });
            let fen = s(v, "initialFen");
            Some(GameMsg::Full(GameFull {
                id: s(v, "id"),
                white: parse_side(v.get("white")?),
                black: parse_side(v.get("black")?),
                rated: v.get("rated").and_then(Value::as_bool).unwrap_or(false),
                speed: s(v, "speed"),
                clock,
                standard_start: fen.is_empty() || fen == "startpos",
                state: parse_state(v.get("state")?),
            }))
        }
        "gameState" => Some(GameMsg::State(parse_state(v))),
        "opponentGone" => {
            let gone = v.get("gone").and_then(Value::as_bool).unwrap_or(false);
            Some(GameMsg::OpponentGone(
                gone.then(|| v.get("claimWinInSeconds").and_then(Value::as_u64).unwrap_or(0)),
            ))
        }
        _ => None,
    }
}

/// Follow one game until it ends or `stop` is set.
#[allow(dead_code)]
pub fn stream_game(token: &str, id: &str, stop: &AtomicBool, mut on_msg: impl FnMut(GameMsg)) -> Result<(), String> {
    let resp = bearer(stream_agent().get(&format!("{HOST}/api/board/game/stream/{id}")), token)
        .call()
        .map_err(error_text)?;
    read_stream(resp, stop, |v| {
        if let Some(m) = parse_game_msg(&v) {
            on_msg(m);
        }
        true
    })
}

/// A board action: "move/e2e4", "resign", "abort", "draw/yes", "draw/no", "claim-victory".
pub fn board_action(token: &str, game_id: &str, action: &str) -> Result<(), String> {
    post(token, &format!("/api/board/game/{game_id}/{action}"), &[]).map(|_| ())
}

// ---------------------------------------------------------------------------
// Puzzles
// ---------------------------------------------------------------------------

/// One Lichess puzzle. See `crate::puzzle` for playing it.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Puzzle {
    pub id: String,
    pub rating: u32,
    /// How many times it was played on Lichess.
    pub plays: u32,
    pub themes: Vec<String>,
    /// UCI moves; the first is the player's, then they alternate.
    pub solution: Vec<String>,
    /// Zero-based index (in `pgn`) of the opponent's last move before the puzzle starts.
    /// The PGN has `initial_ply + 1` moves and ends with that move.
    pub initial_ply: usize,
    /// SAN moves of the source game separated by spaces, up to the puzzle start.
    pub pgn: String,
    pub game_id: String,
    /// Puzzle start position (after the opponent's last move), when Lichess sends it.
    pub fen: Option<String>,
    /// The opponent's last move in UCI, when Lichess sends it.
    pub last_move: Option<String>,
}

#[derive(Deserialize)]
struct LiPuzzleGame {
    id: String,
    #[serde(default)]
    pgn: String,
}

#[derive(Deserialize)]
struct LiPuzzleInfo {
    id: String,
    #[serde(default)]
    rating: u32,
    #[serde(default)]
    plays: u32,
    #[serde(default)]
    themes: Vec<String>,
    solution: Vec<String>,
    #[serde(rename = "initialPly")]
    initial_ply: usize,
    fen: Option<String>,
    #[serde(rename = "lastMove")]
    last_move: Option<String>,
}

#[derive(Deserialize)]
struct LiPuzzle {
    game: LiPuzzleGame,
    puzzle: LiPuzzleInfo,
}

/// Parse a puzzle answer (`/api/puzzle/next`, `/daily` or `/{id}`).
pub fn parse_puzzle(body: &str) -> Result<Puzzle, String> {
    let p: LiPuzzle =
        serde_json::from_str(body).map_err(|e| format!("Lichess sent a puzzle this app cannot read: {e}"))?;
    if p.puzzle.solution.is_empty() || p.game.pgn.trim().is_empty() {
        return Err("Lichess sent an incomplete puzzle.".into());
    }
    Ok(Puzzle {
        id: p.puzzle.id,
        rating: p.puzzle.rating,
        plays: p.puzzle.plays,
        themes: p.puzzle.themes,
        solution: p.puzzle.solution,
        initial_ply: p.puzzle.initial_ply,
        pgn: p.game.pgn,
        game_id: p.game.id,
        fen: p.puzzle.fen.filter(|f| !f.is_empty()),
        last_move: p.puzzle.last_move.filter(|m| !m.is_empty()),
    })
}

fn get_puzzle(path: &str, token: Option<&str>) -> Result<Puzzle, String> {
    let mut req = agent().get(&format!("{HOST}{path}")).set("Accept", "application/json");
    if let Some(t) = token {
        req = bearer(req, t);
    }
    let body = req
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "Lichess has no puzzle like that right now.".to_string(),
            other => error_text(other),
        })?
        .into_string()
        .map_err(|e| e.to_string())?;
    parse_puzzle(&body)
}

/// The next puzzle. `angle` is a theme such as "mateIn2" or "fork" (None = mixed);
/// `difficulty` is "easiest", "easier", "normal", "harder" or "hardest". With a token,
/// Lichess picks puzzles near the user's puzzle rating and skips ones already played.
pub fn next_puzzle(angle: Option<&str>, difficulty: Option<&str>, token: Option<&str>) -> Result<Puzzle, String> {
    let mut query = Vec::new();
    if let Some(a) = angle.map(str::trim).filter(|a| !a.is_empty()) {
        query.push(format!("angle={}", percent_encode(a)));
    }
    if let Some(d) = difficulty.map(str::trim).filter(|d| !d.is_empty()) {
        query.push(format!("difficulty={}", percent_encode(d)));
    }
    let path = if query.is_empty() {
        "/api/puzzle/next".to_string()
    } else {
        format!("/api/puzzle/next?{}", query.join("&"))
    };
    get_puzzle(&path, token)
}

/// Today's daily puzzle.
pub fn daily_puzzle(token: Option<&str>) -> Result<Puzzle, String> {
    get_puzzle("/api/puzzle/daily", token)
}

/// One puzzle by its id, e.g. "7rQ9y".
#[allow(dead_code)]
pub fn puzzle_by_id(id: &str, token: Option<&str>) -> Result<Puzzle, String> {
    get_puzzle(&format!("/api/puzzle/{}", percent_encode(id.trim())), token)
}

/// `perfs.puzzle.rating` from an account answer.
fn puzzle_rating_of(account: &Value) -> Option<u32> {
    account.pointer("/perfs/puzzle/rating").and_then(Value::as_u64).map(|r| r as u32)
}

/// The signed-in user's puzzle rating (None if they never played a puzzle).
pub fn puzzle_rating(token: &str) -> Result<Option<u32>, String> {
    let v: Value = bearer(agent().get(&format!("{HOST}/api/account")), token)
        .call()
        .map_err(error_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    Ok(puzzle_rating_of(&v))
}

fn solution_body(id: &str, win: bool, rated: bool) -> Value {
    serde_json::json!({ "solutions": [{ "id": id, "win": win, "rated": rated }] })
}

/// What Lichess answered after a puzzle result: the new puzzle rating and the change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PuzzleRound {
    pub rating: Option<u32>,
    pub diff: Option<i32>,
}

fn puzzle_round_of(v: &Value, id: &str) -> PuzzleRound {
    let rating = v.pointer("/glicko/rating").and_then(Value::as_f64).map(|r| r.round() as u32);
    let diff = v
        .get("rounds")
        .and_then(Value::as_array)
        .and_then(|rs| rs.iter().find(|r| r.get("id").and_then(Value::as_str) == Some(id)))
        .and_then(|r| r.get("ratingDiff"))
        .and_then(Value::as_i64)
        .map(|d| d as i32);
    PuzzleRound { rating, diff }
}

/// Send one puzzle result so it counts on Lichess, as lichess.org does. `angle` is the theme
/// the puzzle was picked with ("mix" when none). `rated` is false after a hint, as on the site.
/// Needs a token with the `puzzle:write` scope.
pub fn submit_puzzle_result(token: &str, angle: &str, id: &str, win: bool, rated: bool) -> Result<PuzzleRound, String> {
    let angle = match angle.trim() {
        "" => "mix",
        a => a,
    };
    let v: Value = bearer(agent().post(&format!("{HOST}/api/puzzle/batch/{}?nb=0", percent_encode(angle))), token)
        .send_json(solution_body(id, win, rated))
        .map_err(|e| match e {
            ureq::Error::Status(401 | 403, _) => {
                "Lichess did not accept the puzzle result. Sign in to Lichess again so solved puzzles count."
                    .to_string()
            }
            other => error_text(other),
        })?
        .into_json()
        .map_err(|e| e.to_string())?;
    Ok(puzzle_round_of(&v, id))
}

/// The scopes a token was granted, or None if Lichess no longer accepts the token.
pub fn token_scopes(token: &str) -> Result<Option<Vec<String>>, String> {
    let v: Value = agent()
        .post(&format!("{HOST}/api/token/test"))
        .set("Content-Type", "text/plain")
        .send_string(token)
        .map_err(error_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    Ok(scopes_of(&v, token))
}

fn scopes_of(v: &Value, token: &str) -> Option<Vec<String>> {
    let scopes = v.get(token)?.get("scopes")?.as_str()?;
    Some(scopes.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect())
}

/// Real answers from lichess.org (players removed), shared by the puzzle tests.
#[cfg(test)]
pub(crate) mod fixtures {
    /// `GET /api/puzzle/next`
    pub const NEXT: &str = r#"{"game":{"id":"VZljdMkB","perf":{"key":"blitz","name":"Blitz"},"rated":true,"pgn":"d4 d5 Nf3 Bf5 c4 Bxb1 Rxb1 dxc4 e3 e6 Bxc4 c6 O-O Nf6 b4 a6 a4 Be7 b5 axb5 axb5 O-O Ne5 c5 Qf3 Qb6 dxc5 Bxc5 Nd3 Be7 Bb2 Nbd7 Bd4 Qc7 Rfc1 Qb8 Bb2 b6 Nf4 Ba3 Bxa3 Rxa3 Rd1 Qe5 Qc6 Rc3 Ne2 Rc2 Nd4 Rc3 Nf3 Qc5 Rbc1 Rc8","clock":"5+0"},"puzzle":{"id":"7rQ9y","rating":1601,"plays":13439,"solution":["c6c5","c8c5","c1c3"],"themes":["middlegame","short","crushing","master"],"fen":"2r3k1/3n1ppp/1pQ1pn2/1Pq5/2B5/2r1PN2/5PPP/2RR2K1 w - - 1 1","lastMove":"f8c8","initialPly":53}}"#;
    /// `GET /api/puzzle/daily`
    pub const DAILY: &str = r#"{"game":{"id":"lrAErQyd","perf":{"key":"classical","name":"Classical"},"rated":true,"pgn":"d4 d5 Nf3 Nc6 c4 e6 g3 dxc4 Bg2 Bb4+ Bd2 Bxd2+ Qxd2 Nf6 O-O Ne4 Qd1 Nd6 Nc3 Nf5 e3 O-O Qc2 a6 Rad1 Nb4 Qb1 Nd3 Ne5 Nxe5 dxe5 Qg5 f4 Qh6 Rd2 Nxe3 Re1 Nxg2 Kxg2 b5 Red1 Bb7+ Kg1 Qh3 Ne4 h6 Nc5 Bd5 b3 Rfb8 bxc4 bxc4 Qc2 Rb5 Ne4 Rab8 Nc3 Rb2 Qa4 Rxd2 Rxd2 Rb6 Qe8+ Kh7 Qxf7 Rb7 Qd7 a5","clock":"30+0"},"puzzle":{"id":"Kg8Cv","rating":1969,"plays":71162,"solution":["d2d5","c7c6","d7b7"],"themes":["endgame","crushing","capturingDefender","short"],"fen":"8/1rpQ2pk/4p2p/p2bP3/2p2P2/2N3Pq/P2R3P/6K1 w - - 0 1","lastMove":"a6a5","initialPly":67}}"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puzzle_round_reads_rating_and_diff() {
        let v: Value = serde_json::from_str(
            r#"{"puzzles":[],"glicko":{"rating":1656.4,"deviation":57.35},"rounds":[{"id":"8fcPS","win":true,"ratingDiff":7}]}"#,
        )
        .unwrap();
        assert_eq!(puzzle_round_of(&v, "8fcPS"), PuzzleRound { rating: Some(1656), diff: Some(7) });
        assert_eq!(puzzle_round_of(&v, "other").diff, None);
    }

    #[test]
    fn token_scopes_parse() {
        let v: Value = serde_json::from_str(
            r#"{"lip_a":{"userId":"x","scopes":"board:play,puzzle:read,puzzle:write","expires":null},"lip_b":null}"#,
        )
        .unwrap();
        assert_eq!(scopes_of(&v, "lip_a").unwrap(), ["board:play", "puzzle:read", "puzzle:write"]);
        assert_eq!(scopes_of(&v, "lip_b"), None);
    }

    #[test]
    fn pkce_matches_rfc7636_example() {
        // RFC 7636, Appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
    }

    #[test]
    fn reads_query_params() {
        let t = "/?code=liu_ab%2Fc&state=xyz";
        assert_eq!(query_param(t, "code").as_deref(), Some("liu_ab/c"));
        assert_eq!(query_param(t, "state").as_deref(), Some("xyz"));
        assert_eq!(query_param(t, "error"), None);
        assert_eq!(percent_encode("board:play challenge:read"), "board%3Aplay%20challenge%3Aread");
    }

    #[test]
    fn maps_exported_games() {
        let body = r#"{"id":"fTNjuEAP","rated":true,"variant":"standard","speed":"rapid","perf":"rapid","createdAt":1797246405567,"lastMoveAt":1797246964980,"status":"mate","source":"pool","players":{"white":{"user":{"name":"thibault","id":"thibault"},"rating":1822},"black":{"user":{"name":"Beknur77777","id":"beknur77777"},"rating":1802}},"winner":"white","moves":"e4 e5","pgn":"[Event \"x\"]\n\n1. e4 e5 1-0"}
{"id":"aborted1","rated":false,"variant":"standard","speed":"blitz","createdAt":1,"lastMoveAt":2,"status":"aborted","players":{"white":{"user":{"name":"a"}},"black":{"user":{"name":"b"}}},"moves":"","pgn":"x"}
{"id":"ai000001","rated":false,"variant":"standard","speed":"blitz","createdAt":1,"lastMoveAt":5000,"status":"draw","players":{"white":{"user":{"name":"me"},"rating":1500},"black":{"aiLevel":3}},"moves":"e4","pgn":"1. e4 1/2-1/2"}
{"id":"chess960","rated":false,"variant":"chess960","speed":"blitz","createdAt":1,"lastMoveAt":2,"status":"mate","players":{"white":{"user":{"name":"a"}},"black":{"user":{"name":"b"}}},"moves":"e4","pgn":"x"}"#;
        let games = parse_games(body);
        assert_eq!(games.len(), 2);
        let g = &games[0];
        assert_eq!(g.id, "lichessfTNjuEAP");
        assert_eq!(g.source, Source::Lichess);
        assert_eq!(g.end_time, 1797246964);
        assert_eq!(g.end_reason, "checkmate");
        assert_eq!(g.outcome_for("thibault"), "win");
        assert_eq!(g.outcome_for("beknur77777"), "loss");
        assert_eq!(games[1].black.username, "Lichess AI level 3");
        assert_eq!(games[1].outcome_for("me"), "draw");
    }

    #[test]
    fn parses_events() {
        let start: Value = serde_json::from_str(r#"{"type":"gameStart","game":{"gameId":"abcd1234","fullId":"abcd1234wxyz","color":"black","fen":"x","hasMoved":false,"isMyTurn":false,"opponent":{"id":null,"username":"A.I. level 1","ai":1},"perf":"blitz","rated":false,"secondsLeft":300,"source":"ai","speed":"blitz","variant":{"key":"standard","name":"Standard"},"compat":{"bot":false,"board":true},"id":"abcd1234"}}"#).unwrap();
        match parse_event(&start, "me") {
            Some(Event::GameStart(g)) => {
                assert_eq!(g.id, "abcd1234");
                assert_eq!(g.color, Color::Black);
                assert_eq!(g.opponent, "Lichess AI level 1");
                assert!(g.playable);
            }
            other => panic!("{other:?}"),
        }
        let ch: Value = serde_json::from_str(r#"{"type":"challenge","challenge":{"id":"chal1","url":"u","status":"created","challenger":{"id":"friend","name":"Friend","rating":1400},"destUser":{"id":"me","name":"Me","rating":1500},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5,"show":"10+5"},"color":"random"}}"#).unwrap();
        match parse_event(&ch, "me") {
            Some(Event::Challenge(c)) => {
                assert!(c.incoming && c.playable);
                assert_eq!((c.from.as_str(), c.time.as_str(), c.rating), ("Friend", "10+5", 1400));
            }
            other => panic!("{other:?}"),
        }
        let gone: Value = serde_json::from_str(r#"{"type":"challengeDeclined","challenge":{"id":"chal1","declineReason":"I'm not accepting challenges at the moment."}}"#).unwrap();
        assert!(matches!(parse_event(&gone, "me"), Some(Event::ChallengeGone { declined_by_them: true, .. })));
    }

    #[test]
    fn parses_game_stream() {
        let full: Value = serde_json::from_str(r#"{"type":"gameFull","id":"abcd1234","rated":false,"variant":{"key":"standard"},"clock":{"initial":300000,"increment":3000},"speed":"blitz","perf":{"name":"Blitz"},"createdAt":1,"white":{"id":"me","name":"Me","rating":1500},"black":{"aiLevel":2},"initialFen":"startpos","state":{"type":"gameState","moves":"e2e4 c7c5","wtime":299000,"btime":300000,"winc":3000,"binc":3000,"status":"started","bdraw":true}}"#).unwrap();
        match parse_game_msg(&full) {
            Some(GameMsg::Full(f)) => {
                assert_eq!(f.clock, Some((300_000, 3_000)));
                assert_eq!(f.black.name, "Lichess AI level 2");
                assert_eq!(f.white.rating, 1500);
                assert_eq!(f.state.moves, "e2e4 c7c5");
                assert!(f.state.bdraw && !f.state.wdraw);
                assert!(f.standard_start);
            }
            other => panic!("{other:?}"),
        }
        let st: Value = serde_json::from_str(r#"{"type":"gameState","moves":"e2e4","wtime":1,"btime":2,"winc":0,"binc":0,"status":"resign","winner":"black"}"#).unwrap();
        match parse_game_msg(&st) {
            Some(GameMsg::State(s)) => assert_eq!((s.status.as_str(), s.winner), ("resign", Some(Color::Black))),
            other => panic!("{other:?}"),
        }
        let og: Value = serde_json::from_str(r#"{"type":"opponentGone","gone":true,"claimWinInSeconds":8}"#).unwrap();
        assert!(matches!(parse_game_msg(&og), Some(GameMsg::OpponentGone(Some(8)))));
    }

    #[test]
    fn parses_puzzles() {
        let p = parse_puzzle(fixtures::NEXT).unwrap();
        assert_eq!((p.id.as_str(), p.game_id.as_str()), ("7rQ9y", "VZljdMkB"));
        assert_eq!((p.rating, p.plays, p.initial_ply), (1601, 13439, 53));
        assert_eq!(p.solution, ["c6c5", "c8c5", "c1c3"]);
        assert_eq!(p.themes.len(), 4);
        assert_eq!(p.last_move.as_deref(), Some("f8c8"));
        assert!(p.fen.as_deref().unwrap().starts_with("2r3k1/"));
        // The PGN ends with the opponent's last move, at index initialPly.
        assert_eq!(p.pgn.split_whitespace().count(), p.initial_ply + 1);

        let d = parse_puzzle(fixtures::DAILY).unwrap();
        assert_eq!((d.id.as_str(), d.initial_ply, d.rating), ("Kg8Cv", 67, 1969));
        assert_eq!(d.pgn.split_whitespace().count(), d.initial_ply + 1);
        assert_eq!(d.pgn.split_whitespace().last(), Some("a5"));

        assert!(parse_puzzle("{}").is_err());
        assert!(parse_puzzle("not json").is_err());
    }

    #[test]
    fn puzzle_account_and_result_shapes() {
        let acc: Value = serde_json::from_str(r#"{"id":"me","username":"Me","perfs":{"blitz":{"rating":1500},"puzzle":{"games":12,"rating":1734,"rd":80,"prog":5}}}"#).unwrap();
        assert_eq!(puzzle_rating_of(&acc), Some(1734));
        let none: Value = serde_json::from_str(r#"{"id":"me","perfs":{}}"#).unwrap();
        assert_eq!(puzzle_rating_of(&none), None);
        let expected: Value =
            serde_json::from_str(r#"{"solutions":[{"id":"7rQ9y","win":true,"rated":false}]}"#).unwrap();
        assert_eq!(solution_body("7rQ9y", true, false), expected);
        assert!(SCOPES.contains("puzzle:write") && SCOPES.contains("board:play"));
    }

    /// Fetches a real puzzle without a token.
    #[test]
    #[ignore]
    fn fetches_next_puzzle() {
        let p = next_puzzle(Some("mateIn2"), Some("easier"), None).unwrap();
        assert!(!p.solution.is_empty());
        println!("{p:?}");
    }

    /// Checks that a stream survives the 1-second read timeouts (uses the public TV feed).
    #[test]
    #[ignore]
    fn stream_survives_read_timeouts() {
        let resp = stream_agent().get(&format!("{HOST}/api/tv/feed")).call().unwrap();
        let stop = AtomicBool::new(false);
        let start = Instant::now();
        let mut lines = 0;
        read_stream(resp, &stop, |_| {
            lines += 1;
            start.elapsed() < Duration::from_secs(12)
        })
        .unwrap();
        println!("{lines} lines in {:?}", start.elapsed());
        assert!(lines > 3);
    }
}
