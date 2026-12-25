//! Users, following, messages, teams.

use crate::lichess::{get_json, get_ndjson, percent_encode, post, s};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn u64_of(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn i64_of(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn f64_of(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn bool_of(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// A username safe to put in a URL path.
fn path_name(name: &str) -> String {
    percent_encode(name.trim())
}

/// Days since 1970-01-01 for a civil date (month 1..=12).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Plain-word name of a Lichess rating category.
pub fn perf_label(key: &str) -> String {
    match key {
        "ultraBullet" => "UltraBullet",
        "bullet" => "Bullet",
        "blitz" => "Blitz",
        "rapid" => "Rapid",
        "classical" => "Classical",
        "correspondence" => "Correspondence",
        "chess960" => "Chess960",
        "kingOfTheHill" => "King of the Hill",
        "threeCheck" => "Three-check",
        "antichess" => "Antichess",
        "atomic" => "Atomic",
        "horde" => "Horde",
        "racingKings" => "Racing Kings",
        "crazyhouse" => "Crazyhouse",
        "puzzle" | "puzzles" => "Puzzles",
        "storm" => "Puzzle Storm",
        "racer" => "Puzzle Racer",
        "streak" => "Puzzle Streak",
        other => return other.to_string(),
    }
    .to_string()
}

/// Rating categories in the order Lichess shows them.
pub const PERF_ORDER: [&str; 18] = [
    "bullet",
    "blitz",
    "rapid",
    "classical",
    "correspondence",
    "ultraBullet",
    "puzzle",
    "chess960",
    "kingOfTheHill",
    "threeCheck",
    "antichess",
    "atomic",
    "horde",
    "racingKings",
    "crazyhouse",
    "storm",
    "racer",
    "streak",
];

fn perf_rank(key: &str) -> usize {
    PERF_ORDER.iter().position(|k| *k == key).unwrap_or(PERF_ORDER.len())
}

// ---------------------------------------------------------------------------
// Users
// ---------------------------------------------------------------------------

/// A user in a list, with live status when known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserLite {
    pub id: String,
    pub name: String,
    pub title: String,
    pub online: bool,
    pub playing: bool,
}

pub fn parse_user_lite(v: &Value) -> Option<UserLite> {
    let name = [s(v, "name"), s(v, "username")].into_iter().find(|n| !n.is_empty())?;
    let id = s(v, "id");
    Some(UserLite {
        id: if id.is_empty() { name.to_lowercase() } else { id },
        name,
        title: s(v, "title"),
        online: bool_of(v, "online"),
        playing: bool_of(v, "playing") || v.get("playingId").is_some(),
    })
}

/// `{"result":[...]}` from the autocomplete endpoint.
pub fn parse_autocomplete(v: &Value) -> Vec<UserLite> {
    v.get("result")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(parse_user_lite).collect())
        .unwrap_or_default()
}

/// Players whose name starts with `term` (at least 3 letters).
pub fn autocomplete(term: &str, token: Option<&str>) -> Result<Vec<UserLite>, String> {
    let term = term.trim();
    if term.len() < 3 {
        return Ok(Vec::new());
    }
    let v = get_json(&format!("/api/player/autocomplete?term={}&object=true", percent_encode(term)), token)?;
    Ok(parse_autocomplete(&v))
}

pub fn parse_status(v: &Value) -> Vec<UserLite> {
    v.as_array().map(|a| a.iter().filter_map(parse_user_lite).collect()).unwrap_or_default()
}

/// Online / playing status of up to a few hundred users (asked 100 at a time).
pub fn users_status(ids: &[String]) -> Result<Vec<UserLite>, String> {
    let mut out = Vec::new();
    for chunk in ids.chunks(100) {
        let list = chunk.iter().map(|i| percent_encode(i)).collect::<Vec<_>>().join(",");
        out.extend(parse_status(&get_json(&format!("/api/users/status?ids={list}"), None)?));
    }
    Ok(out)
}

/// One rating category of a profile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PerfRating {
    pub key: String,
    pub rating: u32,
    pub games: u32,
    pub prov: bool,
    pub prog: i32,
    /// Puzzle Storm / Racer / Streak: best score and number of runs (no rating).
    pub score: Option<(u32, u32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub title: String,
    pub real_name: String,
    pub bio: String,
    pub flag: String,
    pub location: String,
    pub links: String,
    pub fide: u32,
    pub patron: bool,
    pub verified: bool,
    pub disabled: bool,
    pub tos_violation: bool,
    /// Unix milliseconds.
    pub created_at: i64,
    pub seen_at: i64,
    pub play_time_s: u64,
    pub perfs: Vec<PerfRating>,
    pub games_all: u32,
    pub games_rated: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    /// Link to the game being played right now.
    pub playing_url: String,
    pub followable: bool,
    /// Known only when signed in.
    pub following: Option<bool>,
    pub blocking: bool,
    pub streaming: bool,
}

pub fn parse_profile(v: &Value) -> Profile {
    let profile = v.get("profile").cloned().unwrap_or(Value::Null);
    let count = v.get("count").cloned().unwrap_or(Value::Null);
    let mut perfs: Vec<PerfRating> = v
        .get("perfs")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(k, p)| {
                    if p.get("runs").is_some() {
                        let runs = u64_of(p, "runs") as u32;
                        if runs == 0 {
                            return None;
                        }
                        return Some(PerfRating {
                            key: k.clone(),
                            score: Some((u64_of(p, "score") as u32, runs)),
                            ..Default::default()
                        });
                    }
                    let games = u64_of(p, "games") as u32;
                    if games == 0 {
                        return None;
                    }
                    Some(PerfRating {
                        key: k.clone(),
                        rating: u64_of(p, "rating") as u32,
                        games,
                        prov: bool_of(p, "prov"),
                        prog: i64_of(p, "prog") as i32,
                        score: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    perfs.sort_by_key(|p| perf_rank(&p.key));
    let flag = [s(&profile, "flag"), s(&profile, "country")].into_iter().find(|f| !f.is_empty()).unwrap_or_default();
    Profile {
        id: s(v, "id"),
        name: s(v, "username"),
        title: s(v, "title"),
        real_name: [s(&profile, "realName"), format!("{} {}", s(&profile, "firstName"), s(&profile, "lastName"))]
            .into_iter()
            .map(|n| n.trim().to_string())
            .find(|n| !n.is_empty())
            .unwrap_or_default(),
        bio: s(&profile, "bio"),
        flag,
        location: s(&profile, "location"),
        links: s(&profile, "links"),
        fide: u64_of(&profile, "fideRating") as u32,
        patron: bool_of(v, "patron"),
        verified: bool_of(v, "verified"),
        disabled: bool_of(v, "disabled"),
        tos_violation: bool_of(v, "tosViolation"),
        created_at: i64_of(v, "createdAt"),
        seen_at: i64_of(v, "seenAt"),
        play_time_s: v.get("playTime").map(|p| u64_of(p, "total")).unwrap_or(0),
        perfs,
        games_all: u64_of(&count, "all") as u32,
        games_rated: u64_of(&count, "rated") as u32,
        wins: u64_of(&count, "win") as u32,
        losses: u64_of(&count, "loss") as u32,
        draws: u64_of(&count, "draw") as u32,
        playing_url: s(v, "playing"),
        followable: bool_of(v, "followable"),
        following: v.get("following").and_then(Value::as_bool),
        blocking: bool_of(v, "blocking"),
        streaming: v.get("streamer").is_some() && bool_of(v, "streaming"),
    }
}

pub fn fetch_profile(name: &str, token: Option<&str>) -> Result<Profile, String> {
    let v = get_json(&format!("/api/user/{}", path_name(name)), token).map_err(|e| {
        if e.contains("404") || e.to_lowercase().contains("not found") { format!("No Lichess player called {}.", name.trim()) } else { e }
    })?;
    let p = parse_profile(&v);
    if p.name.is_empty() {
        return Err(format!("No Lichess player called {}.", name.trim()));
    }
    Ok(p)
}

// ----- rating history ------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct RatingSeries {
    /// Category key as Lichess sends it ("blitz", "puzzle", ...).
    pub name: String,
    /// (days since 1970, rating), oldest first.
    pub points: Vec<(i64, u32)>,
}

pub fn parse_rating_history(v: &Value) -> Vec<RatingSeries> {
    let Some(a) = v.as_array() else { return Vec::new() };
    a.iter()
        .filter_map(|e| {
            let points: Vec<(i64, u32)> = e
                .get("points")?
                .as_array()?
                .iter()
                .filter_map(|p| {
                    let p = p.as_array()?;
                    let n = |i: usize| p.get(i).and_then(Value::as_i64);
                    // Months count from 0 in this answer.
                    Some((days_from_civil(n(0)?, n(1)? + 1, n(2)?), n(3)? as u32))
                })
                .collect();
            (!points.is_empty()).then(|| RatingSeries { name: s(e, "name"), points })
        })
        .collect()
}

pub fn rating_history(name: &str) -> Result<Vec<RatingSeries>, String> {
    Ok(parse_rating_history(&get_json(&format!("/api/user/{}/rating-history", path_name(name)), None)?))
}

// ----- activity --------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ActivityDay {
    /// Unix milliseconds at the start of the day.
    pub start: i64,
    pub lines: Vec<String>,
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn score_words(sc: &Value) -> (u64, String) {
    let (w, l, d) = (u64_of(sc, "win"), u64_of(sc, "loss"), u64_of(sc, "draw"));
    let mut parts = Vec::new();
    if w > 0 {
        parts.push(plural(w, "win", "wins"));
    }
    if l > 0 {
        parts.push(plural(l, "loss", "losses"));
    }
    if d > 0 {
        parts.push(plural(d, "draw", "draws"));
    }
    let rp = sc.get("rp").map(|rp| (i64_of(rp, "before"), i64_of(rp, "after")));
    let mut text = parts.join(", ");
    if let Some((b, a)) = rp {
        if a != 0 {
            let diff = a - b;
            text.push_str(&format!(" (rating {a}, {}{diff})", if diff >= 0 { "+" } else { "" }));
        }
    }
    (w + l + d, text)
}

pub fn parse_activity(v: &Value) -> Vec<ActivityDay> {
    let Some(a) = v.as_array() else { return Vec::new() };
    a.iter()
        .map(|day| {
            let mut lines = Vec::new();
            if let Some(g) = day.get("games").and_then(Value::as_object) {
                let mut keys: Vec<&String> = g.keys().collect();
                keys.sort_by_key(|k| perf_rank(k));
                for k in keys {
                    let (n, text) = score_words(&g[k]);
                    lines.push(format!("Played {} of {}: {text}", plural(n, "game", "games"), perf_label(k)));
                }
            }
            if let Some(sc) = day.get("puzzles").and_then(|p| p.get("score")) {
                let (n, text) = score_words(sc);
                lines.push(format!("Solved puzzles: {} tried, {text}", n));
            }
            for (k, label) in [("storm", "Puzzle Storm"), ("racer", "Puzzle Racer"), ("streak", "Puzzle Streak")] {
                if let Some(x) = day.get(k) {
                    lines.push(format!(
                        "{label}: best score {} in {}",
                        u64_of(x, "score"),
                        plural(u64_of(x, "runs"), "run", "runs")
                    ));
                }
            }
            if let Some(t) = day.get("tournaments") {
                let best = t.get("best").and_then(Value::as_array).cloned().unwrap_or_default();
                if best.is_empty() {
                    lines.push(format!("Played in {}", plural(u64_of(t, "nb"), "tournament", "tournaments")));
                }
                for b in best {
                    let name = b.get("tournament").map(|t| s(t, "name")).unwrap_or_default();
                    lines.push(format!(
                        "Ranked #{} (top {}%) in {name}, {}",
                        u64_of(&b, "rank"),
                        u64_of(&b, "rankPercent").max(1),
                        plural(u64_of(&b, "nbGames"), "game", "games")
                    ));
                }
            }
            if let Some(c) = day.get("correspondenceMoves") {
                lines.push(format!(
                    "Played {} in {}",
                    plural(u64_of(c, "nb"), "correspondence move", "correspondence moves"),
                    plural(c.get("games").and_then(Value::as_array).map_or(0, |g| g.len() as u64), "game", "games")
                ));
            }
            if let Some(c) = day.get("correspondenceEnds").and_then(|c| c.get("correspondence")) {
                if let Some(sc) = c.get("score") {
                    let (n, text) = score_words(sc);
                    lines.push(format!("Finished {}: {text}", plural(n, "correspondence game", "correspondence games")));
                }
            }
            if let Some(p) = day.get("practice").and_then(Value::as_array) {
                for x in p {
                    lines.push(format!("Practised {} ({})", s(x, "name"), plural(u64_of(x, "nbPositions"), "position", "positions")));
                }
            }
            if let Some(f) = day.get("follows") {
                for (k, verb) in [("in", "Gained"), ("out", "Started following")] {
                    if let Some(x) = f.get(k) {
                        let ids = x.get("ids").and_then(Value::as_array).cloned().unwrap_or_default();
                        let n = u64_of(x, "nb").max(ids.len() as u64);
                        if n == 0 {
                            continue;
                        }
                        if k == "in" {
                            lines.push(format!("{verb} {}", plural(n, "new follower", "new followers")));
                        } else {
                            let names: Vec<String> = ids.iter().filter_map(|i| i.as_str().map(str::to_string)).take(5).collect();
                            let more = if n as usize > names.len() { format!(" and {} more", n as usize - names.len()) } else { String::new() };
                            lines.push(format!("{verb} {}{more}", names.join(", ")));
                        }
                    }
                }
            }
            if let Some(st) = day.get("studies").and_then(Value::as_array) {
                for x in st {
                    lines.push(format!("Created the study {}", s(x, "name")));
                }
            }
            if let Some(t) = day.get("teams").and_then(Value::as_array) {
                for x in t {
                    lines.push(format!("Joined the team {}", s(x, "name")));
                }
            }
            if let Some(p) = day.get("posts").and_then(Value::as_array) {
                for x in p {
                    lines.push(format!("Posted in the forum topic {}", s(x, "topicName")));
                }
            }
            if let Some(si) = day.get("simuls").and_then(Value::as_array) {
                lines.push(format!("Took part in {}", plural(si.len() as u64, "simul", "simuls")));
            }
            if let Some(p) = day.get("patron") {
                lines.push(format!("Supported Lichess for {}", plural(u64_of(p, "months"), "month", "months")));
            }
            if bool_of(day, "stream") {
                lines.push("Streamed on Lichess".into());
            }
            ActivityDay { start: day.get("interval").map(|i| i64_of(i, "start")).unwrap_or(0), lines }
        })
        .filter(|d| !d.lines.is_empty())
        .collect()
}

pub fn activity(name: &str) -> Result<Vec<ActivityDay>, String> {
    Ok(parse_activity(&get_json(&format!("/api/user/{}/activity", path_name(name)), None)?))
}

// ----- crosstable --------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crosstable {
    pub me: f64,
    pub them: f64,
    pub games: u32,
}

pub fn parse_crosstable(v: &Value, me: &str, them: &str) -> Crosstable {
    let users = v.get("users").cloned().unwrap_or(Value::Null);
    Crosstable {
        me: f64_of(&users, &me.to_lowercase()),
        them: f64_of(&users, &them.to_lowercase()),
        games: u64_of(v, "nbGames") as u32,
    }
}

pub fn crosstable(me: &str, them: &str) -> Result<Crosstable, String> {
    let v = get_json(&format!("/api/crosstable/{}/{}", path_name(me), path_name(them)), None)?;
    Ok(parse_crosstable(&v, me, them))
}

// ----- signed-in actions ------------------------------------------------------------

pub fn set_follow(token: &str, name: &str, follow: bool) -> Result<(), String> {
    let verb = if follow { "follow" } else { "unfollow" };
    post(token, &format!("/api/rel/{verb}/{}", path_name(name)), &[]).map(|_| ())
}

/// Players the signed-in user follows, sorted by name.
pub fn following(token: &str) -> Result<Vec<UserLite>, String> {
    let mut list: Vec<UserLite> =
        get_ndjson("/api/rel/following", Some(token), 1000)?.iter().filter_map(parse_user_lite).collect();
    list.sort_by_key(|u| u.name.to_lowercase());
    Ok(list)
}

/// `following()` plus who is online right now.
pub fn following_with_status(token: &str) -> Result<Vec<UserLite>, String> {
    let mut list = following(token)?;
    let ids: Vec<String> = list.iter().map(|u| u.id.clone()).collect();
    if let Ok(st) = users_status(&ids) {
        merge_status(&mut list, &st);
    }
    // Online players first.
    list.sort_by_key(|u| (!u.playing, !u.online, u.name.to_lowercase()));
    Ok(list)
}

pub fn merge_status(list: &mut [UserLite], status: &[UserLite]) {
    for u in list.iter_mut() {
        if let Some(st) = status.iter().find(|s| s.id == u.id) {
            u.online = st.online;
            u.playing = st.playing;
            if u.title.is_empty() {
                u.title = st.title.clone();
            }
        }
    }
}

pub fn send_message(token: &str, name: &str, text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type a message first.".into());
    }
    post(token, &format!("/inbox/{}", path_name(name)), &[("text", text)]).map(|_| ())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub text: String,
    /// Unix milliseconds.
    pub date: i64,
}

pub fn parse_notes(v: &Value) -> Vec<Note> {
    v.as_array()
        .map(|a| a.iter().map(|n| Note { text: s(n, "text"), date: i64_of(n, "date") }).filter(|n| !n.text.is_empty()).collect())
        .unwrap_or_default()
}

pub fn notes(token: &str, name: &str) -> Result<Vec<Note>, String> {
    Ok(parse_notes(&get_json(&format!("/api/user/{}/note", path_name(name)), Some(token))?))
}

pub fn add_note(token: &str, name: &str, text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type a note first.".into());
    }
    post(token, &format!("/api/user/{}/note", path_name(name)), &[("text", text)]).map(|_| ())
}

// ---------------------------------------------------------------------------
// Teams
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Anyone may join without a request.
    pub open: bool,
    pub members: u64,
    pub leaders: Vec<String>,
    /// Known only when signed in.
    pub joined: Option<bool>,
    pub requested: bool,
}

