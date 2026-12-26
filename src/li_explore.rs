//! Opening explorer, tablebase, cloud eval and studies; plus the analysis move tree and
//! its PGN reading and writing.

#![allow(dead_code)]

use crate::engine::{EngineLine, Eval};
use crate::lichess::{agent, bearer, error_text, get_ndjson, get_text, percent_encode, post, read_stream, s, stream_agent};
use serde_json::Value;
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Move, Position, Square};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const EXPLORER: &str = "https://explorer.lichess.org";
pub const TABLEBASE: &str = "https://tablebase.lichess.org";

fn n(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn opt_i(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

/// GET from another Lichess host; `token` is added when given.
fn get_from(url: &str, token: Option<&str>, accept: &str) -> Result<ureq::Response, String> {
    let mut req = agent().get(url).set("Accept", accept);
    if let Some(t) = token {
        req = bearer(req, t);
    }
    req.call().map_err(|e| match e {
        ureq::Error::Status(401, _) if token.is_none() => {
            "Lichess now asks for a sign-in to use this database. Sign in under Accounts.".to_string()
        }
        e => error_text(e),
    })
}

// ---------------------------------------------------------------------------
// Opening explorer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExpMove {
    pub uci: String,
    pub san: String,
    /// Average rating of the players (masters/lichess) or of the opponents (player).
    pub rating: u32,
    /// Player explorer only: performance rating with this move.
    pub performance: Option<u32>,
    pub white: u64,
    pub draws: u64,
    pub black: u64,
}

impl ExpMove {
    pub fn total(&self) -> u64 {
        self.white + self.draws + self.black
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExpGame {
    pub id: String,
    pub uci: String,
    pub white: String,
    pub black: String,
    pub white_rating: u32,
    pub black_rating: u32,
    pub winner: Option<Color>,
    /// Year (masters) or month string.
    pub date: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Explorer {
    pub white: u64,
    pub draws: u64,
    pub black: u64,
    pub moves: Vec<ExpMove>,
    pub top_games: Vec<ExpGame>,
    pub recent_games: Vec<ExpGame>,
    /// (ECO, name)
    pub opening: Option<(String, String)>,
}

fn parse_exp_game(v: &Value) -> Option<ExpGame> {
    let id = s(v, "id");
    if id.is_empty() {
        return None;
    }
    let side = |k: &str| {
        let p = v.get(k).cloned().unwrap_or(Value::Null);
        (s(&p, "name"), n(&p, "rating") as u32)
    };
    let (white, white_rating) = side("white");
    let (black, black_rating) = side("black");
    let winner = match v.get("winner").and_then(Value::as_str) {
        Some("white") => Some(Color::White),
        Some("black") => Some(Color::Black),
        _ => None,
    };
    let date = v
        .get("month")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| v.get("year").and_then(Value::as_u64).map(|y| y.to_string()))
        .unwrap_or_default();
    Some(ExpGame { id, uci: s(v, "uci"), white, black, white_rating, black_rating, winner, date })
}

pub fn parse_explorer(v: &Value) -> Explorer {
    let moves = v
        .get("moves")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|m| ExpMove {
                    uci: s(m, "uci"),
                    san: s(m, "san"),
                    rating: m
                        .get("averageRating")
                        .or_else(|| m.get("averageOpponentRating"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32,
                    performance: m.get("performance").and_then(Value::as_u64).map(|p| p as u32),
                    white: n(m, "white"),
                    draws: n(m, "draws"),
                    black: n(m, "black"),
                })
                .collect()
        })
        .unwrap_or_default();
    let games = |k: &str| {
        v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(parse_exp_game).collect()).unwrap_or_default()
    };
    let opening = v.get("opening").filter(|o| o.is_object()).map(|o| (s(o, "eco"), s(o, "name")));
    Explorer {
        white: n(v, "white"),
        draws: n(v, "draws"),
        black: n(v, "black"),
        moves,
        top_games: games("topGames"),
        recent_games: games("recentGames"),
        opening,
    }
}

/// Which explorer database.
#[derive(Clone, Debug, PartialEq)]
pub enum ExpSource {
    Masters,
    Lichess,
    /// A player's own games, with the player's colour.
    Player(String, Color),
}

fn explorer_query(root_fen: &str, play: &[String]) -> String {
    format!("fen={}&play={}", percent_encode(root_fen), play.join(","))
}

/// Ask the opening explorer about the position reached from `root_fen` by `play` (UCI moves).
pub fn fetch_explorer(src: &ExpSource, root_fen: &str, play: &[String], token: Option<&str>) -> Result<Explorer, String> {
    let q = explorer_query(root_fen, play);
    match src {
        ExpSource::Masters => {
            let url = format!("{EXPLORER}/masters?{q}&moves=12&topGames=8");
            let v: Value = get_from(&url, token, "application/json")?.into_json().map_err(|e| e.to_string())?;
            Ok(parse_explorer(&v))
        }
        ExpSource::Lichess => {
            if token.is_none() {
                return Err("Sign in to Lichess (Accounts) to see the Lichess games database.".into());
            }
            let url = format!(
                "{EXPLORER}/lichess?{q}&moves=12&topGames=4&recentGames=4&speeds=blitz,rapid,classical&ratings=1600,1800,2000,2200,2500"
            );
            let v: Value = get_from(&url, token, "application/json")?.into_json().map_err(|e| e.to_string())?;
            Ok(parse_explorer(&v))
        }
        ExpSource::Player(name, color) => {
            if token.is_none() {
                return Err("Sign in to Lichess (Accounts) to see your own opening tree.".into());
            }
            let c = if *color == Color::White { "white" } else { "black" };
            let url = format!("{EXPLORER}/player?player={}&color={c}&{q}&recentGames=4", percent_encode(name));
            let mut req = stream_agent().get(&url).set("Accept", "application/x-ndjson");
            if let Some(t) = token {
                req = bearer(req, t);
            }
            let resp = req.call().map_err(error_text)?;
            // The answer streams while Lichess indexes the games: keep the latest, give up after a while.
            let stop = Arc::new(AtomicBool::new(false));
            {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(12));
                    stop.store(true, Ordering::Relaxed);
                });
            }
            let start = Instant::now();
            let mut last = None;
            read_stream(resp, &stop, |v| {
                last = Some(v);
                start.elapsed() < Duration::from_secs(6)
            })?;
            last.map(|v| parse_explorer(&v)).ok_or_else(|| "Lichess sent no answer for this player.".into())
        }
    }
}

