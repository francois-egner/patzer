//! Community: player profiles, following, messages and teams.

use super::*;
use crate::li_events::Arena;
use crate::li_social::{
    self, ActivityDay, Crosstable, Leader, Note, PerfRating, Profile, RatingSeries, Team, UserLite,
};

// ---------------------------------------------------------------------------
// Shared pieces (the Tournaments screen uses them too)
// ---------------------------------------------------------------------------

/// The state of one network answer.
pub(super) enum Load<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub(super) fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(t) => Some(t),
            _ => None,
        }
    }
    pub(super) fn is_idle(&self) -> bool {
        matches!(self, Load::Idle)
    }
    pub(super) fn from(r: Result<T, String>) -> Load<T> {
        match r {
            Ok(t) => Load::Ready(t),
            Err(e) => Load::Failed(e),
        }
    }
}

/// Typing free text (messages, notes, searches): any printable character, Backspace, Cmd+V or Ctrl+V.
/// Returns true when the text changed.
pub(super) fn edit_free(text: &mut String, ks: &gpui::Keystroke, cx: &mut Context<ChessApp>, max: usize) -> bool {
    let before = text.len();
    if os::shortcut(&ks.modifiers) && ks.key == "v" {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            let room = max.saturating_sub(text.chars().count());
            text.extend(t.replace(['\n', '\r', '\t'], " ").chars().filter(|c| !c.is_control()).take(room));
        }
    } else if ks.key == "backspace" {
        if ks.modifiers.alt || os::shortcut(&ks.modifiers) {
            // Delete the last word.
            let trimmed = text.trim_end().len();
            text.truncate(trimmed);
            let cut = text.rfind(' ').map(|i| i + 1).unwrap_or(0);
            text.truncate(cut);
        } else {
            text.pop();
        }
    } else if ks.key == "space" && os::typing(&ks.modifiers) {
        if text.chars().count() < max {
            text.push(' ');
        }
    } else if os::typing(&ks.modifiers) {
        if let Some(ch) = &ks.key_char {
            if ch.chars().all(|c| !c.is_control()) && text.chars().count() < max {
                text.push_str(ch);
            }
        }
    }
    text.len() != before
}

/// A text box that wraps long text. `active` shows the caret and the brass border.
pub(super) fn text_box(text: &str, placeholder: &str, active: bool, secret: bool) -> gpui::Div {
    let shown = if secret { "•".repeat(text.chars().count()) } else { text.to_string() };
    let content = if text.is_empty() {
        div().text_color(rgb(th().muted)).child(placeholder.to_string())
    } else {
        div().min_w_0().text_color(rgb(th().text)).child(shown)
    };
    div()
        .flex()
        .items_center()
        .min_h(u(42.))
        .py(u(9.))
        .px(u(14.))
        .rounded(rad(10.))
        .bg(rgb(th().surface))
        .border(bw())
        .border_color(rgb(if active { th().brass } else { th().line }))
        .text_size(u(14.))
        .cursor_text()
        .child(content)
        .children(active.then(|| div().flex_shrink_0().w(u(2.)).h(u(18.)).ml(u(1.)).bg(rgb(th().brass))))
}

/// The scrolling page every Community and Tournaments view sits in.
pub(super) fn page(id: impl Into<gpui::ElementId>, inner: gpui::Div) -> gpui::Div {
    div().flex_1().min_h_0().min_w_0().flex().flex_col().child(
        div()
            .id(id)
            .flex_1()
            .overflow_y_scroll()
            .px(u(36.))
            .pt(u(8.))
            .pb(u(36.))
            .child(inner.flex().flex_col().gap(u(18.)).max_w(u(1040.))),
    )
}

pub(super) fn heading(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(t.into())
}

pub(super) fn muted(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(13.)).text_color(rgb(th().muted)).child(t.into())
}

pub(super) fn faint(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(12.)).text_color(rgb(th().faint)).child(t.into())
}

pub(super) fn error_line(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(13.)).text_color(rgb(th().loss)).child(t.into())
}

pub(super) fn ok_line(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(u(13.)).text_color(rgb(th().win)).child(t.into())
}

/// Loading / error / empty lines for a `Load`; `None` when it is ready with content.
pub(super) fn load_state<T>(l: &Load<T>, loading: &str, empty: Option<&str>, is_empty: impl Fn(&T) -> bool) -> Option<gpui::Div> {
    match l {
        Load::Idle => None,
        Load::Loading => Some(muted(loading.to_string())),
        Load::Failed(e) => Some(error_line(e.clone())),
        Load::Ready(t) if is_empty(t) => empty.map(|e| muted(e.to_string())),
        Load::Ready(_) => None,
    }
}

/// A name with its Lichess title (GM, IM, ...) in brass.
pub(super) fn titled(name: &str, title: &str, size: f32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(u(5.))
        .min_w_0()
        .children((!title.is_empty()).then(|| {
            div().text_size(u(size - 1.)).font_weight(FontWeight::BOLD).text_color(rgb(th().brass)).child(title.to_string())
        }))
        .child(div().text_size(u(size)).font_weight(FontWeight::SEMIBOLD).truncate().child(name.to_string()))
}