pub fn parse_team(v: &Value) -> Option<Team> {
    let id = s(v, "id");
    if id.is_empty() {
        return None;
    }
    let mut leaders: Vec<String> = v
        .get("leaders")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|l| s(l, "name")).filter(|n| !n.is_empty()).collect())
        .unwrap_or_default();
    if leaders.is_empty() {
        if let Some(l) = v.get("leader") {
            leaders.push(s(l, "name"));
        }
    }
    Some(Team {
        id,
        name: s(v, "name"),
        description: s(v, "description").replace("\r\n", "\n"),
        open: bool_of(v, "open"),
        members: u64_of(v, "nbMembers"),
        leaders,
        joined: v.get("joined").and_then(Value::as_bool),
        requested: bool_of(v, "requested"),
    })
}

pub fn parse_team_list(v: &Value) -> Vec<Team> {
    let arr = v.get("currentPageResults").or(Some(v)).and_then(Value::as_array);
    arr.map(|a| a.iter().filter_map(parse_team).collect()).unwrap_or_default()
}

/// Teams a player belongs to. Lichess asks for a sign-in for this.
pub fn teams_of(name: &str, token: Option<&str>) -> Result<Vec<Team>, String> {
    Ok(parse_team_list(&get_json(&format!("/api/team/of/{}", path_name(name)), token)?))
}