/// How often each move (UCI) is played after `play` in rated Lichess games of these rating groups.
pub fn fetch_replies(play: &[String], ratings: &str, token: &str) -> Result<Vec<(String, u64)>, String> {
    let q = explorer_query(&fen_of(&Chess::default()), play);
    let url = format!("{EXPLORER}/lichess?{q}&moves=12&topGames=0&recentGames=0&speeds=blitz,rapid,classical&ratings={ratings}");
    let v: Value = get_from(&url, Some(token), "application/json")?.into_json().map_err(|e| e.to_string())?;
    Ok(parse_explorer(&v).moves.into_iter().map(|m| (m.uci.clone(), m.total())).collect())
}

/// PGN of a master game from the explorer.
pub fn masters_pgn(id: &str, token: Option<&str>) -> Result<String, String> {
    get_from(&format!("{EXPLORER}/masters/pgn/{id}"), token, "application/x-chess-pgn")?
        .into_string()
        .map_err(|e| e.to_string())
}

/// PGN of a Lichess game.
pub fn lichess_game_pgn(id: &str, token: Option<&str>) -> Result<String, String> {
    get_text(&format!("/game/export/{id}?clocks=false&evals=false"), token)
}

// ---------------------------------------------------------------------------
// Tablebase
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct TbMove {
    pub uci: String,
    pub san: String,
    /// From the opponent's point of view after the move ("loss" = the mover wins).
    pub category: String,
    pub dtz: Option<i64>,
    pub dtm: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tablebase {
    /// From the side to move: win, draw, loss, cursed-win, blessed-loss, maybe-win, maybe-loss, unknown...
    pub category: String,
    pub dtz: Option<i64>,
    pub dtm: Option<i64>,
    pub checkmate: bool,
    pub stalemate: bool,
    pub insufficient: bool,
    pub moves: Vec<TbMove>,
}

pub fn parse_tablebase(v: &Value) -> Tablebase {
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    Tablebase {
        category: s(v, "category"),
        dtz: opt_i(v, "dtz"),
        dtm: opt_i(v, "dtm"),
        checkmate: b("checkmate"),
        stalemate: b("stalemate"),
        insufficient: b("insufficient_material"),
        moves: v
            .get("moves")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|m| TbMove {
                        uci: s(m, "uci"),
                        san: s(m, "san"),
                        category: s(m, "category"),
                        dtz: opt_i(m, "dtz"),
                        dtm: opt_i(m, "dtm"),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// The tablebase covers positions with up to 7 pieces and no castling rights.
pub fn tablebase_covers(pos: &Chess) -> bool {
    pos.board().occupied().count() <= 7 && pos.castles().is_empty()
}

pub fn fetch_tablebase(fen: &str) -> Result<Tablebase, String> {
    let url = format!("{TABLEBASE}/standard?fen={}", percent_encode(fen));
    let v: Value = get_from(&url, None, "application/json")?.into_json().map_err(|e| e.to_string())?;
    Ok(parse_tablebase(&v))
}

/// A tablebase category for the side it belongs to, in words.
pub fn category_words(cat: &str) -> &'static str {
    match cat {
        "win" | "syzygy-win" => "Win",
        "maybe-win" => "Win (maybe)",
        "cursed-win" => "Win, but drawn by the 50-move rule",
        "draw" => "Draw",
        "blessed-loss" => "Loss, but saved by the 50-move rule",
        "maybe-loss" => "Loss (maybe)",
        "loss" | "syzygy-loss" => "Loss",
        _ => "Unknown",
    }
}

/// The category after a move, turned to the mover's point of view.
pub fn flip_category(cat: &str) -> &'static str {
    match cat {
        "loss" | "syzygy-loss" => "win",
        "maybe-loss" => "maybe-win",
        "blessed-loss" => "cursed-win",
        "draw" => "draw",
        "cursed-win" => "blessed-loss",
        "maybe-win" => "maybe-loss",
        "win" | "syzygy-win" => "loss",
        _ => "unknown",
    }
}

// ---------------------------------------------------------------------------
// Cloud eval
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct CloudEval {
    pub depth: u32,
    pub knodes: u64,
    /// Evals from White's point of view.
    pub lines: Vec<EngineLine>,
}

pub fn parse_cloud_eval(v: &Value) -> Option<CloudEval> {
    let lines: Vec<EngineLine> = v
        .get("pvs")?
        .as_array()?
        .iter()
        .filter_map(|p| {
            let eval = if let Some(m) = p.get("mate").and_then(Value::as_i64) {
                Eval::Mate(m as i32)
            } else {
                Eval::Cp(p.get("cp")?.as_i64()? as i32)
            };
            let pv = p.get("moves")?.as_str()?.split_whitespace().map(str::to_string).collect();
            Some(EngineLine { eval, pv })
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(CloudEval { depth: n(v, "depth") as u32, knodes: n(v, "knodes"), lines })
}

/// Lichess's stored evaluation of a position; Ok(None) when it has none.
pub fn fetch_cloud_eval(fen: &str, multi_pv: u32) -> Result<Option<CloudEval>, String> {
    let url = format!("{}/api/cloud-eval?fen={}&multiPv={multi_pv}", crate::lichess::HOST, percent_encode(fen));
    match agent().get(&url).set("Accept", "application/json").call() {
        Ok(r) => {
            let v: Value = r.into_json().map_err(|e| e.to_string())?;
            Ok(parse_cloud_eval(&v))
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(error_text(e)),
    }
}

// ---------------------------------------------------------------------------
// Studies
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct StudyMeta {
    pub id: String,
    pub name: String,
    /// Unix milliseconds.
    pub updated_at: i64,
}

pub fn parse_study_meta(v: &Value) -> Option<StudyMeta> {
    let id = s(v, "id");
    (!id.is_empty()).then(|| StudyMeta { id, name: s(v, "name"), updated_at: opt_i(v, "updatedAt").unwrap_or(0) })
}

/// A user's studies; signed in as that user, private and unlisted ones are included.
pub fn list_studies(user: &str, token: Option<&str>) -> Result<Vec<StudyMeta>, String> {
    let lines = get_ndjson(&format!("/api/study/by/{}", percent_encode(user)), token, 300)?;
    Ok(lines.iter().filter_map(parse_study_meta).collect())
}

pub fn study_pgn(id: &str, token: Option<&str>) -> Result<String, String> {
    get_text(&format!("/api/study/{id}.pgn?clocks=false&comments=true&variations=true&orientation=true"), token)
}

/// Adds `pgn` as a new chapter of a study. Returns the names of the created chapters.
pub fn import_into_study(token: &str, study_id: &str, pgn: &str, name: &str) -> Result<Vec<String>, String> {
    let v = post(token, &format!("/api/study/{study_id}/import-pgn"), &[("pgn", pgn), ("name", name)])?;
    Ok(parse_import_result(&v))
}

pub fn parse_import_result(v: &Value) -> Vec<String> {
    v.get("chapters")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|c| s(c, "name")).collect())
        .unwrap_or_default()
}

/// The study id in a link like "https://lichess.org/study/017CdenL/eX7uui3Z" or a bare id.
pub fn study_id_from(text: &str) -> Option<String> {
    let t = text.trim();
    let id = if let Some(i) = t.find("study/") {
        t[i + 6..].split(['/', '?', '#']).next().unwrap_or("")
    } else {
        t
    };
    (id.len() == 8 && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_string())
}

/// Splits a file of several PGN games into the games.
pub fn split_pgn_games(text: &str) -> Vec<String> {
    let mut games = Vec::new();
    let mut cur = String::new();
    let mut seen_moves = false;
    // A wrapped comment can put "[%clk …]" at the start of a line.
    let mut in_comment = false;
    for line in text.lines() {
        let t = line.trim();
        let header = !in_comment && t.starts_with('[');
        if header && seen_moves {
            games.push(std::mem::take(&mut cur));
            seen_moves = false;
        }
        if !header {
            seen_moves |= !t.is_empty();
            for c in t.chars() {
                match c {
                    '{' => in_comment = true,
                    '}' => in_comment = false,
                    _ => {}
                }
            }
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        games.push(cur);
    }
    games
}

/// A PGN header value.
pub fn pgn_header(pgn: &str, key: &str) -> Option<String> {
    let prefix = format!("[{key} \"");
    pgn.lines()
        .map(str::trim)
        .find(|l| l.starts_with(&prefix))
        .map(|l| l[prefix.len()..].trim_end_matches(']').trim_end_matches('"').to_string())
}

// ---------------------------------------------------------------------------
// Move tree
// ---------------------------------------------------------------------------

/// Board drawing from a study: an arrow or a circled square, with Lichess's colour letter (G R Y B).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub color: char,
    pub from: Square,
    pub to: Option<Square>,
}

#[derive(Clone, Debug)]
pub struct Node {
    /// The move into this node (None for the root).
    pub mv: Option<Move>,
    pub san: String,
    /// Position after the move.
    pub pos: Chess,
    pub parent: Option<usize>,
    /// First child is the main continuation; the rest are variations.
    pub children: Vec<usize>,
    pub comment: String,
    /// "!", "?", "!?"...
    pub glyph: String,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub headers: Vec<(String, String)>,
}

impl Tree {
    pub fn new(start: Chess) -> Tree {
        Tree {
            nodes: vec![Node {
                mv: None,
                san: String::new(),
                pos: start,
                parent: None,
                children: Vec::new(),
                comment: String::new(),
                glyph: String::new(),
                shapes: Vec::new(),
            }],
            headers: Vec::new(),
        }
    }

    pub fn root_pos(&self) -> &Chess {
        &self.nodes[0].pos
    }

    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Plays `m` from node `at`: goes to the existing child with that move or adds a new one.
    pub fn play(&mut self, at: usize, m: Move) -> usize {
        if let Some(&c) = self.nodes[at].children.iter().find(|&&c| self.nodes[c].mv == Some(m)) {
            return c;
        }
        let before = self.nodes[at].pos.clone();
        let san = SanPlus::from_move(before.clone(), m).to_string();
        let mut pos = before;
        pos.play_unchecked(m);
        let id = self.nodes.len();
        self.nodes.push(Node {
            mv: Some(m),
            san,
            pos,
            parent: Some(at),
            children: Vec::new(),
            comment: String::new(),
            glyph: String::new(),
            shapes: Vec::new(),
        });
        self.nodes[at].children.push(id);
        id
    }

    /// Nodes from the root (exclusive) to `at` (inclusive).
    pub fn path(&self, at: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut c = at;
        while let Some(p) = self.nodes[c].parent {
            out.push(c);
            c = p;
        }
        out.reverse();
        out
    }

    pub fn path_uci(&self, at: usize) -> Vec<String> {
        self.path(at)
            .into_iter()
            .filter_map(|i| self.nodes[i].mv.map(|m| UciMove::from_move(m, CastlingMode::Standard).to_string()))
            .collect()
    }

    /// Follows the main continuation from `at` to its end.
    pub fn line_end(&self, at: usize) -> usize {
        let mut c = at;
        while let Some(&n) = self.nodes[c].children.first() {
            c = n;
        }
        c
    }

    /// The node `k` moves along the main line (clamped to its end).
    pub fn mainline_at(&self, k: usize) -> usize {
        let mut c = 0;
        for _ in 0..k {
            match self.nodes[c].children.first() {
                Some(&n) => c = n,
                None => break,
            }
        }
        c
    }

    pub fn on_mainline(&self, at: usize) -> bool {
        let mut c = at;
        while let Some(p) = self.nodes[c].parent {
            if self.nodes[p].children.first() != Some(&c) {
                return false;
            }
            c = p;
        }
        true
    }

    /// Makes the line through `at` the main line.
    pub fn promote(&mut self, at: usize) {
        let mut c = at;
        while let Some(p) = self.nodes[c].parent {
            let ch = &mut self.nodes[p].children;
            if let Some(i) = ch.iter().position(|&x| x == c) {
                let x = ch.remove(i);
                ch.insert(0, x);
            }
            c = p;
        }
    }

    /// Cuts `at` and everything after it. Returns the parent (or the root).
    pub fn delete(&mut self, at: usize) -> usize {
        let Some(p) = self.nodes[at].parent else { return 0 };
        self.nodes[p].children.retain(|&c| c != at);
        p
    }

    /// Number of moves on the main line.
    pub fn mainline_len(&self) -> usize {
        self.path(self.line_end(0)).len()
    }
}

/// Moves numbers like "12." or "12..." for a move played from `before`.
pub fn move_number(before: &Chess, force_black: bool) -> Option<String> {
    let n = before.fullmoves().get();
    if before.turn() == Color::White {
        Some(format!("{n}."))
    } else if force_black {
        Some(format!("{n}..."))
    } else {
        None
    }
}

pub fn fen_of(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

pub fn parse_fen(text: &str) -> Result<Chess, String> {
    let t = text.trim().replace('_', " ");
    let fen: Fen = t.parse().map_err(|_| "That is not a FEN. A FEN looks like: rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_string())?;
    fen.into_position(CastlingMode::Standard).map_err(|e| format!("That position is not legal: {e}"))
}

fn nag_glyph(nag: u32) -> &'static str {
    match nag {
        1 => "!",
        2 => "?",
        3 => "!!",
        4 => "??",
        5 => "!?",
        6 => "?!",
        _ => "",
    }
}

/// Pulls Lichess drawing commands out of a comment: returns the plain text and the shapes.
pub fn split_comment(raw: &str) -> (String, Vec<Shape>) {
    let mut text = String::new();
    let mut shapes = Vec::new();
    let mut rest = raw;
    while let Some(i) = rest.find("[%") {
        text.push_str(&rest[..i]);
        let Some(j) = rest[i..].find(']') else {
            rest = "";
            break;
        };
        let cmd = &rest[i + 2..i + j];
        let mut parts = cmd.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("").trim();
        if name == "cal" || name == "csl" {
            for item in arg.split(',') {
                let item = item.trim();
                let mut ch = item.chars();
                let Some(color) = ch.next() else { continue };
                let sq = ch.as_str();
                let parse = |s: &str| s.parse::<Square>().ok();
                if name == "csl" && sq.len() == 2 {
                    if let Some(from) = parse(sq) {
                        shapes.push(Shape { color, from, to: None });
                    }
                } else if name == "cal" && sq.len() == 4 {
                    if let (Some(from), Some(to)) = (parse(&sq[..2]), parse(&sq[2..])) {
                        shapes.push(Shape { color, from, to: Some(to) });
                    }
                }
            }
        }
        rest = &rest[i + j + 1..];
    }
    text.push_str(rest);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (text, shapes)
}

fn add_comment(node: &mut Node, raw: &str) {
    let (text, shapes) = split_comment(raw);
    if !text.is_empty() {
        if !node.comment.is_empty() {
            node.comment.push(' ');
        }
        node.comment.push_str(&text);
    }
    node.shapes.extend(shapes);
}

/// Reads one PGN game with its variations, comments and start position.
pub fn parse_pgn_tree(pgn: &str) -> Result<Tree, String> {
    let mut headers = Vec::new();
    let mut movetext = String::new();
    for line in pgn.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') && t.contains('"') {
            let inner = &t[1..t.len() - 1];
            if let Some(sp) = inner.find(' ') {
                let key = inner[..sp].to_string();
                let val = inner[sp + 1..].trim().trim_matches('"').replace("\\\"", "\"");
                headers.push((key, val));
            }
        } else if !t.starts_with('%') {
            movetext.push_str(line);
            movetext.push('\n');
        }
    }
    let start = match headers.iter().find(|(k, _)| k == "FEN") {
        Some((_, f)) => parse_fen(f)?,
        None => Chess::default(),
    };
    if let Some((_, v)) = headers.iter().find(|(k, _)| k == "Variant") {
        let v = v.to_ascii_lowercase();
        if !(v.is_empty() || v == "standard" || v == "from position") {
            return Err(format!("This game is {v} chess; only standard chess can be analysed here."));
        }
    }
    let mut tree = Tree::new(start);
    tree.headers = headers;

    let chars: Vec<char> = movetext.chars().collect();
    let mut i = 0;
    let mut cur = 0usize;
    let mut stack: Vec<usize> = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        match c {
            '{' => {
                let start = i + 1;
                while i < chars.len() && chars[i] != '}' {
                    i += 1;
                }
                let raw: String = chars[start..i.min(chars.len())].iter().collect();
                add_comment(&mut tree.nodes[cur], &raw);
                i += 1;
            }
            ';' => {
                let start = i + 1;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                add_comment(&mut tree.nodes[cur], &raw);
            }
            '(' => {
                stack.push(cur);
                cur = tree.nodes[cur].parent.unwrap_or(0);
                i += 1;
            }
            ')' => {
                cur = stack.pop().unwrap_or(cur);
                i += 1;
            }
            // A stray closing brace.
            '}' => i += 1,
            c if c.is_whitespace() => i += 1,
            _ => {
                let start = i;
                while i < chars.len() && !chars[i].is_whitespace() && !"{}();".contains(chars[i]) {
                    i += 1;
                }
                let tok: String = chars[start..i].iter().collect();
                if let Some(nag) = tok.strip_prefix('$') {
                    if let Ok(k) = nag.parse::<u32>() {
                        let g = nag_glyph(k);
                        if !g.is_empty() {
                            tree.nodes[cur].glyph = g.to_string();
                        }
                    }
                    continue;
                }
                if matches!(tok.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*") {
                    continue;
                }
                // Drop the move number ("12." / "12...Nf6"), then accept castling written with zeros.
                let tok = tok.rsplit('.').next().unwrap_or("").replace("0-0-0", "O-O-O").replace("0-0", "O-O");
                if tok.is_empty() || tok.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let glyph: String = tok.chars().rev().take_while(|c| *c == '!' || *c == '?').collect::<Vec<_>>().into_iter().rev().collect();
                let san_txt = tok.trim_end_matches(['!', '?']);
                if san_txt.is_empty() || san_txt == "--" || san_txt == "Z0" {
                    continue;
                }
                let san: SanPlus = san_txt
                    .parse()
                    .map_err(|_| format!("Could not read the move \"{san_txt}\" in the PGN."))?;
                let m = san
                    .san
                    .to_move(&tree.nodes[cur].pos)
                    .map_err(|_| format!("The move \"{san_txt}\" is not legal there."))?;
                cur = tree.play(cur, m);
                if !glyph.is_empty() {
                    tree.nodes[cur].glyph = glyph;
                }
            }
        }
    }
    Ok(tree)
}

fn write_move(tree: &Tree, id: usize, force_number: bool, out: &mut Vec<String>) {
    let node = &tree.nodes[id];
    let parent = node.parent.unwrap_or(0);
    if let Some(num) = move_number(&tree.nodes[parent].pos, force_number) {
        out.push(num);
    }
    out.push(format!("{}{}", node.san, node.glyph));
    let comment = comment_with_shapes(node);
    if !comment.is_empty() {
        out.push(format!("{{ {comment} }}"));
    }
}

/// The comment with the drawings in Lichess's `[%csl …]` / `[%cal …]` form.
fn comment_with_shapes(node: &Node) -> String {
    let mut out = node.comment.replace('}', ")");
    for (name, arrows) in [("csl", false), ("cal", true)] {
        let items: Vec<String> = node
            .shapes
            .iter()
            .filter(|s| s.to.is_some() == arrows)
            .map(|s| format!("{}{}{}", s.color, s.from, s.to.map(|t| t.to_string()).unwrap_or_default()))
            .collect();
        if !items.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!("[%{name} {}]", items.join(",")));
        }
    }
    out
}