pub(super) fn status_dot(online: bool, playing: bool) -> gpui::Div {
    let c = if playing { th().brass } else if online { th().win } else { th().faint };
    div().flex_shrink_0().size(u(8.)).rounded(round_r()).bg(rgb(c))
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub(super) fn date_of(ms: i64) -> String {
    if ms <= 0 { String::new() } else { chesscom::format_date(ms / 1000) }
}

/// "5 minutes", "3 hours", "2 days".
pub(super) fn span_words(secs: i64) -> String {
    let s = secs.max(0);
    let (n, unit) = if s < 90 {
        (s, "second")
    } else if s < 90 * 60 {
        (s / 60, "minute")
    } else if s < 36 * 3600 {
        (s / 3600, "hour")
    } else if s < 60 * 86_400 {
        (s / 86_400, "day")
    } else if s < 730 * 86_400 {
        (s / (30 * 86_400), "month")
    } else {
        (s / (365 * 86_400), "year")
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

pub(super) fn ago(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let secs = (now_ms() - ms) / 1000;
    if secs < 60 { "just now".into() } else { format!("{} ago", span_words(secs)) }
}

/// A small coloured label, like the result chips on Home.
pub(super) fn pill(text: impl Into<SharedString>, color: u32) -> gpui::Div {
    div()
        .flex_shrink_0()
        .px(u(9.))
        .h(u(22.))
        .flex()
        .items_center()
        .rounded(round_r())
        .bg(hex_alpha(color, 0.16))
        .text_color(rgb(color))
        .text_size(u(11.))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

/// A clickable list row.
pub(super) fn list_row(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(u(12.))
        .px(u(12.))
        .min_h(u(44.))
        .py(u(6.))
        .rounded(rad(9.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(th().raised)))
}

fn sid(prefix: &str, rest: impl std::fmt::Display) -> SharedString {
    SharedString::from(format!("{prefix}-{rest}"))
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Players,
    Following,
    Teams,
    Leaders,
}

const TABS: [(Tab, &str, &str); 4] = [
    (Tab::Players, "Players", "players"),
    (Tab::Following, "Following", "following"),
    (Tab::Teams, "Teams", "teams"),
    (Tab::Leaders, "Leaderboards", "leaders"),
];

#[derive(Clone, Copy, PartialEq)]
enum Field {
    None,
    Search,
    Message,
    Note,
    TeamSearch,
    TeamMessage,
    TeamPassword,
}

struct ProfileView {
    generation: u64,
    name: String,
    data: Load<Profile>,
    status: Option<UserLite>,
    history: Load<Vec<RatingSeries>>,
    chart: String,
    activity: Load<Vec<ActivityDay>>,
    games: Load<Vec<Game>>,
    cross: Load<Crosstable>,
    notes: Load<Vec<Note>>,
    following: Option<bool>,
    busy: bool,
    message: String,
    note: String,
    /// Result of the last action: Ok(confirmation) or Err(problem).
    action: Option<Result<String, String>>,
    msg_result: Option<Result<String, String>>,
    note_result: Option<Result<String, String>>,
}

struct TeamView {
    id: String,
    data: Load<Team>,
    members: Load<Vec<UserLite>>,
    arenas: Load<Vec<Arena>>,
    message: String,
    password: String,
    busy: bool,
    result: Option<Result<String, String>>,
}

pub(super) struct SocialUi {
    tab: Tab,
    field: Field,
    search: String,
    suggest: Vec<UserLite>,
    suggest_gen: u64,
    generation: u64,
    profile: Option<ProfileView>,
    following: Load<Vec<UserLite>>,
    follow_result: Option<Result<String, String>>,
    my_teams: Load<Vec<Team>>,
    team_query: String,
    team_results: Load<Vec<Team>>,
    team_search_gen: u64,
    team: Option<TeamView>,
    leaders: Load<Vec<(String, Vec<Leader>)>>,
    leader_perf: String,
    /// Rating chart range in days (0 = all time).
    range_days: i64,
    restored: bool,
}

impl SocialUi {
    /// Another account is active: following, teams and notes belong to the old one.
    pub(super) fn account_changed(&mut self) {
        *self = SocialUi { generation: self.generation + 1, suggest_gen: self.suggest_gen + 1, ..SocialUi::new() };
    }

    pub(super) fn new() -> SocialUi {
        SocialUi {
            tab: Tab::Players,
            field: Field::None,
            search: String::new(),
            suggest: Vec::new(),
            suggest_gen: 0,
            generation: 0,
            profile: None,
            following: Load::Idle,
            follow_result: None,
            my_teams: Load::Idle,
            team_query: String::new(),
            team_results: Load::Idle,
            team_search_gen: 0,
            team: None,
            leaders: Load::Idle,
            leader_perf: "blitz".into(),
            range_days: 365,
            restored: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

impl ChessApp {
    pub(super) fn open_social(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Community;
        if !self.social.restored {
            self.social.restored = true;
            if let Some(t) = self.pref("social.tab").and_then(|k| TABS.iter().find(|x| x.2 == k)).map(|x| x.0) {
                self.social.tab = t;
            }
            if let Some(p) = self.pref("social.perf") {
                self.social.leader_perf = p.to_string();
            }
            if let Some(r) = self.pref("social.range").and_then(|r| r.parse().ok()) {
                self.social.range_days = r;
            }
        }
        self.social_load_tab(cx);
        cx.notify();
    }

    fn social_set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.social.tab = tab;
        self.social.field = Field::None;
        if let Some((_, _, key)) = TABS.iter().find(|x| x.0 == tab) {
            self.set_pref("social.tab", *key);
        }
        self.social_load_tab(cx);
        cx.notify();
    }

    fn social_me(&self) -> Option<String> {
        self.signed_in().then(|| self.cfg.lichess_username.clone())
    }

    /// Load what the current tab shows, the first time it is shown.
    fn social_load_tab(&mut self, cx: &mut Context<Self>) {
        match self.social.tab {
            Tab::Players => {}
            Tab::Following => {
                if self.social.following.is_idle() {
                    self.social_load_following(cx);
                }
            }
            Tab::Teams => {
                if self.social.my_teams.is_idle() {
                    if let (Some(me), Some(token)) = (self.social_me(), self.token.clone()) {
                        self.social.my_teams = Load::Loading;
                        self.in_account(cx, move || li_social::teams_of(&me, Some(&token)), |t, r, _| t.social.my_teams = Load::from(r));
                    }
                }
                if self.social.team_results.is_idle() {
                    self.social_search_teams(cx);
                }
            }
            Tab::Leaders => {
                if self.social.leaders.is_idle() {
                    self.social.leaders = Load::Loading;
                    self.in_account(cx, li_social::leaderboards, |t, r, _| t.social.leaders = Load::from(r));
                }
            }
        }
    }

    fn social_load_following(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        if !self.has_scope("follow:read") {
            return;
        }
        self.social.following = Load::Loading;
        self.in_account(cx, move || li_social::following_with_status(&token), |t, r, _| t.social.following = Load::from(r));
    }

    /// Show a player's profile on the Players tab.
    pub(super) fn social_open_profile(&mut self, name: String, cx: &mut Context<Self>) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.screen = Screen::Community;
        self.social.tab = Tab::Players;
        self.social.field = Field::None;
        self.social.suggest.clear();
        self.social.search = name.clone();
        self.social.generation += 1;
        let generation = self.social.generation;
        let chart = self.pref("social.chart").unwrap_or("blitz").to_string();
        self.social.profile = Some(ProfileView {
            generation,
            name: name.clone(),
            data: Load::Loading,
            status: None,
            history: Load::Idle,
            chart,
            activity: Load::Idle,
            games: Load::Idle,
            cross: Load::Idle,
            notes: Load::Idle,
            following: None,
            busy: false,
            message: String::new(),
            note: String::new(),
            action: None,
            msg_result: None,
            note_result: None,
        });
        let token = self.token.clone();
        self.in_account(
            cx,
            move || {
                let p = li_social::fetch_profile(&name, token.as_deref());
                let st = p.as_ref().ok().and_then(|p| li_social::users_status(&[p.id.clone()]).ok()).and_then(|v| v.into_iter().next());
                (p, st)
            },
            move |t, (p, st), cx| {
                let Some(v) = t.social_profile(generation) else { return };
                match p {
                    Ok(p) => {
                        v.name = p.name.clone();
                        v.following = p.following;
                        v.status = st;
                        // Pick a chart the player has, preferring the saved choice.
                        v.data = Load::Ready(p);
                        t.social_load_profile_extras(generation, cx);
                    }
                    Err(e) => v.data = Load::Failed(e),
                }
            },
        );
        cx.notify();
    }

    fn social_profile(&mut self, generation: u64) -> Option<&mut ProfileView> {
        self.social.profile.as_mut().filter(|p| p.generation == generation)
    }

    fn social_load_profile_extras(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(v) = self.social.profile.as_mut() else { return };
        let name = v.name.clone();
        v.history = Load::Loading;
        v.activity = Load::Loading;
        v.games = Load::Loading;
        let n = name.clone();
        self.in_account(
            cx,
            move || (li_social::rating_history(&n), li_social::activity(&n)),
            move |t, (h, a), _| {
                if let Some(v) = t.social_profile(generation) {
                    if let Ok(h) = &h {
                        if !h.iter().any(|s| s.name == v.chart) {
                            if let Some(best) = h.iter().max_by_key(|s| s.points.len()) {
                                v.chart = best.name.clone();
                            }
                        }
                    }
                    v.history = Load::from(h);
                    v.activity = Load::from(a);
                }
            },
        );
        let (n, token) = (name.clone(), self.token.clone());
        self.in_account(
            cx,
            move || lichess::fetch_recent_games(&n, 12, token.as_deref()),
            move |t, r, _| {
                if let Some(v) = t.social_profile(generation) {
                    v.games = Load::from(r);
                }
            },
        );
        if let Some(me) = self.social_me().filter(|m| !m.eq_ignore_ascii_case(&name)) {
            let token = self.token.clone();
            if let Some(v) = self.social.profile.as_mut() {
                v.cross = Load::Loading;
                if token.is_some() {
                    v.notes = Load::Loading;
                }
            }
            let n = name.clone();
            self.in_account(
                cx,
                move || {
                    let c = li_social::crosstable(&me, &n);
                    let notes = token.map(|t| li_social::notes(&t, &n));
                    (c, notes)
                },
                move |t, (c, notes), _| {
                    if let Some(v) = t.social_profile(generation) {
                        v.cross = Load::from(c);
                        if let Some(n) = notes {
                            v.notes = Load::from(n);
                        }
                    }
                },
            );
        }
    }

    fn social_fetch_suggestions(&mut self, cx: &mut Context<Self>) {
        let term = self.social.search.trim().to_string();
        if term.len() < 3 {
            self.social.suggest.clear();
            cx.notify();
            return;
        }
        let generation = self.social.suggest_gen;
        let token = self.token.clone();
        self.in_account(cx, move || li_social::autocomplete(&term, token.as_deref()), move |t, r, _| {
            if t.social.suggest_gen == generation {
                t.social.suggest = r.unwrap_or_default().into_iter().take(8).collect();
            }
        });
    }

    fn social_follow(&mut self, name: String, follow: bool, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        if let Some(v) = self.social.profile.as_mut().filter(|v| v.name.eq_ignore_ascii_case(&name)) {
            v.busy = true;
            v.action = None;
        }
        self.social.follow_result = None;
        let n = name.clone();
        self.in_account(cx, move || li_social::set_follow(&token, &n, follow), move |t, r, cx| {
            if let Some(v) = t.social.profile.as_mut().filter(|v| v.name.eq_ignore_ascii_case(&name)) {
                v.busy = false;
                match &r {
                    Ok(()) => {
                        v.following = Some(follow);
                        v.action = Some(Ok(if follow { format!("You follow {name} now.") } else { format!("You no longer follow {name}.") }));
                    }
                    Err(e) => v.action = Some(Err(e.clone())),
                }
            }
            match r {
                Ok(()) => {
                    if !follow {
                        if let Load::Ready(list) = &mut t.social.following {
                            list.retain(|u| !u.name.eq_ignore_ascii_case(&name));
                        }
                    } else if !t.social.following.is_idle() {
                        t.social_load_following(cx);
                    }
                }
                Err(e) => t.social.follow_result = Some(Err(e)),
            }
        });
        cx.notify();
    }

    /// Open Play in friend mode with this player filled in.
    fn social_challenge(&mut self, name: String, cx: &mut Context<Self>) {
        self.open_play_with_friend(&name, cx);
    }

    fn social_send_message(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        let Some(v) = self.social.profile.as_mut() else { return };
        if v.busy {
            return; // Enter pressed again while it is on its way.
        }
        let (name, text, generation) = (v.name.clone(), v.message.clone(), v.generation);
        if text.trim().is_empty() {
            v.msg_result = Some(Err("Type a message first.".into()));
            cx.notify();
            return;
        }
        v.busy = true;
        v.msg_result = None;
        self.in_account(cx, move || li_social::send_message(&token, &name, &text), move |t, r, _| {
            if let Some(v) = t.social_profile(generation) {
                v.busy = false;
                match r {
                    Ok(()) => {
                        v.message.clear();
                        v.msg_result = Some(Ok(format!("Sent to {}. Replies arrive on lichess.org.", v.name)));
                    }
                    Err(e) => v.msg_result = Some(Err(e)),
                }
            }
        });
        cx.notify();
    }

    fn social_save_note(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        let Some(v) = self.social.profile.as_mut() else { return };
        if v.busy {
            return; // Enter pressed again while it is on its way.
        }
        let (name, text, generation) = (v.name.clone(), v.note.clone(), v.generation);
        if text.trim().is_empty() {
            v.note_result = Some(Err("Type a note first.".into()));
            cx.notify();
            return;
        }
        v.busy = true;
        v.note_result = None;
        self.in_account(
            cx,
            move || li_social::add_note(&token, &name, &text).and_then(|_| li_social::notes(&token, &name)),
            move |t, r, _| {
                if let Some(v) = t.social_profile(generation) {
                    v.busy = false;
                    match r {
                        Ok(list) => {
                            v.note.clear();
                            v.notes = Load::Ready(list);
                            v.note_result = Some(Ok("Note saved. Only you can see it.".into()));
                        }
                        Err(e) => v.note_result = Some(Err(e)),
                    }
                }
            },
        );
        cx.notify();
    }

    fn social_search_teams(&mut self, cx: &mut Context<Self>) {
        let q = self.social.team_query.clone();
        self.social.team_results = Load::Loading;
        self.social.team_search_gen += 1;
        let asked = self.social.team_search_gen;
        self.in_account(cx, move || li_social::search_teams(&q), move |t, r, _| {
            if t.social.team_search_gen == asked {
                t.social.team_results = Load::from(r);
            }
        });
        cx.notify();
    }

    fn social_open_team(&mut self, id: String, cx: &mut Context<Self>) {
        self.social.field = Field::None;
        self.social.team = Some(TeamView {
            id: id.clone(),
            data: Load::Loading,
            members: Load::Loading,
            arenas: Load::Loading,
            message: String::new(),
            password: String::new(),
            busy: false,
            result: None,
        });
        let token = self.token.clone();
        let i = id.clone();
        self.in_account(cx, move || li_social::team(&i, token.as_deref()), move |t, r, _| {
            if let Some(v) = t.social.team.as_mut().filter(|v| v.id == id) {
                v.data = Load::from(r);
            }
        });
        let i = self.social.team.as_ref().map(|v| v.id.clone()).unwrap_or_default();
        self.in_account(
            cx,
            move || (li_social::team_members(&i, 60), crate::li_events::team_arenas(&i, 20), i),
            |t, (m, a, i), _| {
                if let Some(v) = t.social.team.as_mut().filter(|v| v.id == i) {
                    v.members = Load::from(m);
                    v.arenas = Load::from(a);
                }
            },
        );
        cx.notify();
    }

    fn social_join_team(&mut self, join: bool, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        let Some(v) = self.social.team.as_mut() else { return };
        if v.busy || (join && v.data.ready().is_some_and(|t| t.joined == Some(true) || t.requested)) {
            return;
        }
        let open = v.data.ready().is_some_and(|t| t.open);
        if join && !open && v.message.trim().chars().count() < 30 {
            v.result = Some(Err("This team reviews requests: write a message of at least 30 letters.".into()));
            cx.notify();
            return;
        }
        v.busy = true;
        v.result = None;
        let (id, msg, pw) = (v.id.clone(), v.message.clone(), v.password.clone());
        self.in_account(
            cx,
            move || {
                let r = if join { li_social::join_team(&token, &id, &msg, &pw) } else { li_social::quit_team(&token, &id) };
                let fresh = r.as_ref().ok().and_then(|_| li_social::team(&id, Some(&token)).ok());
                (r, fresh, id)
            },
            move |t, (r, fresh, id), _| {
                if let Some(v) = t.social.team.as_mut().filter(|v| v.id == id) {
                    v.busy = false;
                    match r {
                        Ok(()) => {
                            let requested = fresh.as_ref().is_some_and(|f| f.requested);
                            v.result = Some(Ok(match (join, requested) {
                                (false, _) => "You left the team.".to_string(),
                                (true, true) => "Request sent. A team leader will review it.".to_string(),
                                (true, false) => "You joined the team.".to_string(),
                            }));
                            v.message.clear();
                            v.password.clear();
                            if let Some(f) = fresh {
                                v.data = Load::Ready(f);
                            }
                        }
                        Err(e) => v.result = Some(Err(e)),
                    }
                }
                // My teams changed.
                t.social.my_teams = Load::Idle;
            },
        );
        cx.notify();
    }

    pub(super) fn social_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        let enter = ks.key == "enter";
        if ks.key == "escape" {
            if self.social.field != Field::None {
                self.social.field = Field::None;
                self.social.suggest.clear();
            } else if self.social.tab == Tab::Teams && self.social.team.is_some() {
                self.social.team = None;
                self.social_load_tab(cx);
            }
            cx.notify();
            return;
        }
        match self.social.field {
            Field::None => return,
            Field::Search => {
                if enter {
                    let name = self.social.search.clone();
                    self.social_open_profile(name, cx);
                    return;
                }
                let before = self.social.search.clone();
                edit_text(&mut self.social.search, ks, cx);
                if self.social.search != before {
                    self.social.suggest_gen += 1;
                    let generation = self.social.suggest_gen;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(250)).await;
                        let _ = this.update(cx, |t, cx| {
                            if t.social.suggest_gen == generation {
                                t.social_fetch_suggestions(cx);
                            }
                        });
                    })
                    .detach();
                }
            }
            Field::Message => {
                if enter {
                    self.social_send_message(cx);
                    return;
                }
                if let Some(v) = self.social.profile.as_mut() {
                    edit_free(&mut v.message, ks, cx, 1000);
                }
            }
            Field::Note => {
                if enter {
                    self.social_save_note(cx);
                    return;
                }
                if let Some(v) = self.social.profile.as_mut() {
                    edit_free(&mut v.note, ks, cx, 1000);
                }
            }
            Field::TeamSearch => {
                if enter {
                    self.social_search_teams(cx);
                    return;
                }
                edit_free(&mut self.social.team_query, ks, cx, 60);
            }
            Field::TeamMessage => {
                if let Some(v) = self.social.team.as_mut() {
                    edit_free(&mut v.message, ks, cx, 2000);
                }
            }
            Field::TeamPassword => {
                if enter {
                    self.social_join_team(true, cx);
                    return;
                }
                if let Some(v) = self.social.team.as_mut() {
                    edit_free(&mut v.password, ks, cx, 100);
                }
            }
        }
        cx.notify();
    }

    fn social_focus(&self, field: Field, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |t: &mut ChessApp, _: &ClickEvent, _, cx| {
            t.social.field = field;
            cx.notify();
        })
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

impl ChessApp {
    pub(super) fn render_social(&mut self, _sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let tab = self.social.tab;
        let mut tabs = shell::seg_box().w(u(560.));
        for (t, label, key) in TABS {
            tabs = tabs.child(
                shell::seg_button(sid("stab", key), label, t == tab)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.social_set_tab(t, cx))),
            );
        }
        let body = match tab {
            Tab::Players => self.render_social_players(cx),
            Tab::Following => self.render_social_following(cx),
            Tab::Teams => self.render_social_teams(cx),
            Tab::Leaders => self.render_social_leaders(cx),
        };
        let content = div()
            .child(shell::page_title("Community", "Players, friends, teams and leaderboards on Lichess."))
            .children(self.signin_upgrade_banner(cx))
            .child(tabs)
            .child(body);
        page(("social", tab as usize), content)
    }

    /// One short line about what signing in unlocks, or None when the sign-in allows `scope`.
    fn social_signin_line(&self, scope: &str, what: &str) -> Option<gpui::Div> {
        if self.has_scope(scope) {
            return None;
        }
        Some(muted(if self.token.is_none() {
            format!("Sign in to Lichess under Accounts to {what}.")
        } else {
            format!("Sign in to Lichess again to {what}.")
        }))
    }

    // ----- players ---------------------------------------------------------------

    fn render_social_players(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let active = self.social.field == Field::Search;
        let search = div()
            .id("player-search")
            .flex_1()
            .on_click(self.social_focus(Field::Search, cx))
            .child(text_field(&self.social.search, "Find a player by username", active));
        let mut col = div().flex().flex_col().gap(u(16.));
        let mut bar = div().flex().items_center().gap(u(10.)).child(search).child(
            button("player-open", "Open profile", true).h(u(46.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                let n = t.social.search.clone();
                t.social_open_profile(n, cx)
            })),
        );
        if let Some(me) = self.social_me() {
            bar = bar.child(
                button("player-me", "My profile", false)
                    .h(u(46.))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_open_profile(me.clone(), cx))),
            );
        }
        col = col.child(bar);
        if active && !self.social.suggest.is_empty() {
            let mut list = card().p(u(6.)).flex().flex_col();
            for (i, s) in self.social.suggest.clone().into_iter().enumerate() {
                let name = s.name.clone();
                list = list.child(
                    list_row(("suggest", i))
                        .min_h(u(36.))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_open_profile(name.clone(), cx)))
                        .child(status_dot(s.online, s.playing))
                        .child(titled(&s.name, &s.title, 14.)),
                );
            }
            col = col.child(list);
        } else if active && self.social.search.trim().len() < 3 && !self.social.search.is_empty() {
            col = col.child(faint("Type at least three letters for suggestions."));
        }
        match self.social.profile.is_some() {
            true => col.child(self.render_social_profile(cx)),
            false => col.child(
                card()
                    .p(u(20.))
                    .flex()
                    .flex_col()
                    .gap(u(6.))
                    .child(heading("Look up any Lichess player"))
                    .child(muted("See their ratings, rating history, recent games and activity. Signed in, you can also follow them, send a message and keep a private note.")),
            ),
        }
    }

    fn render_social_profile(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let me = self.social_me();
        let can_follow = self.has_scope("follow:write");
        let can_msg = self.has_scope("msg:write");
        let signed = self.token.is_some();
        let v = self.social.profile.as_ref().unwrap();
        let p = match &v.data {
            Load::Ready(p) => p.clone(),
            Load::Failed(e) => return card().p(u(20.)).child(error_line(e.clone())),
            _ => return card().p(u(20.)).child(muted(format!("Loading {}…", v.name))),
        };
        let is_me = me.as_ref().is_some_and(|m| m.eq_ignore_ascii_case(&p.name));
        let following = v.following;
        let busy = v.busy;
        let action = v.action.clone();
        let status = v.status.clone();

        // Header.
        let status_text = match &status {
            _ if !p.playing_url.is_empty() || status.as_ref().is_some_and(|s| s.playing) => "Playing now".to_string(),
            Some(s) if s.online => "Online".to_string(),
            _ if p.seen_at > 0 => format!("Offline, last seen {}", ago(p.seen_at)),
            _ => "Offline".to_string(),
        };
        let playing = !p.playing_url.is_empty() || status.as_ref().is_some_and(|s| s.playing);
        let online = playing || status.as_ref().is_some_and(|s| s.online);
        let mut facts: Vec<String> = Vec::new();
        if !p.real_name.is_empty() {
            facts.push(p.real_name.clone());
        }
        match (p.flag.is_empty(), p.location.is_empty()) {
            (false, false) => facts.push(format!("{} ({})", p.location, p.flag)),
            (false, true) => facts.push(format!("Country: {}", p.flag)),
            (true, false) => facts.push(p.location.clone()),
            _ => {}
        }
        if p.created_at > 0 {
            facts.push(format!("Member since {}", date_of(p.created_at)));
        }
        if p.fide > 0 {
            facts.push(format!("FIDE {}", p.fide));
        }
        if p.play_time_s > 0 {
            facts.push(format!("{} hours played", p.play_time_s / 3600));
        }
        let mut buttons = div().flex().flex_wrap().items_center().gap(u(8.));
        if !is_me && signed {
            if can_follow && (p.followable || following == Some(true)) {
                let (name, now) = (p.name.clone(), following == Some(true));
                buttons = buttons.child(
                    button("p-follow", if busy { "Working…" } else if now { "Unfollow" } else { "Follow" }, !now)
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                            if !t.social.profile.as_ref().is_some_and(|v| v.busy) {
                                t.social_follow(name.clone(), !now, cx)
                            }
                        })),
                );
            }
            let name = p.name.clone();
            buttons = buttons.child(
                button("p-challenge", "Challenge", false)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_challenge(name.clone(), cx))),
            );
            if can_msg {
                buttons = buttons.child(button("p-msg", "Write a message", false).on_click(self.social_focus(Field::Message, cx)));
            }
        }
        if signed && !p.disabled {
            let name = p.name.clone();
            buttons = buttons.child(
                button("p-scout", "Check openings", false)
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.scout_player(name.clone(), cx))),
            );
        }
        let header = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .child(avatar(&p.name, false).size(u(44.)).text_size(u(18.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(u(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(u(8.))
                                    .children((!p.title.is_empty()).then(|| {
                                        div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).text_color(rgb(th().brass)).child(p.title.clone())
                                    }))
                                    .child(div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).child(p.name.clone()))
                                    .children(p.patron.then(|| pill("Patron", th().brass)))
                                    .children(p.verified.then(|| pill("Verified", th().win)))
                                    .children(p.streaming.then(|| pill("Streaming now", th().loss))),
                            )
                            .child(div().flex().items_center().gap(u(6.)).child(status_dot(online, playing)).child(muted(status_text))),
                    ),
            )
            .children((!facts.is_empty()).then(|| muted(facts.join(" · "))))
            .children(p.disabled.then(|| error_line("This account is closed.")))
            .children(p.blocking.then(|| error_line("You block this player.")))
            .children(p.tos_violation.then(|| error_line("Lichess has marked this account for breaking its terms of service.")))
            .children((!p.bio.is_empty()).then(|| div().text_size(u(14.)).child(p.bio.clone())))
            .children((!p.links.is_empty()).then(|| faint(p.links.replace('\n', " · "))))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(u(18.))
                    .pt(u(4.))
                    .child(stat("Games", p.games_all))
                    .child(stat("Rated", p.games_rated))
                    .child(stat("Wins", p.wins))
                    .child(stat("Losses", p.losses))
                    .child(stat("Draws", p.draws)),
            )
            .child(buttons)
            .children(action.map(|r| match r {
                Ok(t) => ok_line(t),
                Err(e) => error_line(e),
            }))
            .children((!is_me).then(|| self.social_signin_line("follow:write", "follow, message and challenge players")).flatten());

        // Ratings.
        let mut grid = div().flex().flex_wrap().gap(u(10.));
        for r in &p.perfs {
            grid = grid.child(perf_tile(r));
        }
        let ratings = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(12.))
            .child(heading("Ratings"))
            .child(if p.perfs.is_empty() { muted("No rated games yet.") } else { grid });

        let chart = self.render_social_chart(cx);
        let games = self.render_social_games(&p.name, cx);
        let activity = self.render_social_activity();
        let mut col = div().flex().flex_col().gap(u(16.)).child(header).child(ratings).child(chart);
        if let Some(c) = self.render_social_crosstable(&p.name, is_me) {
            col = col.child(c);
        }
        col = col.child(div().flex().gap(u(16.)).items_start().child(games.flex_1().min_w_0()).child(activity.flex_1().min_w_0()));
        if !is_me && signed {
            col = col.child(self.render_social_message_note(cx));
        }
        col
    }

    fn render_social_chart(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let v = self.social.profile.as_ref().unwrap();
        let range = self.social.range_days;
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(12.)).child(heading("Rating history"));
        if let Some(s) = load_state(&v.history, "Loading the rating history…", Some("No rating history to show yet."), |h| h.is_empty()) {
            return c.child(s);
        }
        let Some(hist) = v.history.ready() else { return c };
        let mut chips = div().flex().flex_wrap().gap(u(6.));
        for s in hist {
            let name = s.name.clone();
            chips = chips.child(
                chip(sid("rh", &s.name), li_social::perf_label(&s.name), s.name == v.chart).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    if let Some(v) = t.social.profile.as_mut() {
                        v.chart = name.clone();
                    }
                    t.set_pref("social.chart", name.clone());
                    cx.notify()
                })),
            );
        }
        let mut ranges = shell::seg_box().w(u(300.));
        for (days, label) in [(90i64, "3 months"), (365, "1 year"), (0, "All time")] {
            ranges = ranges.child(shell::seg_button(sid("rng", days), label, range == days).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.social.range_days = days;
                t.set_pref("social.range", days.to_string());
                cx.notify()
            })));
        }
        c = c.child(chips).child(ranges);
        let Some(series) = hist.iter().find(|s| s.name == v.chart).or(hist.first()) else { return c };
        let today = now_ms() / 86_400_000;
        let from = if range == 0 { i64::MIN } else { today - range };
        let mut pts: Vec<(i64, u32)> = series.points.iter().copied().filter(|p| p.0 >= from).collect();
        // Carry the last rating before the range so the line starts at the left edge.
        if let Some(before) = series.points.iter().rev().find(|p| p.0 < from) {
            pts.insert(0, (from, before.1));
        }
        if pts.is_empty() {
            return c.child(muted("No games in this period."));
        }
        if pts.len() == 1 || range != 0 {
            // A flat line up to today.
            let last = *pts.last().unwrap();
            if last.0 < today {
                pts.push((today, last.1));
            }
        }
        let (lo, hi) = pts.iter().fold((u32::MAX, 0u32), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
        let (x0, x1) = (pts.first().unwrap().0, pts.last().unwrap().0.max(pts.first().unwrap().0 + 1));
        let (y0, y1) = ((lo.saturating_sub(20)) as f32, (hi + 20) as f32);
        let peak = series.points.iter().filter(|p| p.0 >= from).map(|p| p.1).max().unwrap_or(hi);
        let current = pts.last().unwrap().1;
        let data = pts.clone();
        let graph = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let w: f32 = bounds.size.width.into();
                let h: f32 = bounds.size.height.into();
                window.paint_quad(fill(bounds, rgb(th().surface)));
                let xy = |d: i64, r: u32| {
                    let x = (d - x0) as f32 / (x1 - x0) as f32 * (w - 16.0) + 8.0;
                    let y = h - 10.0 - (r as f32 - y0) / (y1 - y0).max(1.0) * (h - 20.0);
                    point(o.x + px(x), o.y + px(y))
                };
                // Faint guide lines at a quarter, half and three quarters.
                for k in 1..4 {
                    let y = h * k as f32 / 4.0;
                    window.paint_quad(fill(Bounds::new(point(o.x, o.y + px(y)), size(px(w), px(1.))), rgba(0x6584a833)));
                }
                // Area under the line, then the line.
                let mut area = PathBuilder::fill();
                area.move_to(point(xy(data[0].0, data[0].1).x, o.y + px(h)));
                for (d, r) in &data {
                    area.line_to(xy(*d, *r));
                }
                area.line_to(point(xy(data[data.len() - 1].0, 0).x, o.y + px(h)));
                area.close();
                if let Ok(p) = area.build() {
                    window.paint_path(p, hex_alpha(th().brass, 0.18));
                }
                let mut line = PathBuilder::stroke(px(2.));
                line.move_to(xy(data[0].0, data[0].1));
                for (d, r) in data.iter().skip(1) {
                    line.line_to(xy(*d, *r));
                }
                if let Ok(p) = line.build() {
                    window.paint_path(p, rgb(th().brass));
                }
            },
        )
        .size_full();
        let day_text = |d: i64| chesscom::format_date(d * 86_400);
        c.child(
            div()
                .flex()
                .gap(u(10.))
                .child(
                    div()
                        .w(u(44.))
                        .h(u(180.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .child(faint(hi.to_string()))
                        .child(faint(lo.to_string())),
                )
                .child(div().flex_1().h(u(180.)).rounded(rad(10.)).overflow_hidden().child(graph)),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .pl(u(54.))
                .child(faint(day_text(x0.max(series.points[0].0))))
                .child(faint(day_text(x1))),
        )
        .child(muted(format!(
            "{}: {current} now, {peak} at best{}.",
            li_social::perf_label(&series.name),
            if range == 0 { "" } else { " in this period" }
        )))
    }

    fn render_social_crosstable(&self, name: &str, is_me: bool) -> Option<gpui::Div> {
        let v = self.social.profile.as_ref()?;
        if is_me || v.cross.is_idle() {
            return None;
        }
        let body = match &v.cross {
            Load::Ready(c) if c.games == 0 => muted(format!("You have not played {name} yet.")),
            Load::Ready(c) => div()
                .flex()
                .items_center()
                .gap(u(14.))
                .child(div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).child(format!("{} – {}", half(c.me), half(c.them))))
                .child(muted(format!(
                    "You against {name}, {} game{}",
                    c.games,
                    if c.games == 1 { "" } else { "s" }
                ))),
            other => load_state(other, "Loading your games together…", None, |_| false).unwrap_or_else(|| div()),
        };
        Some(card().p(u(20.)).flex().flex_col().gap(u(10.)).child(heading("You and this player")).child(body))
    }

    fn render_social_games(&mut self, name: &str, cx: &mut Context<Self>) -> gpui::Div {
        let v = self.social.profile.as_ref().unwrap();
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(8.)).child(heading("Recent games"));
        if let Some(s) = load_state(&v.games, "Loading games…", Some("No finished standard games yet."), |g| g.is_empty()) {
            return c.child(s);
        }
        let games = v.games.ready().cloned().unwrap_or_default();
        for (i, g) in games.into_iter().enumerate() {
            let me_white = g.user_is_white(name);
            let opp = if me_white { g.black.clone() } else { g.white.clone() };
            let reviewed = storage::has_analysis(&g.id());
            let (game, player) = (g.clone(), name.to_string());
            c = c.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .py(u(4.))
                    .child(result_view::emblem(g.outcome_for(name), 44.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(format!(
                                "vs {}{}",
                                opp.username,
                                if opp.rating > 0 { format!(" ({})", opp.rating) } else { String::new() }
                            )))
                            .child(faint(format!(
                                "{} · {} · {}",
                                capitalize(&g.time_class),
                                g.end_reason(),
                                chesscom::format_date(g.end_time)
                            ))),
                    )
                    .child(
                        button(sid("pg-review", i), if reviewed { "Open review" } else { "Review" }, false)
                            .h(u(30.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.review_game(game.clone(), player.clone(), cx))),
                    ),
            );
        }
        c
    }

    fn render_social_activity(&self) -> gpui::Div {
        let v = self.social.profile.as_ref().unwrap();
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(10.)).child(heading("Activity"));
        if let Some(s) = load_state(&v.activity, "Loading activity…", Some("Nothing in the last weeks."), |a| a.is_empty()) {
            return c.child(s);
        }
        for day in v.activity.ready().into_iter().flatten().take(14) {
            let mut d = div().flex().flex_col().gap(u(3.)).child(
                div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(date_of(day.start)),
            );
            for l in &day.lines {
                d = d.child(div().text_size(u(13.)).child(l.clone()));
            }
            c = c.child(d);
        }
        c
    }

    fn render_social_message_note(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let field = self.social.field;
        let can_msg = self.has_scope("msg:write");
        let v = self.social.profile.as_ref().unwrap();
        let busy = v.busy;
        let mut msg = card().p(u(20.)).flex().flex_col().gap(u(10.)).child(heading(format!("Message {}", v.name)));
        if can_msg {
            msg = msg
                .child(div().id("msg-box").on_click(self.social_focus(Field::Message, cx)).child(text_box(
                    &v.message,
                    "Write a private message",
                    field == Field::Message,
                    false,
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(10.))
                        .child(button("msg-send", if busy { "Sending…" } else { "Send" }, true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            if !t.social.profile.as_ref().is_some_and(|v| v.busy) {
                                t.social_send_message(cx)
                            }
                        })))
                        .child(faint("Lichess does not let apps read your inbox. Replies arrive on lichess.org.")),
                )
                .children(v.msg_result.clone().map(|r| match r {
                    Ok(t) => ok_line(t),
                    Err(e) => error_line(e),
                }));
        } else {
            msg = msg.children(self.social_signin_line("msg:write", "send private messages"));
        }
        let mut note = card().p(u(20.)).flex().flex_col().gap(u(10.)).child(heading("Private note"));
        if let Some(s) = load_state(&v.notes, "Loading your notes…", None, |_| false) {
            note = note.child(s);
        }
        for n in v.notes.ready().into_iter().flatten() {
            note = note.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .child(div().text_size(u(13.)).child(n.text.clone()))
                    .child(faint(date_of(n.date))),
            );
        }
        note = note
            .child(div().id("note-box").on_click(self.social_focus(Field::Note, cx)).child(text_box(
                &v.note,
                "Add a note only you can see",
                field == Field::Note,
                false,
            )))
            .child(button("note-save", "Save note", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                if !t.social.profile.as_ref().is_some_and(|v| v.busy) {
                    t.social_save_note(cx)
                }
            })))
            .children(v.note_result.clone().map(|r| match r {
                Ok(t) => ok_line(t),
                Err(e) => error_line(e),
            }));
        div().flex().gap(u(16.)).items_start().child(msg.flex_1().min_w_0()).child(note.flex_1().min_w_0())
    }

    // ----- following ---------------------------------------------------------------

    fn render_social_following(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(10.));
        if let Some(line) = self.social_signin_line("follow:read", "see the players you follow") {
            return c.child(heading("Players you follow")).child(line);
        }
        c = c.child(
            div()
                .flex()
                .items_center()
                .child(heading("Players you follow").flex_1())
                .child(button("fol-refresh", "Refresh", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.social_load_following(cx);
                    cx.notify()
                }))),
        );
        if let Some(Err(e)) = &self.social.follow_result {
            c = c.child(error_line(e.clone()));
        }
        if let Some(s) = load_state(
            &self.social.following,
            "Loading the players you follow…",
            Some("You don't follow anyone yet. Open a player's profile and choose Follow."),
            |l| l.is_empty(),
        ) {
            return c.child(s);
        }
        let list = self.social.following.ready().cloned().unwrap_or_default();
        let online = list.iter().filter(|u| u.online || u.playing).count();
        c = c.child(muted(format!("{} players, {online} online now.", list.len())));
        let can_msg = self.has_scope("msg:write");
        for (i, f) in list.into_iter().enumerate() {
            let (n1, n2, n3, n4) = (f.name.clone(), f.name.clone(), f.name.clone(), f.name.clone());
            let state = if f.playing { "Playing now" } else if f.online { "Online" } else { "Offline" };
            let mut row = list_row(("fol", i))
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_open_profile(n1.clone(), cx)))
                .child(status_dot(f.online, f.playing))
                .child(titled(&f.name, &f.title, 14.).flex_1())
                .child(faint(state).w(u(90.)))
                .child(button(sid("fol-ch", i), "Challenge", false).h(u(30.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    t.social_challenge(n2.clone(), cx)
                })));
            if can_msg {
                row = row.child(button(sid("fol-msg", i), "Message", false).h(u(30.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    t.social_open_profile(n3.clone(), cx);
                    t.social.field = Field::Message;
                })));
            }
            row = row.child(button(sid("fol-un", i), "Unfollow", false).h(u(30.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                t.social_follow(n4.clone(), false, cx)
            })));
            c = c.child(row);
        }
        c
    }

    // ----- teams -----------------------------------------------------------------------

    fn social_team_row(&self, prefix: &'static str, i: usize, t: &Team, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let id = t.id.clone();
        list_row((prefix, i))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.social_open_team(id.clone(), cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(t.name.clone()))
                    .child(faint(format!(
                        "{} members{}",
                        t.members,
                        if t.leaders.is_empty() { String::new() } else { format!(" · led by {}", t.leaders.join(", ")) }
                    ))),
            )
            .child(if t.open { pill("Open", th().win) } else { pill("By request", th().muted) })
    }

    fn render_social_teams(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        if self.social.team.is_some() {
            return self.render_social_team_page(cx);
        }
        let mut col = div().flex().flex_col().gap(u(16.));
        // My teams.
        let mut mine = card().p(u(20.)).flex().flex_col().gap(u(6.)).child(heading("Your teams"));
        if self.social_me().is_none() {
            mine = mine.child(muted("Sign in to Lichess under Accounts to see and join teams."));
        } else if let Some(s) = load_state(&self.social.my_teams, "Loading your teams…", Some("You are not in any team yet. Search below to find one."), |l| l.is_empty()) {
            mine = mine.child(s);
        } else {
            for (i, t) in self.social.my_teams.ready().cloned().unwrap_or_default().iter().enumerate() {
                mine = mine.child(self.social_team_row("myteam", i, t, cx));
            }
        }
        col = col.child(mine);
        // Search.
        let active = self.social.field == Field::TeamSearch;
        let mut found = card().p(u(20.)).flex().flex_col().gap(u(6.)).child(heading(if self.social.team_query.trim().is_empty() {
            "Popular teams"
        } else {
            "Teams found"
        }));
        found = found.child(
            div()
                .flex()
                .gap(u(10.))
                .pb(u(6.))
                .child(div().id("team-search").flex_1().on_click(self.social_focus(Field::TeamSearch, cx)).child(text_box(
                    &self.social.team_query,
                    "Search teams by name",
                    active,
                    false,
                )))
                .child(button("team-go", "Search", true).h(u(42.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.social_search_teams(cx)))),
        );
        if let Some(s) = load_state(&self.social.team_results, "Searching…", Some("No team has that name. Try a shorter word."), |l| l.is_empty()) {
            found = found.child(s);
        } else {
            for (i, t) in self.social.team_results.ready().cloned().unwrap_or_default().iter().enumerate() {
                found = found.child(self.social_team_row("teamres", i, t, cx));
            }
        }
        col.child(found)
    }

    fn render_social_team_page(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let field = self.social.field;
        let can_write = self.has_scope("team:write");
        let signin = self.social_signin_line("team:write", "join and leave teams");
        let v = self.social.team.as_ref().unwrap();
        let back = button("team-back", "Back to teams", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.social.team = None;
            t.social.field = Field::None;
            if t.social.my_teams.is_idle() {
                t.social_load_tab(cx);
            }
            cx.notify()
        }));
        let mut col = div().flex().flex_col().gap(u(16.)).child(div().flex().child(back));
        let team = match &v.data {
            Load::Ready(t) => t.clone(),
            other => return col.child(card().p(u(20.)).child(load_state(other, "Loading the team…", None, |_| false).unwrap_or_else(|| div()))),
        };
        let mut head = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).child(team.name.clone()))
            .child(muted(format!(
                "{} members · {}{}",
                team.members,
                if team.open { "anyone can join" } else { "joining needs a leader's approval" },
                if team.leaders.is_empty() { String::new() } else { format!(" · leaders: {}", team.leaders.join(", ")) }
            )))
            .child(div().text_size(u(14.)).child(team.description.clone()));
        // Join / leave.
        let joined = team.joined == Some(true);
        if let Some(line) = signin {
            head = head.child(line);
        } else if can_write {
            if joined {
                head = head.child(div().flex().items_center().gap(u(10.)).child(pill("You are a member", th().win)).child(
                    button("team-quit", if v.busy { "Working…" } else { "Leave team" }, false)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.social_join_team(false, cx))),
                ));
            } else if team.requested {
                head = head.child(pill("Request sent, waiting for a leader", th().brass));
            } else {
                if !team.open {
                    head = head
                        .child(muted("Tell the leaders why you want to join (at least 30 letters)."))
                        .child(div().id("team-msg").on_click(self.social_focus(Field::TeamMessage, cx)).child(text_box(
                            &v.message,
                            "Your request message",
                            field == Field::TeamMessage,
                            false,
                        )));
                }
                head = head
                    .child(div().id("team-pw").on_click(self.social_focus(Field::TeamPassword, cx)).child(text_box(
                        &v.password,
                        "Team password (only if the team has one)",
                        field == Field::TeamPassword,
                        true,
                    )))
                    .child(div().flex().child(
                        button("team-join", if v.busy { "Working…" } else if team.open { "Join team" } else { "Send request" }, true)
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.social_join_team(true, cx))),
                    ));
            }
        }
        head = head.children(v.result.clone().map(|r| match r {
            Ok(t) => ok_line(t),
            Err(e) => error_line(e),
        }));
        col = col.child(head);

        // Arenas of the team.
        let mut arenas = card().p(u(20.)).flex().flex_col().gap(u(6.)).child(heading("Team arenas"));
        if let Some(s) = load_state(&v.arenas, "Loading arenas…", Some("This team has no arena tournaments."), |l| l.is_empty()) {
            arenas = arenas.child(s);
        } else {
            for (i, a) in v.arenas.ready().cloned().unwrap_or_default().into_iter().enumerate() {
                let id = a.id.clone();
                let when = match a.status {
                    10 => format!("starts {}", date_of(a.starts_at)),
                    20 => "playing now".to_string(),
                    _ => format!("finished {}", date_of(a.finishes_at)),
                };
                arenas = arenas.child(
                    list_row(("tarena", i))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.events_open(id.clone(), false, cx)))
                        .child(div().flex_1().min_w_0().child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(a.name.clone())))
                        .child(faint(format!("{} · {} players · {when}", a.clock(), a.players))),
                );
            }
        }
        // Members.
        let mut members = card().p(u(20.)).flex().flex_col().gap(u(4.)).child(heading("Newest members"));
        if let Some(s) = load_state(&v.members, "Loading members…", Some("No members to show."), |l| l.is_empty()) {
            members = members.child(s);
        } else {
            for (i, m) in v.members.ready().cloned().unwrap_or_default().into_iter().enumerate() {
                let name = m.name.clone();
                members = members.child(
                    list_row(("tmember", i))
                        .min_h(u(34.))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_open_profile(name.clone(), cx)))
                        .child(titled(&m.name, &m.title, 13.)),
                );
            }
        }
        col.child(div().flex().gap(u(16.)).items_start().child(arenas.flex_1().min_w_0()).child(members.w(u(300.)).flex_shrink_0()))
    }

    // ----- leaderboards -------------------------------------------------------------

    fn render_social_leaders(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(10.)).child(heading("Top 10 players"));
        if let Some(s) = load_state(&self.social.leaders, "Loading leaderboards…", Some("Lichess sent no leaderboards."), |l| l.is_empty()) {
            return c.child(s);
        }
        let boards = self.social.leaders.ready().cloned().unwrap_or_default();
        let cur = if boards.iter().any(|b| b.0 == self.social.leader_perf) { self.social.leader_perf.clone() } else { boards[0].0.clone() };
        let mut chips = div().flex().flex_wrap().gap(u(6.));
        for (k, _) in &boards {
            let key = k.clone();
            chips = chips.child(chip(sid("lb", k), li_social::perf_label(k), *k == cur).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.social.leader_perf = key.clone();
                t.set_pref("social.perf", key.clone());
                cx.notify()
            })));
        }
        c = c.child(chips);
        let list = boards.into_iter().find(|b| b.0 == cur).map(|b| b.1).unwrap_or_default();
        for (i, l) in list.into_iter().enumerate() {
            let name = l.name.clone();
            let prog = if l.progress > 0 {
                div().text_size(u(12.)).text_color(rgb(th().win)).child(format!("+{}", l.progress))
            } else if l.progress < 0 {
                div().text_size(u(12.)).text_color(rgb(th().loss)).child(l.progress.to_string())
            } else {
                div()
            };
            c = c.child(
                list_row(("leader", i))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_open_profile(name.clone(), cx)))
                    .child(div().w(u(26.)).text_color(rgb(th().muted)).font_weight(FontWeight::BOLD).child(format!("{}", i + 1)))
                    .child(titled(&l.name, &l.title, 14.).flex_1())
                    .child(div().w(u(50.)).child(prog))
                    .child(div().w(u(56.)).text_size(u(15.)).font_weight(FontWeight::BOLD).child(l.rating.to_string())),
            );
        }
        c
    }
}