pub fn search_teams(text: &str) -> Result<Vec<Team>, String> {
    let text = text.trim();
    let path = if text.is_empty() { "/api/team/all".to_string() } else { format!("/api/team/search?text={}", percent_encode(text)) };
    Ok(parse_team_list(&get_json(&path, None)?))
}

pub fn team(id: &str, token: Option<&str>) -> Result<Team, String> {
    parse_team(&get_json(&format!("/api/team/{}", path_name(id)), token)?).ok_or_else(|| "Lichess did not send this team.".into())
}

/// Newest members first (at most `max`).
pub fn team_members(id: &str, max: usize) -> Result<Vec<UserLite>, String> {
    Ok(get_ndjson(&format!("/api/team/{}/users", path_name(id)), None, max)?.iter().filter_map(parse_user_lite).collect())
}

/// Ask to join a team. `message` is needed when the team reviews requests (30 letters or more).
pub fn join_team(token: &str, id: &str, message: &str, password: &str) -> Result<(), String> {
    let mut form: Vec<(&str, &str)> = Vec::new();
    if !message.trim().is_empty() {
        form.push(("message", message.trim()));
    }
    if !password.trim().is_empty() {
        form.push(("password", password.trim()));
    }
    post(token, &format!("/team/{}/join", path_name(id)), &form).map(|_| ())
}