/// Writes the moves after `parent` (main continuation, its variations, then onwards).
fn write_children(tree: &Tree, parent: usize, force_number: bool, out: &mut Vec<String>) {
    let ch = &tree.nodes[parent].children;
    let Some(&main) = ch.first() else { return };
    write_move(tree, main, force_number, out);
    for &v in &ch[1..] {
        out.push("(".into());
        write_move(tree, v, true, out);
        write_children(tree, v, !tree.nodes[v].comment.is_empty(), out);
        out.push(")".into());
    }
    let force = ch.len() > 1 || !tree.nodes[main].comment.is_empty();
    write_children(tree, main, force, out);
}

/// The whole tree as PGN, with variations and comments.
pub fn write_pgn(tree: &Tree) -> String {
    let mut headers: Vec<(String, String)> =
        tree.headers.iter().filter(|(k, _)| k != "FEN" && k != "SetUp").cloned().collect();
    for (k, v) in [("Event", "Analysis"), ("Site", "Patzer"), ("Result", "*")] {
        if !headers.iter().any(|(hk, _)| hk == k) {
            headers.push((k.into(), v.into()));
        }
    }
    let start = tree.root_pos();
    if *start != Chess::default() {
        headers.push(("SetUp".into(), "1".into()));
        headers.push(("FEN".into(), fen_of(start)));
    }
    let mut out = String::new();
    for (k, v) in &headers {
        out.push_str(&format!("[{k} \"{}\"]\n", v.replace('"', "'")));
    }
    out.push('\n');
    let mut toks = Vec::new();
    let lead = comment_with_shapes(&tree.nodes[0]);
    if !lead.is_empty() {
        toks.push(format!("{{ {lead} }}"));
    }
    write_children(tree, 0, true, &mut toks);
    let result = tree.header("Result").unwrap_or("*").to_string();
    toks.push(result);
    // Join, with no space inside parentheses.
    let mut line = String::new();
    for t in toks {
        if !(line.is_empty() || line.ends_with('(') || t == ")") {
            line.push(' ');
        }
        line.push_str(&t);
    }
    out.push_str(&line);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTERS: &str = r#"{"white":1927,"draws":5215,"black":1469,"moves":[{"uci":"c6d5","san":"cxd5","averageRating":2412,"white":1927,"draws":5215,"black":1468,"game":null,"opening":null},{"uci":"g8f6","san":"Nf6","averageRating":2515,"white":0,"draws":0,"black":1,"game":{"id":"1EErB5jc","url":"/import/master/1EErB5jc/white","winner":"black","black":{"name":"Dobrov, Vladimir","rating":2515},"white":{"name":"Drozdovskij, Yuri","rating":2509},"year":2006,"month":"2006-01"},"opening":{"eco":"D06","name":"Queen's Gambit Declined: Marshall Defense, Tan Gambit"}}],"topGames":[{"uci":"c6d5","id":"kN6d9l2i","url":"/import/master/kN6d9l2i/white","winner":"black","black":{"name":"Anand, V.","rating":2785},"white":{"name":"Carlsen, M.","rating":2881},"year":2014,"month":"2014-06"},{"uci":"c6d5","id":"VpWYyv3g","url":"/import/master/VpWYyv3g/white","winner":null,"black":{"name":"Carlsen, M.","rating":2881},"white":{"name":"Anand, V.","rating":2792},"year":2014}],"opening":{"eco":"D10","name":"Slav Defense: Exchange Variation"}}"#;

    const PLAYER: &str = r#"{"white":366,"draws":23,"black":279,"moves":[{"uci":"c2c4","san":"c4","averageOpponentRating":1695,"performance":1744,"white":361,"draws":23,"black":272,"game":null,"opening":{"eco":"D06","name":"Queen's Gambit"}}],"recentGames":[{"uci":"c2c4","id":"KYi3pK8X","winner":"white","speed":"blitz","mode":"rated","black":{"name":"x","rating":1700},"white":{"name":"revoof","rating":1650},"year":2022,"month":"2022-03"}],"opening":null,"queuePosition":0}"#;

    const TB: &str = r#"{"checkmate":false,"stalemate":false,"variant_win":false,"variant_loss":false,"insufficient_material":false,"dtz":1,"precise_dtz":1,"dtm":17,"dtw":null,"dtc":null,"category":"win","moves":[{"uci":"h7h8q","san":"h8=Q+","zeroing":true,"conversion":true,"checkmate":false,"stalemate":false,"variant_win":false,"variant_loss":false,"insufficient_material":false,"dtz":-2,"precise_dtz":-2,"dtm":-16,"dtw":null,"dtc":null,"category":"loss"},{"uci":"g7g8","san":"Kg8","zeroing":false,"conversion":false,"checkmate":false,"stalemate":false,"variant_win":false,"variant_loss":false,"insufficient_material":false,"dtz":0,"precise_dtz":0,"dtm":0,"dtw":null,"dtc":null,"category":"draw"}]}"#;

    const CLOUD: &str = r#"{"fen":"r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3","knodes":203656,"depth":60,"pvs":[{"moves":"g8f6 e1h1 f6e4 f1e1 e4d6 f3e5 c6e5 e1e5 f8e7 b5f1","cp":18},{"moves":"a7a6 b5a4 g8f6 e1h1 f8e7 f1e1 b7b5 a4b3 e8h8 a2a4","cp":19}]}"#;

    const STUDY_PGN: &str = "[Event \"Example study: Chapter 1\"]\n[Date \"2026.12.02\"]\n[Result \"*\"]\n[ChapterName \"Chapter 1\"]\n[Orientation \"white\"]\n\n *\n\n\n[Event \"Opera game\"]\n[White \"Paul Morphy\"]\n[Black \"Duke Karl / Count Isouard\"]\n[Result \"1-0\"]\n[ChapterName \"Paul Morphy - Duke Karl / Count Isouard\"]\n\n1. e4 e5 2. Nf3 d6 3. d4 Bg4 4. dxe5 Bxf3 5. Qxf3 dxe5 6. Bc4 Nf6 7. Qb3 Qe7 8. Nc3 c6 9. Bg5 b5 10. Nxb5 cxb5 11. Bxb5+ Nbd7 12. O-O-O Rd8 13. Rxd7 Rxd7 14. Rd1 Qe6 15. Bxd7+ Nxd7 16. Qb8+ Nxb8 17. Rd8# { 1-0 White wins. } 1-0\n\n\n[Event \"Scholar's mate\"]\n[ChapterName \"Alice - Bob\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# { 1-0 White wins. } 1-0\n";

    #[test]
    fn parses_masters_explorer() {
        let e = parse_explorer(&serde_json::from_str(MASTERS).unwrap());
        assert_eq!((e.white, e.draws, e.black), (1927, 5215, 1469));
        assert_eq!(e.moves.len(), 2);
        assert_eq!(e.moves[0].san, "cxd5");
        assert_eq!(e.moves[0].rating, 2412);
        assert_eq!(e.moves[0].total(), 1927 + 5215 + 1468);
        assert_eq!(e.top_games.len(), 2);
        assert_eq!(e.top_games[0].white, "Carlsen, M.");
        assert_eq!(e.top_games[0].winner, Some(Color::Black));
        assert_eq!(e.top_games[1].winner, None);
        assert_eq!(e.top_games[1].date, "2014");
        assert_eq!(e.opening.as_ref().unwrap().0, "D10");
    }

    #[test]
    fn parses_player_explorer() {
        let e = parse_explorer(&serde_json::from_str(PLAYER).unwrap());
        assert_eq!(e.moves[0].rating, 1695);
        assert_eq!(e.moves[0].performance, Some(1744));
        assert_eq!(e.recent_games[0].id, "KYi3pK8X");
        assert!(e.opening.is_none());
    }

    #[test]
    fn parses_tablebase() {
        let t = parse_tablebase(&serde_json::from_str(TB).unwrap());
        assert_eq!(t.category, "win");
        assert_eq!(t.dtm, Some(17));
        assert_eq!(t.moves.len(), 2);
        assert_eq!(t.moves[0].san, "h8=Q+");
        assert_eq!(flip_category(&t.moves[0].category), "win");
        assert_eq!(category_words(flip_category(&t.moves[1].category)), "Draw");
    }

    #[test]
    fn parses_cloud_eval() {
        let c = parse_cloud_eval(&serde_json::from_str(CLOUD).unwrap()).unwrap();
        assert_eq!(c.depth, 60);
        assert_eq!(c.lines.len(), 2);
        assert_eq!(c.lines[0].eval, Eval::Cp(18));
        assert_eq!(c.lines[0].pv[0], "g8f6");
        let m = parse_cloud_eval(&serde_json::from_str(r#"{"depth":30,"knodes":1,"pvs":[{"moves":"a1a8","mate":-2}]}"#).unwrap()).unwrap();
        assert_eq!(m.lines[0].eval, Eval::Mate(-2));
    }

    #[test]
    fn parses_studies() {
        let v = serde_json::from_str(r#"{ "id": "017CdenL", "name": "Example study", "createdAt": 1796185174559, "updatedAt": 1796185174575, "topics": [] }"#).unwrap();
        let s = parse_study_meta(&v).unwrap();
        assert_eq!(s.id, "017CdenL");
        assert_eq!(s.name, "Example study");
        let games = split_pgn_games(STUDY_PGN);
        assert_eq!(games.len(), 3);
        assert_eq!(pgn_header(&games[1], "ChapterName").unwrap(), "Paul Morphy - Duke Karl / Count Isouard");
        let t = parse_pgn_tree(&games[1]).unwrap();
        assert_eq!(t.mainline_len(), 33);
        let end = t.line_end(0);
        assert_eq!(t.nodes[end].comment, "1-0 White wins.");
        assert!(t.nodes[end].pos.is_checkmate());
        let empty = parse_pgn_tree(&games[0]).unwrap();
        assert_eq!(empty.mainline_len(), 0);
        let r = parse_import_result(&serde_json::from_str(r#"{"chapters":[{"id":"pKh7rOQF","name":"Paul Morphy - Duke Karl / Count Isouard","players":[{"name":"Paul Morphy"},{"name":"Duke Karl / Count Isouard"}],"status":"1-0"}],"error":null}"#).unwrap());
        assert_eq!(r, vec!["Paul Morphy - Duke Karl / Count Isouard".to_string()]);
    }

    #[test]
    fn study_ids() {
        assert_eq!(study_id_from("https://lichess.org/study/017CdenL/eX7uui3Z").as_deref(), Some("017CdenL"));
        assert_eq!(study_id_from("017CdenL").as_deref(), Some("017CdenL"));
        assert_eq!(study_id_from("magnus"), None);
    }

    #[test]
    fn variations_round_trip() {
        let pgn = "[Event \"Test\"]\n\n1. e4 e5 (1... c5 2. Nf3 (2. c3 d5) 2... d6) 2. Nf3 { [%cal Gg1f3,Rd8h4] [%csl Ge5] Main idea } Nc6 $1 3. Bb5!? *";
        let t = parse_pgn_tree(pgn).unwrap();
        assert_eq!(t.mainline_len(), 5);
        let e4 = t.nodes[0].children[0];
        assert_eq!(t.nodes[e4].children.len(), 2);
        let nf3 = t.mainline_at(3);
        assert_eq!(t.nodes[nf3].comment, "Main idea");
        assert_eq!(t.nodes[nf3].shapes.len(), 3);
        assert_eq!(t.nodes[t.mainline_at(4)].glyph, "!");
        assert_eq!(t.nodes[t.mainline_at(5)].glyph, "!?");
        let out = write_pgn(&t);
        assert!(out.contains("1. e4 e5 (1... c5 2. Nf3 (2. c3 d5) 2... d6) 2. Nf3 { Main idea [%csl Ge5] [%cal Gg1f3,Rd8h4] } 2... Nc6! 3. Bb5!? *"), "{out}");
        let again = parse_pgn_tree(&out).unwrap();
        assert_eq!(again.nodes.len(), t.nodes.len());
        assert_eq!(again.nodes[again.mainline_at(3)].shapes.len(), 3);
    }

    #[test]
    fn awkward_pgn() {
        // A stray brace must not hang the reader.
        assert_eq!(parse_pgn_tree("1. e4 } e5 *").unwrap().mainline_len(), 2);
        let castle = "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4.0-0 *";
        assert_eq!(parse_pgn_tree(castle).unwrap().mainline_len(), 7);
        let wrapped = "[Event \"A\"]\n\n1. e4 {\n[%clk 0:03:00] } e5 *\n\n[Event \"B\"]\n\n1. d4 *\n";
        assert_eq!(split_pgn_games(wrapped).len(), 2);
    }

    #[test]
    fn tree_edits() {
        let mut t = Tree::new(Chess::default());
        let pos = Chess::default();
        let e4 = "e2e4".parse::<UciMove>().unwrap().to_move(&pos).unwrap();
        let d4 = "d2d4".parse::<UciMove>().unwrap().to_move(&pos).unwrap();
        let a = t.play(0, e4);
        let b = t.play(0, d4);
        assert_eq!(t.play(0, e4), a);
        assert_eq!(t.nodes[0].children, vec![a, b]);
        assert!(!t.on_mainline(b));
        t.promote(b);
        assert_eq!(t.nodes[0].children, vec![b, a]);
        assert_eq!(t.path_uci(b), vec!["d2d4".to_string()]);
        assert_eq!(t.delete(b), 0);
        assert_eq!(t.nodes[0].children, vec![a]);
    }

    #[test]
    fn fen_start_position() {
        let pgn = "[FEN \"4k3/6KP/8/8/8/8/7p/8 w - - 0 1\"]\n[SetUp \"1\"]\n\n1. h8=Q+ Kd7 *";
        let t = parse_pgn_tree(pgn).unwrap();
        assert_eq!(t.mainline_len(), 2);
        assert!(tablebase_covers(t.root_pos()));
        let out = write_pgn(&t);
        assert!(out.contains("[FEN \"4k3/6KP/8/8/8/8/7p/8 w - - 0 1\"]"));
        assert!(parse_fen("not a fen").is_err());
    }

    #[test]
    #[ignore]
    fn live_masters_and_tablebase() {
        let e = fetch_explorer(&ExpSource::Masters, &fen_of(&Chess::default()), &["e2e4".into()], None).unwrap();
        assert!(!e.moves.is_empty());
        let t = fetch_tablebase("4k3/6KP/8/8/8/8/7p/8 w - - 0 1").unwrap();
        assert_eq!(t.category, "win");
        let c = fetch_cloud_eval(&fen_of(&Chess::default()), 2).unwrap().unwrap();
        assert!(!c.lines.is_empty());
        let pgn = masters_pgn("aAbqI4ey", None).unwrap();
        assert!(parse_pgn_tree(&pgn).unwrap().mainline_len() > 10);
    }
}
