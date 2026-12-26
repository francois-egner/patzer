//! Arena and Swiss tournaments.

use crate::li_social::days_from_civil;
use crate::lichess::{get_json, get_ndjson, percent_encode, post, s};
use serde_json::Value;

fn u64_of(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn bool_of(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// "2026-12-14T22:00:00Z" (or with milliseconds) to Unix milliseconds.
pub fn iso_ms(t: &str) -> Option<i64> {
    let (date, time) = t.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut tt = time.split(':');
    let h: i64 = tt.next()?.parse().ok()?;
    let mi: i64 = tt.next()?.parse().ok()?;
    let sec: f64 = tt.next().unwrap_or("0").parse().ok()?;
    Some(((days_from_civil(y, m, day) * 86_400 + h * 3600 + mi * 60) as f64 * 1000.0 + sec * 1000.0) as i64)
}

/// A time that Lichess sends either as Unix milliseconds or as an ISO date.
fn ts_ms(v: &Value, key: &str) -> i64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(t)) => iso_ms(t).unwrap_or(0),
        _ => 0,
    }
}

/// Lichess speed of a clock: estimated game time is limit + 40 × increment.
pub fn speed_of(limit: u32, inc: u32) -> &'static str {
    let t = limit + 40 * inc;
    match t {
        0..30 => "ultraBullet",
        30..180 => "bullet",
        180..480 => "blitz",
        480..1500 => "rapid",
        _ => "classical",
    }
}

/// "3+2", "½+0", "0+1".
pub fn clock_text(limit: u32, inc: u32) -> String {
    let base = match limit {
        15 => "¼".to_string(),
        30 => "½".to_string(),
        45 => "¾".to_string(),
        90 => "1.5".to_string(),
        l => (l / 60).to_string(),
    };
    format!("{base}+{inc}")
}

/// The app plays through the Board API, which Lichess allows only for standard chess
/// at rapid or classical speed in tournaments.
pub fn app_can_play(limit: u32, inc: u32, variant: &str) -> bool {
    matches!(speed_of(limit, inc), "rapid" | "classical") && (variant.is_empty() || variant == "standard")
}

// ---------------------------------------------------------------------------
// Arenas
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Arena {
    pub id: String,
    pub name: String,
    pub limit: u32,
    pub inc: u32,
    pub minutes: u32,
    pub variant: String,
    pub variant_name: String,
    pub perf: String,
    pub rated: bool,
    pub players: u32,
    /// Unix milliseconds.
    pub starts_at: i64,
    pub finishes_at: i64,
    /// 10 created, 20 started, 30 finished.
    pub status: u32,
    pub winner: String,
    pub created_by: String,
    pub max_rating: u32,
}

impl Arena {
    pub fn clock(&self) -> String {
        clock_text(self.limit, self.inc)
    }
    pub fn playable_here(&self) -> bool {
        app_can_play(self.limit, self.inc, &self.variant)
    }
}

pub fn parse_arena(v: &Value) -> Option<Arena> {
    let id = s(v, "id");
    if id.is_empty() {
        return None;
    }
    let clock = v.get("clock").cloned().unwrap_or(Value::Null);
    let variant = v.get("variant").cloned().unwrap_or(Value::Null);
    let (variant_key, variant_name) = match &variant {
        Value::String(k) => (k.clone(), k.clone()),
        o => (s(o, "key"), s(o, "name")),
    };
    let status = match v.get("status") {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        Some(Value::String(t)) => match t.as_str() {
            "created" => 10,
            "started" => 20,
            _ => 30,
        },
        _ => 0,
    };
    Some(Arena {
        id,
        name: [s(v, "fullName"), s(v, "name")].into_iter().find(|n| !n.is_empty()).unwrap_or_default(),
        limit: u64_of(&clock, "limit") as u32,
        inc: u64_of(&clock, "increment") as u32,
        minutes: u64_of(v, "minutes") as u32,
        variant: variant_key,
        variant_name,
        perf: v.get("perf").map(|p| s(p, "key")).unwrap_or_default(),
        rated: bool_of(v, "rated"),
        players: u64_of(v, "nbPlayers") as u32,
        starts_at: ts_ms(v, "startsAt"),
        finishes_at: ts_ms(v, "finishesAt"),
        status,
        winner: v.get("winner").map(|w| s(w, "name")).unwrap_or_default(),
        created_by: s(v, "createdBy"),
        max_rating: v.get("maxRating").map(|m| u64_of(m, "rating") as u32).unwrap_or(0),
    })
}