pub fn quit_team(token: &str, id: &str) -> Result<(), String> {
    post(token, &format!("/team/{}/quit", path_name(id)), &[]).map(|_| ())
}

// ---------------------------------------------------------------------------
// Leaderboards
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leader {
    pub name: String,
    pub title: String,
    pub rating: u32,
    pub progress: i32,
}

/// (category key, top 10) in Lichess order.
pub fn parse_top10(v: &Value) -> Vec<(String, Vec<Leader>)> {
    let Some(o) = v.as_object() else { return Vec::new() };
    let mut out: Vec<(String, Vec<Leader>)> = o
        .iter()
        .map(|(k, list)| {
            let leaders = list
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|u| {
                            let p = u.get("perfs").and_then(|p| p.get(k)).cloned().unwrap_or(Value::Null);
                            Leader {
                                name: s(u, "username"),
                                title: s(u, "title"),
                                rating: u64_of(&p, "rating") as u32,
                                progress: i64_of(&p, "progress") as i32,
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            (k.clone(), leaders)
        })
        .collect();
    out.sort_by_key(|(k, _)| perf_rank(k));
    out
}

pub fn leaderboards() -> Result<Vec<(String, Vec<Leader>)>, String> {
    Ok(parse_top10(&get_json("/api/player", None)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real answers from lichess.org (trimmed) and the API documentation's examples.
    const USER: &str = r#"{"id":"mary","username":"Mary","title":"WFM","perfs":{"bullet":{"games":24,"rating":994,"rd":113,"prog":-47,"prov":true},"blitz":{"games":157,"rating":1131,"rd":45,"prog":8},"rapid":{"games":0,"rating":1500,"rd":500,"prog":0},"puzzle":{"games":415,"rating":1001,"rd":109,"prog":-20},"storm":{"runs":44,"score":33},"racer":{"runs":0,"score":0}},"flair":"activity.lichess-variant-antichess","createdAt":1790094371423,"profile":{"flag":"TR","location":"Mary City","bio":"Hello there","fideRating":1400,"links":"https://en.wikipedia.org/wiki/Voltaire"},"seenAt":1794082766658,"playTime":{"total":16969,"tv":0},"url":"https://lichess.org/@/Mary","count":{"all":2102,"rated":1681,"draw":62,"loss":1001,"win":1039,"bookmark":0,"playing":0,"import":0,"me":2},"followable":true,"following":false,"blocking":false}"#;

    #[test]
    fn parses_profile() {
        let p = parse_profile(&serde_json::from_str(USER).unwrap());
        assert_eq!(p.name, "Mary");
        assert_eq!(p.title, "WFM");
        assert_eq!(p.flag, "TR");
        assert_eq!(p.fide, 1400);
        assert_eq!(p.games_all, 2102);
        assert_eq!((p.wins, p.losses, p.draws), (1039, 1001, 62));
        assert_eq!(p.following, Some(false));
        let keys: Vec<&str> = p.perfs.iter().map(|x| x.key.as_str()).collect();
        // Unplayed categories are left out; Lichess order.
        assert_eq!(keys, ["bullet", "blitz", "puzzle", "storm"]);
        assert!(p.perfs[0].prov);
        assert_eq!(p.perfs[3].score, Some((33, 44)));
    }

    #[test]
    fn parses_autocomplete_and_status() {
        let v: Value = serde_json::from_str(r#"{"result":[{"name":"thib","id":"thib"},{"name":"Thib7","id":"thib7"}]}"#).unwrap();
        let r = parse_autocomplete(&v);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].name, "Thib7");
        let v: Value = serde_json::from_str(r#"[{"name":"thibault","flair":"symbols.transgender-flag","patron":true,"id":"thibault"},{"name":"Ana","title":"IM","id":"ana","online":true,"playing":true}]"#).unwrap();
        let st = parse_status(&v);
        assert!(!st[0].online);
        assert!(st[1].online && st[1].playing);
        let mut list = vec![UserLite { id: "ana".into(), name: "Ana".into(), ..Default::default() }];
        merge_status(&mut list, &st);
        assert!(list[0].online);
        assert_eq!(list[0].title, "IM");
    }

    #[test]
    fn parses_rating_history() {
        let v: Value = serde_json::from_str(r#"[{"name":"ultraBullet","points":[[2017,3,10,1380],[2018,5,28,1688]]},{"name":"chess960","points":[]}]"#).unwrap();
        let h = parse_rating_history(&v);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].name, "ultraBullet");
        // Month 3 means April.
        assert_eq!(h[0].points[0], (days_from_civil(2017, 4, 10), 1380));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2025, 12, 14), 20436);
    }

    #[test]
    fn parses_activity() {
        let v: Value = serde_json::from_str(r#"[{"interval":{"start":1797206400000,"end":1797292800000},"games":{"rapid":{"win":1,"loss":0,"draw":0,"rp":{"before":1822,"after":1830}}},"puzzles":{"score":{"win":1,"loss":0,"draw":0,"rp":{"before":1910,"after":1910}}},"follows":{"in":{"ids":["merowka","ganael_epl"],"nb":17}}},{"interval":{"start":1,"end":2}},{"interval":{"start":3,"end":4},"tournaments":{"nb":1,"best":[{"tournament":{"id":"x","name":"Hourly Blitz Arena"},"nbGames":7,"score":12,"rank":4,"rankPercent":3}]},"teams":[{"url":"https://lichess.org/team/coders","name":"Coders"}],"stream":true}]"#).unwrap();
        let a = parse_activity(&v);
        assert_eq!(a.len(), 2, "empty days are dropped");
        assert_eq!(a[0].lines[0], "Played 1 game of Rapid: 1 win (rating 1830, +8)");
        assert!(a[0].lines.iter().any(|l| l == "Gained 17 new followers"));
        assert_eq!(a[1].lines[0], "Ranked #4 (top 3%) in Hourly Blitz Arena, 7 games");
        assert!(a[1].lines.contains(&"Joined the team Coders".to_string()));
        assert!(a[1].lines.contains(&"Streamed on Lichess".to_string()));
    }

    #[test]
    fn parses_crosstable_and_notes() {
        let v: Value = serde_json::from_str(r#"{"users":{"drnykterstein":753.5,"rebeccaharris":459.5},"nbGames":1213}"#).unwrap();
        let c = parse_crosstable(&v, "DrNykterstein", "RebeccaHarris");
        assert_eq!(c, Crosstable { me: 753.5, them: 459.5, games: 1213 });
        let v: Value = serde_json::from_str(r#"[{"from":{"name":"Bobby","id":"bobby"},"to":{"name":"Mary","id":"mary"},"text":"this is a private note","date":1796185179213}]"#).unwrap();
        assert_eq!(parse_notes(&v), vec![Note { text: "this is a private note".into(), date: 1796185179213 }]);
    }

    #[test]
    fn parses_teams() {
        let v: Value = serde_json::from_str(r#"{"id":"lichess-swiss","name":"Lichess Swiss","description":"The official Lichess Swiss team.","open":true,"leader":{"name":"Lichess","id":"lichess"},"nbMembers":758070,"leaders":[{"name":"thibault","id":"thibault"},{"name":"Lichess","id":"lichess"}],"joined":false,"requested":false}"#).unwrap();
        let t = parse_team(&v).unwrap();
        assert_eq!(t.members, 758070);
        assert_eq!(t.leaders, ["thibault", "Lichess"]);
        assert_eq!(t.joined, Some(false));
        let page: Value = serde_json::from_str(r#"{"currentPage":1,"maxPerPage":15,"currentPageResults":[{"id":"fide","name":"FIDE","description":"x","open":true,"leader":{"name":"FIDE","id":"fide"},"nbMembers":15490}],"nbResults":1}"#).unwrap();
        let list = parse_team_list(&page);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].leaders, ["FIDE"]);
        assert_eq!(list[0].joined, None);
        let member: Value = serde_json::from_str(r#"{"name":"Elena","title":"CM","id":"elena","url":"https://lichess.org/@/Elena","joinedTeamAt":1795289858099}"#).unwrap();
        assert_eq!(parse_user_lite(&member).unwrap().title, "CM");
    }

    #[test]
    fn parses_leaderboards() {
        let v: Value = serde_json::from_str(r#"{"blitz":[{"id":"a","username":"A","perfs":{"blitz":{"rating":3100,"progress":-3}},"title":"GM"}],"bullet":[{"id":"glasnostperestroika","username":"GlasnostPerestroika","perfs":{"bullet":{"rating":3363,"progress":19}}}]}"#).unwrap();
        let t = parse_top10(&v);
        assert_eq!(t[0].0, "bullet");
        assert_eq!(t[0].1[0], Leader { name: "GlasnostPerestroika".into(), title: String::new(), rating: 3363, progress: 19 });
        assert_eq!(t[1].1[0].title, "GM");
    }

    #[test]
    #[ignore = "needs the network"]
    fn live_public_profile() {
        let p = fetch_profile("thibault", None).unwrap();
        assert_eq!(p.id, "thibault");
        // Lichess sometimes answers [] here when busy.
        rating_history("thibault").unwrap();
        assert!(!leaderboards().unwrap().is_empty());
        assert!(!autocomplete("thib", None).unwrap().is_empty());
        assert!(!search_teams("coders").unwrap().is_empty());
        assert!(!team_members("lichess-swiss", 5).unwrap().is_empty());
        activity("thibault").unwrap();
    }
}