fn stat(label: &str, n: u32) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .child(div().text_size(u(18.)).font_weight(FontWeight::BOLD).child(n.to_string()))
        .child(faint(label.to_string()))
}

fn perf_tile(r: &PerfRating) -> gpui::Div {
    let mut d = div()
        .w(u(150.))
        .p(u(12.))
        .rounded(rad(10.))
        .bg(rgb(th().raised))
        .flex()
        .flex_col()
        .gap(u(2.))
        .child(div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(li_social::perf_label(&r.key)));
    if let Some((score, runs)) = r.score {
        d = d
            .child(div().text_size(u(20.)).font_weight(FontWeight::BOLD).child(format!("Best {score}")))
            .child(faint(format!("{runs} runs")));
    } else {
        let prog = match r.prog {
            p if p > 0 => div().text_size(u(12.)).text_color(rgb(th().win)).child(format!("+{p}")),
            p if p < 0 => div().text_size(u(12.)).text_color(rgb(th().loss)).child(p.to_string()),
            _ => div(),
        };
        d = d
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(u(6.))
                    .child(div().text_size(u(20.)).font_weight(FontWeight::BOLD).child(format!("{}{}", r.rating, if r.prov { "?" } else { "" })))
                    .child(prog),
            )
            .child(faint(format!("{} game{}", r.games, if r.games == 1 { "" } else { "s" })));
    }
    d
}

/// 3.5 as "3½".
pub(super) fn half(x: f64) -> String {
    let whole = x.floor() as i64;
    let h = (x - x.floor()) >= 0.25;
    match (whole, h) {
        (0, true) => "½".into(),
        (w, true) => format!("{w}½"),
        (w, false) => w.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!(half(3.5), "3½");
        assert_eq!(half(0.5), "½");
        assert_eq!(half(4.0), "4");
        assert_eq!(span_words(30), "30 seconds");
        assert_eq!(span_words(3600 * 5), "5 hours");
        assert_eq!(span_words(86_400 * 3), "3 days");
        assert_eq!(span_words(86_400 * 400), "13 months");
    }
}