#[derive(Clone, Debug, Default)]
pub struct ArenaLists {
    pub created: Vec<Arena>,
    pub started: Vec<Arena>,
    pub finished: Vec<Arena>,
}

pub fn parse_arena_lists(v: &Value) -> ArenaLists {
    let list = |k: &str| -> Vec<Arena> {
        v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(parse_arena).collect()).unwrap_or_default()
    };
    let mut l = ArenaLists { created: list("created"), started: list("started"), finished: list("finished") };
    l.created.sort_by_key(|a| a.starts_at);
    l.started.sort_by_key(|a| a.finishes_at);
    l.finished.sort_by_key(|a| -a.finishes_at);
    l
}

pub fn arena_lists() -> Result<ArenaLists, String> {
    Ok(parse_arena_lists(&get_json("/api/tournament", None)?))
}

/// One line of the standings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Standing {
    pub rank: u32,
    pub name: String,
    pub title: String,
    pub rating: u32,
    /// Arena points, or Swiss points × 2 (so halves stay whole).
    pub score: u32,
    pub sheet: String,
    pub fire: bool,
    pub performance: u32,
    pub team: String,
    pub withdraw: bool,
}

fn parse_standing(v: &Value) -> Standing {
    let sheet = v.get("sheet").cloned().unwrap_or(Value::Null);
    Standing {
        rank: u64_of(v, "rank") as u32,
        name: [s(v, "name"), s(v, "username")].into_iter().find(|n| !n.is_empty()).unwrap_or_default(),
        title: s(v, "title"),
        rating: u64_of(v, "rating") as u32,
        score: u64_of(v, "score") as u32,
        sheet: s(&sheet, "scores"),
        fire: bool_of(&sheet, "fire"),
        performance: u64_of(v, "performance") as u32,
        team: s(v, "team"),
        withdraw: bool_of(v, "withdraw"),
    }
}

/// The signed-in player's place in an arena.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArenaMe {
    pub rank: u32,
    pub withdraw: bool,
    /// The game being played in the tournament right now.
    pub game_id: String,
    pub pause_delay: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ArenaFull {
    pub arena: Arena,
    pub started: bool,
    pub finished: bool,
    pub seconds_to_start: u64,
    pub seconds_to_finish: u64,
    pub standings: Vec<Standing>,
    pub podium: Vec<Standing>,
    pub me: Option<ArenaMe>,
    /// Team battle: (team id, team name).
    pub teams: Vec<(String, String)>,
    /// Entry conditions: (text, met).
    pub conditions: Vec<(String, bool)>,
    pub accepted: bool,
    pub description: String,
    pub berserkable: bool,
    /// Password-protected (or entry-code) tournament.
    pub private: bool,
    /// Team battle: ids of the teams the signed-in user may play for.
    pub join_with: Vec<String>,
}

pub fn parse_verdicts(v: &Value) -> (Vec<(String, bool)>, bool) {
    let Some(vd) = v.get("verdicts") else { return (Vec::new(), true) };
    let list = vd
        .get("list")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|c| (s(c, "condition"), s(c, "verdict") == "ok")).collect())
        .unwrap_or_default();
    (list, vd.get("accepted").and_then(Value::as_bool).unwrap_or(true))
}

pub fn parse_arena_full(v: &Value) -> Option<ArenaFull> {
    let mut arena = parse_arena(v)?;
    // The single-arena answer has no end time.
    if arena.finishes_at == 0 && arena.starts_at > 0 {
        arena.finishes_at = arena.starts_at + i64::from(arena.minutes) * 60_000;
    }
    let standing = v.get("standing").cloned().unwrap_or(Value::Null);
    let me = v.get("me").filter(|m| m.is_object()).map(|m| ArenaMe {
        rank: u64_of(m, "rank") as u32,
        withdraw: bool_of(m, "withdraw"),
        game_id: s(m, "gameId"),
        pause_delay: u64_of(m, "pauseDelay") as u32,
    });
    let mut teams: Vec<(String, String)> = v
        .get("teamBattle")
        .and_then(|t| t.get("teams"))
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .map(|(id, n)| {
                    // Either "name" or ["name", "flair"].
                    let name = n.as_str().map(str::to_string).or_else(|| {
                        n.as_array().and_then(|a| a.first()).and_then(Value::as_str).map(str::to_string)
                    });
                    (id.clone(), name.unwrap_or_else(|| id.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    teams.sort_by_key(|t| t.1.to_lowercase());
    let (conditions, accepted) = parse_verdicts(v);
    let finished = bool_of(v, "isFinished") || arena.status == 30;
    Some(ArenaFull {
        started: bool_of(v, "isStarted") || arena.status == 20 || (finished && arena.status != 10),
        finished,
        seconds_to_start: u64_of(v, "secondsToStart"),
        seconds_to_finish: u64_of(v, "secondsToFinish"),
        standings: standing
            .get("players")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(parse_standing).collect())
            .unwrap_or_default(),
        podium: v.get("podium").and_then(Value::as_array).map(|a| a.iter().map(parse_standing).collect()).unwrap_or_default(),
        me,
        teams,
        conditions,
        accepted,
        description: s(v, "description"),
        berserkable: bool_of(v, "berserkable"),
        private: bool_of(v, "private"),
        join_with: v
            .get("teamBattle")
            .and_then(|t| t.get("joinWith"))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default(),
        arena,
    })
}

pub fn arena(id: &str, page: u32, token: Option<&str>) -> Result<ArenaFull, String> {
    let v = get_json(&format!("/api/tournament/{}?page={}", percent_encode(id), page.max(1)), token)?;
    parse_arena_full(&v).ok_or_else(|| "Lichess did not send this tournament.".into())
}

/// Join an arena. `pair_now` asks Lichess to pair the player right away in a running arena
/// (Lichess forgets that after a minute, so call again to keep waiting).
pub fn join_arena(token: &str, id: &str, password: &str, team: &str, pair_now: bool) -> Result<(), String> {
    let mut form: Vec<(&str, &str)> = Vec::new();
    if !password.trim().is_empty() {
        form.push(("password", password.trim()));
    }
    if !team.is_empty() {
        form.push(("team", team));
    }
    if pair_now {
        form.push(("pairMeAsap", "true"));
    }
    post(token, &format!("/api/tournament/{}/join", percent_encode(id)), &form).map(|_| ())
}

/// Leave an arena that has not started, or pause in a running one.
pub fn withdraw_arena(token: &str, id: &str) -> Result<(), String> {
    post(token, &format!("/api/tournament/{}/withdraw", percent_encode(id)), &[]).map(|_| ())
}

/// Arenas of a team, newest first.
pub fn team_arenas(team_id: &str, max: usize) -> Result<Vec<Arena>, String> {
    Ok(get_ndjson(&format!("/api/team/{}/arena?max={max}", percent_encode(team_id)), None, max)?
        .iter()
        .filter_map(parse_arena)
        .collect())
}

/// A tournament the user played, with how it went.
#[derive(Clone, Debug, Default)]
pub struct Played {
    pub arena: Arena,
    pub games: u32,
    pub score: u32,
    pub rank: u32,
}

pub fn parse_played(v: &Value) -> Option<Played> {
    let p = v.get("player").cloned().unwrap_or(Value::Null);
    Some(Played {
        arena: parse_arena(v.get("tournament")?)?,
        games: u64_of(&p, "games") as u32,
        score: u64_of(&p, "score") as u32,
        rank: u64_of(&p, "rank") as u32,
    })
}

pub fn played_by(user: &str, max: usize) -> Result<Vec<Played>, String> {
    Ok(get_ndjson(&format!("/api/user/{}/tournament/played?nb={max}", percent_encode(user)), None, max)?
        .iter()
        .filter_map(parse_played)
        .collect())
}

pub fn created_by(user: &str, max: usize) -> Result<Vec<Arena>, String> {
    Ok(get_ndjson(&format!("/api/user/{}/tournament/created?nb={max}", percent_encode(user)), None, max)?
        .iter()
        .filter_map(parse_arena)
        .collect())
}

// ---------------------------------------------------------------------------
// Swiss
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Swiss {
    pub id: String,
    pub name: String,
    pub limit: u32,
    pub inc: u32,
    pub variant: String,
    pub rated: bool,
    pub round: u32,
    pub rounds: u32,
    pub players: u32,
    pub ongoing: u32,
    /// "created", "started" or "finished".
    pub status: String,
    pub starts_at: i64,
    /// Seconds until the next round, when known.
    pub next_round_in: Option<u64>,
    pub created_by: String,
    pub conditions: Vec<(String, bool)>,
    pub accepted: bool,
    /// Filled in by the caller: the team that runs it.
    pub team: String,
}

impl Swiss {
    pub fn clock(&self) -> String {
        clock_text(self.limit, self.inc)
    }
    pub fn playable_here(&self) -> bool {
        // Correspondence Swiss has no clock; the Board API plays those too.
        self.limit == 0 && self.inc == 0 || app_can_play(self.limit, self.inc, &self.variant)
    }
}

pub fn parse_swiss(v: &Value) -> Option<Swiss> {
    let id = s(v, "id");
    if id.is_empty() {
        return None;
    }
    let clock = v.get("clock").cloned().unwrap_or(Value::Null);
    let (conditions, accepted) = parse_verdicts(v);
    let variant = match v.get("variant") {
        Some(Value::String(k)) => k.clone(),
        Some(o) => s(o, "key"),
        None => String::new(),
    };
    Some(Swiss {
        id,
        name: s(v, "name"),
        limit: u64_of(&clock, "limit") as u32,
        inc: u64_of(&clock, "increment") as u32,
        variant,
        rated: bool_of(v, "rated"),
        round: u64_of(v, "round") as u32,
        rounds: u64_of(v, "nbRounds") as u32,
        players: u64_of(v, "nbPlayers") as u32,
        ongoing: u64_of(v, "nbOngoing") as u32,
        status: s(v, "status"),
        starts_at: ts_ms(v, "startsAt"),
        next_round_in: v.get("nextRound").and_then(|n| n.get("in")).and_then(Value::as_u64),
        created_by: s(v, "createdBy"),
        conditions,
        accepted,
        team: String::new(),
    })
}

pub fn swiss(id: &str, token: Option<&str>) -> Result<Swiss, String> {
    parse_swiss(&get_json(&format!("/api/swiss/{}", percent_encode(id)), token)?)
        .ok_or_else(|| "Lichess did not send this tournament.".into())
}

pub fn team_swiss(team_id: &str, max: usize) -> Result<Vec<Swiss>, String> {
    Ok(get_ndjson(&format!("/api/team/{}/swiss?max={max}", percent_encode(team_id)), None, max)?
        .iter()
        .filter_map(parse_swiss)
        .map(|mut sw| {
            sw.team = team_id.to_string();
            sw
        })
        .collect())
}

/// Swiss standings: points are doubled into `score`.
pub fn parse_swiss_result(v: &Value) -> Standing {
    let mut st = parse_standing(v);
    st.score = (v.get("points").and_then(Value::as_f64).unwrap_or(0.0) * 2.0).round() as u32;
    st
}

pub fn swiss_results(id: &str, max: usize) -> Result<Vec<Standing>, String> {
    Ok(get_ndjson(&format!("/api/swiss/{}/results?nb={max}", percent_encode(id)), None, max)?
        .iter()
        .map(parse_swiss_result)
        .collect())
}

pub fn join_swiss(token: &str, id: &str, password: &str) -> Result<(), String> {
    let mut form: Vec<(&str, &str)> = Vec::new();
    if !password.trim().is_empty() {
        form.push(("password", password.trim()));
    }
    post(token, &format!("/api/swiss/{}/join", percent_encode(id)), &form).map(|_| ())
}

pub fn withdraw_swiss(token: &str, id: &str) -> Result<(), String> {
    post(token, &format!("/api/swiss/{}/withdraw", percent_encode(id)), &[]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r##"{"created":[{"id":"Cl8z2zSD","createdBy":"lichess","system":"arena","minutes":27,"clock":{"limit":60,"increment":1},"rated":true,"fullName":"≤1700 Bullet Arena","nbPlayers":0,"variant":{"key":"standard","short":"Std","name":"Standard"},"startsAt":1797287400000,"finishesAt":1797289020000,"status":10,"perf":{"key":"bullet","name":"Bullet","position":0,"icon":"T"},"secondsToStart":782,"hasMaxRating":true,"maxRating":{"rating":1700},"minRatedGames":{"nb":20},"schedule":{"freq":"hourly","speed":"bullet"}}],"started":[{"id":"YplgzhAG","createdBy":"lichess","system":"arena","minutes":117,"clock":{"limit":600,"increment":0},"rated":true,"fullName":"Four Knights Game Rapid Arena","nbPlayers":66,"variant":{"key":"standard","short":"Std","name":"Standard"},"startsAt":1797285600000,"finishesAt":1797292620000,"status":20,"perf":{"key":"rapid","name":"Rapid","position":2,"icon":"#"},"minRatedGames":{"nb":10}}],"finished":[{"id":"LojvlQOo","createdBy":"natebrady23","system":"arena","minutes":60,"clock":{"limit":300,"increment":3},"rated":false,"fullName":"Return of the BBB No. 140 Arena","nbPlayers":12,"variant":{"key":"standard","short":"Std","name":"Standard"},"startsAt":1762914600000,"finishesAt":1762918200000,"status":30,"perf":{"key":"blitz","name":"Blitz","position":1,"icon":")"},"teamMember":"bradys-blunder-buddies","winner":{"name":"Mennonite","id":"mennonite"}}]}"##;

    #[test]
    fn parses_arena_list() {
        let l = parse_arena_lists(&serde_json::from_str(LIST).unwrap());
        assert_eq!(l.created[0].max_rating, 1700);
        assert_eq!(l.created[0].clock(), "1+1");
        assert!(!l.created[0].playable_here());
        assert_eq!(l.started[0].perf, "rapid");
        assert!(l.started[0].playable_here());
        assert_eq!(l.finished[0].winner, "Mennonite");
        assert_eq!(l.finished[0].status, 30);
    }

    #[test]
    fn parses_arena_page() {
        let v: Value = serde_json::from_str(r##"{"nbPlayers":66,"duels":[],"secondsToFinish":5998,"isStarted":true,"standing":{"page":1,"players":[{"name":"andrew117","rank":1,"rating":1710,"score":6,"sheet":{"scores":"33","fire":true}},{"name":"Thot_x_Thor","flair":"activity.chess-pawn","rank":6,"rating":2184,"score":3,"sheet":{"scores":"3"}}]},"id":"YplgzhAG","createdBy":"lichess","startsAt":"2026-12-14T22:00:00Z","system":"arena","fullName":"Four Knights Game Rapid Arena","minutes":117,"perf":{"key":"rapid","name":"Rapid","icon":"#"},"clock":{"limit":600,"increment":0},"variant":"standard","rated":true,"berserkable":true,"verdicts":{"list":[{"condition":"≥ 10 rated Rapid games","verdict":"ok"}],"accepted":true},"me":{"rank":12,"withdraw":false,"gameId":"abcdefgh"},"private":true,"teamBattle":{"teams":{"coders":"Coders","zh":["Chinese team","flag"]},"nbLeaders":5,"joinWith":["coders"]}}"##).unwrap();
        let a = parse_arena_full(&v).unwrap();
        assert!(a.started && !a.finished);
        assert_eq!(a.arena.starts_at, iso_ms("2026-12-14T22:00:00Z").unwrap());
        assert_eq!(a.arena.variant, "standard");
        assert_eq!(a.standings.len(), 2);
        assert!(a.standings[0].fire);
        assert_eq!(a.standings[1].sheet, "3");
        assert_eq!(a.me.as_ref().unwrap().game_id, "abcdefgh");
        assert_eq!(a.teams, vec![("zh".to_string(), "Chinese team".to_string()), ("coders".into(), "Coders".into())]);
        assert!(a.private);
        assert_eq!(a.join_with, ["coders"]);
        assert_eq!(a.conditions, vec![("≥ 10 rated Rapid games".to_string(), true)]);
    }

    #[test]
    fn parses_played_and_results() {
        let v: Value = serde_json::from_str(r##"{"tournament":{"id":"7Dh4UC56","createdBy":"taketaketakeapp","system":"arena","minutes":120,"clock":{"limit":180,"increment":0},"rated":true,"fullName":"Square Jungle 8 Arena","nbPlayers":2438,"variant":{"key":"standard","short":"Std","name":"Standard"},"startsAt":1795633200000,"finishesAt":1795640400000,"status":30,"perf":{"key":"blitz","name":"Blitz","position":1,"icon":")"}},"player":{"games":8,"score":6,"rank":866}}"##).unwrap();
        let p = parse_played(&v).unwrap();
        assert_eq!((p.games, p.score, p.rank), (8, 6, 866));
        assert_eq!(p.arena.name, "Square Jungle 8 Arena");
        let r: Value = serde_json::from_str(r##"{"rank":1,"points":4.5,"tieBreak":6.5,"rating":1918,"username":"ali20551","performance":2272}"##).unwrap();
        let st = parse_swiss_result(&r);
        assert_eq!((st.rank, st.score, st.name.as_str(), st.performance), (1, 9, "ali20551", 2272));
        let r: Value = serde_json::from_str(r##"{"rank":1,"score":124,"rating":2830,"username":"penguingim1","title":"GM","performance":2873,"sheet":{"scores":"2554230000"}}"##).unwrap();
        let st = parse_standing(&r);
        assert_eq!((st.name.as_str(), st.title.as_str(), st.score), ("penguingim1", "GM", 124));
    }

    #[test]
    fn parses_swiss() {
        let v: Value = serde_json::from_str(r##"{"id":"Cb3kZBww","createdBy":"lichess","startsAt":"2026-12-17T23:30:00Z","name":"Rapid Increment","clock":{"limit":480,"increment":2},"variant":"standard","round":0,"nbRounds":7,"nbPlayers":0,"nbOngoing":0,"status":"created","nextRound":{"at":"2026-12-17T23:30:00Z","in":263565},"verdicts":{"list":[{"condition":"≥ 8 rated Rapid games","verdict":"ok"},{"condition":"Play your games","verdict":"ok"}],"accepted":true},"rated":true}"##).unwrap();
        let sw = parse_swiss(&v).unwrap();
        assert_eq!(sw.rounds, 7);
        assert_eq!(sw.next_round_in, Some(263565));
        assert_eq!(sw.clock(), "8+2");
        assert!(sw.playable_here());
        assert_eq!(sw.conditions.len(), 2);
    }

    #[test]
    fn speeds_and_times() {
        assert_eq!(speed_of(180, 2), "blitz");
        assert_eq!(speed_of(600, 0), "rapid");
        assert_eq!(speed_of(15, 0), "ultraBullet");
        assert_eq!(speed_of(1800, 0), "classical");
        assert_eq!(clock_text(30, 0), "½+0");
        assert_eq!(iso_ms("1970-01-02T00:00:01Z"), Some(86_401_000));
        assert_eq!(iso_ms("1970-01-01T00:00:00.500Z"), Some(500));
    }

    #[test]
    #[ignore = "needs the network"]
    fn live_lists() {
        let l = arena_lists().unwrap();
        assert!(!(l.created.is_empty() && l.started.is_empty()));
        if let Some(a) = l.started.first() {
            let full = arena(&a.id, 1, None).unwrap();
            assert!(full.started);
        }
        let sw = team_swiss("lichess-swiss", 3).unwrap();
        if let Some(s) = sw.first() {
            swiss(&s.id, None).unwrap();
            swiss_results(&s.id, 10).unwrap();
        }
        played_by("thibault", 3).unwrap();
    }
}
