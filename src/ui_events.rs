//! Tournaments: arena and Swiss events to join and play.
//!
//! Games of a tournament start like any other Lichess game: the Play screen's event stream
//! picks them up. While the user is in a running arena, this screen keeps asking Lichess to
//! pair them (`pairMeAsap` lasts one minute) and watches for their next game.

use super::*;
use crate::li_events::{self, Arena, ArenaFull, ArenaLists, Played, Standing, Swiss};
use crate::li_social;
use social_view::{
    Load, date_of, edit_free, error_line, faint, heading, list_row, load_state, muted, now_ms, ok_line, page, pill,
    span_words, text_box, titled,
};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Arenas,
    Swiss,
    Mine,
}

const TABS: [(Tab, &str, &str); 3] = [(Tab::Arenas, "Arenas", "arenas"), (Tab::Swiss, "Swiss", "swiss"), (Tab::Mine, "Your tournaments", "mine")];

enum Detail {
    Arena { id: String, data: Load<ArenaFull>, page: u32 },
    Swiss { id: String, data: Load<Swiss>, results: Load<Vec<Standing>> },
}

impl Detail {
    fn id(&self) -> &str {
        match self {
            Detail::Arena { id, .. } | Detail::Swiss { id, .. } => id,
        }
    }
}

pub(super) struct EventsUi {
    tab: Tab,
    /// 0 playing now, 1 starting soon, 2 finished.
    list_kind: u8,
    arenas: Load<ArenaLists>,
    swiss: Load<Vec<Swiss>>,
    /// The user's teams: (id, name).
    my_teams: Vec<(String, String)>,
    /// 0 played, 1 created.
    mine_kind: u8,
    played: Load<Vec<Played>>,
    created: Load<Vec<Arena>>,
    detail: Option<Detail>,
    detail_gen: u64,
    password: String,
    typing: bool,
    team_choice: String,
    busy: bool,
    result: Option<Result<String, String>>,
    /// Arena joined in this session that is not over: keep asking Lichess for pairings.
    active: Option<String>,
    active_gen: u64,
    /// A tournament game started (id).
    game_alert: Option<String>,
    seen_games: Vec<String>,
    restored: bool,
}

impl EventsUi {
    /// Another account is active: the joined tournament and the lists belong to the old one.
    pub(super) fn account_changed(&mut self) {
        *self = EventsUi { detail_gen: self.detail_gen + 1, active_gen: self.active_gen + 1, ..EventsUi::new() };
    }

    pub(super) fn new() -> EventsUi {
        EventsUi {
            tab: Tab::Arenas,
            list_kind: 0,
            arenas: Load::Idle,
            swiss: Load::Idle,
            my_teams: Vec::new(),
            mine_kind: 0,
            played: Load::Idle,
            created: Load::Idle,
            detail: None,
            detail_gen: 0,
            password: String::new(),
            typing: false,
            team_choice: String::new(),
            busy: false,
            result: None,
            active: None,
            active_gen: 0,
            game_alert: None,
            seen_games: Vec::new(),
            restored: false,
        }
    }
}

/// "starts in 13 minutes", "ends in 1 hour", "finished 2026-12-01".
fn arena_when(a: &Arena) -> String {
    let now = now_ms();
    match a.status {
        10 if a.starts_at > now => format!("starts in {}", span_words((a.starts_at - now) / 1000)),
        10 => "starting".into(),
        20 if a.finishes_at > now => format!("ends in {}", span_words((a.finishes_at - now) / 1000)),
        20 => "ending".into(),
        _ => format!("finished {}", date_of(a.finishes_at)),
    }
}

fn swiss_when(sw: &Swiss) -> String {
    match sw.status.as_str() {
        "created" => match sw.next_round_in {
            Some(s) => format!("starts in {}", span_words(s as i64)),
            None => format!("starts {}", date_of(sw.starts_at)),
        },
        "started" => format!(
            "round {} of {}{}",
            sw.round,
            sw.rounds,
            sw.next_round_in.map(|s| format!(", next in {}", span_words(s as i64))).unwrap_or_default()
        ),
        _ => format!("finished, {} rounds", sw.rounds),
    }
}

fn speed_pill(limit: u32, inc: u32, variant: &str) -> gpui::Div {
    let speed = li_events::speed_of(limit, inc);
    if !variant.is_empty() && variant != "standard" {
        pill(li_social::perf_label(variant), th().muted)
    } else {
        pill(li_social::perf_label(speed), if matches!(speed, "rapid" | "classical") { th().brass } else { th().muted })
    }
}

const SPEED_NOTE: &str = "Lichess lets apps like this one play tournament games at rapid or classical speed only. Play faster tournaments on lichess.org.";

impl ChessApp {
    pub(super) fn open_events(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Events;
        if !self.events.restored {
            self.events.restored = true;
            if let Some(t) = self.pref("events.tab").and_then(|k| TABS.iter().find(|x| x.2 == k)).map(|x| x.0) {
                self.events.tab = t;
            }
        }
        self.events_load_tab(false, cx);
        cx.notify();
    }

    fn events_set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.events.tab = tab;
        self.events.detail = None;
        self.events.typing = false;
        if let Some((_, _, key)) = TABS.iter().find(|x| x.0 == tab) {
            self.set_pref("events.tab", *key);
        }
        self.events_load_tab(false, cx);
        cx.notify();
    }

    fn events_load_tab(&mut self, force: bool, cx: &mut Context<Self>) {
        match self.events.tab {
            Tab::Arenas => {
                if force || self.events.arenas.is_idle() {
                    self.events.arenas = Load::Loading;
                    self.in_account(cx, li_events::arena_lists, |t, r, _| {
                        if let Ok(l) = &r {
                            // Show what exists: playing now, else starting soon.
                            if t.events.list_kind == 0 && l.started.is_empty() {
                                t.events.list_kind = 1;
                            }
                        }
                        t.events.arenas = Load::from(r)
                    });
                }
            }
            Tab::Swiss => {
                if (force || self.events.swiss.is_idle()) && self.signed_in() {
                    let (me, token) = (self.cfg.lichess_username.clone(), self.token.clone());
                    self.events.swiss = Load::Loading;
                    self.in_account(
                        cx,
                        move || -> Result<(Vec<(String, String)>, Vec<Swiss>), String> {
                            let teams = li_social::teams_of(&me, token.as_deref())?;
                            let mut all = Vec::new();
                            for t in teams.iter().take(12) {
                                if let Ok(list) = li_events::team_swiss(&t.id, 6) {
                                    all.extend(list.into_iter().map(|mut s| {
                                        s.team = t.name.clone();
                                        s
                                    }));
                                }
                            }
                            let rank = |s: &Swiss| match s.status.as_str() {
                                "started" => 0,
                                "created" => 1,
                                _ => 2,
                            };
                            all.sort_by_key(|s| (rank(s), if rank(s) == 2 { -s.starts_at } else { s.starts_at }));
                            Ok((teams.into_iter().map(|t| (t.id, t.name)).collect(), all))
                        },
                        |t, r, _| match r {
                            Ok((teams, list)) => {
                                t.events.my_teams = teams;
                                t.events.swiss = Load::Ready(list);
                            }
                            Err(e) => t.events.swiss = Load::Failed(e),
                        },
                    );
                }
            }
            Tab::Mine => {
                let me = self.cfg.lichess_username.clone();
                if me.is_empty() {
                    return;
                }
                if self.events.mine_kind == 0 && (force || self.events.played.is_idle()) {
                    self.events.played = Load::Loading;
                    self.in_account(cx, move || li_events::played_by(&me, 40), |t, r, _| t.events.played = Load::from(r));
                } else if self.events.mine_kind == 1 && (force || self.events.created.is_idle()) {
                    self.events.created = Load::Loading;
                    self.in_account(cx, move || li_events::created_by(&me, 40), |t, r, _| t.events.created = Load::from(r));
                }
            }
        }
    }

    /// Show one tournament on the Tournaments screen.
    pub(super) fn events_open(&mut self, id: String, swiss: bool, cx: &mut Context<Self>) {
        self.screen = Screen::Events;
        self.events.restored = true;
        self.events.result = None;
        self.events.busy = false;
        self.events.password.clear();
        self.events.typing = false;
        self.events.team_choice.clear();
        self.events.detail = Some(if swiss {
            Detail::Swiss { id, data: Load::Loading, results: Load::Loading }
        } else {
            Detail::Arena { id, data: Load::Loading, page: 1 }
        });
        self.events_reload_detail(cx);
        cx.notify();
    }

    fn events_reload_detail(&mut self, cx: &mut Context<Self>) {
        self.events.detail_gen += 1;
        let generation = self.events.detail_gen;
        let token = self.token.clone();
        match &self.events.detail {
            Some(Detail::Arena { id, page, .. }) => {
                let (id, page) = (id.clone(), *page);
                self.in_account(cx, move || li_events::arena(&id, page, token.as_deref()), move |t, r, cx| {
                    if t.events.detail_gen != generation {
                        return;
                    }
                    if let Ok(a) = &r {
                        t.events_note_arena(a, cx);
                    }
                    if let Some(Detail::Arena { data, .. }) = &mut t.events.detail {
                        *data = Load::from(r);
                    }
                });
            }
            Some(Detail::Swiss { id, .. }) => {
                let id = id.clone();
                self.in_account(
                    cx,
                    move || (li_events::swiss(&id, token.as_deref()), li_events::swiss_results(&id, 2000)),
                    move |t, (s, r), _| {
                        if t.events.detail_gen != generation {
                            return;
                        }
                        if let Some(Detail::Swiss { data, results, .. }) = &mut t.events.detail {
                            *data = Load::from(s);
                            *results = Load::from(r);
                        }
                    },
                );
            }
            None => {}
        }
    }

    /// What a fresh arena answer tells us about the user's own participation.
    fn events_note_arena(&mut self, a: &ArenaFull, cx: &mut Context<Self>) {
        let id = a.arena.id.clone();
        if a.finished || a.me.as_ref().is_some_and(|m| m.withdraw) {
            if self.events.active.as_deref() == Some(id.as_str()) {
                self.events.active = None;
            }
            return;
        }
        // Only the arena joined from this app: a game there opens the Play screen.
        if self.events.active.as_deref() != Some(id.as_str()) {
            return;
        }
        if let Some(me) = &a.me {
            let g = me.game_id.clone();
            if !g.is_empty() && !self.events.seen_games.contains(&g) {
                self.events.seen_games.push(g.clone());
                if matches!(self.screen, Screen::Events) && !self.play.in_running_game() {
                    self.open_play(cx);
                } else {
                    self.events.game_alert = Some(g);
                }
            }
        }
    }

    /// Make sure the Lichess event stream runs, so tournament games reach the Play screen.
    fn events_ensure_stream(&mut self, cx: &mut Context<Self>) {
        self.ensure_play_running(cx);
    }

    /// Follow a joined arena: refresh it every 10 seconds and renew `pairMeAsap` every 40.
    fn events_activate(&mut self, id: String, cx: &mut Context<Self>) {
        self.events.active = Some(id.clone());
        self.events.active_gen += 1;
        let generation = self.events.active_gen;
        self.events_ensure_stream(cx);
        cx.spawn(async move |this, cx| {
            let mut tick = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_secs(10)).await;
                tick += 1;
                let alive = this.update(cx, |t, cx| {
                    if t.events.active_gen != generation || t.events.active.as_deref() != Some(id.as_str()) {
                        return false;
                    }
                    let Some(token) = t.token.clone() else {
                        t.events.active = None;
                        return false;
                    };
                    let showing = t.events.detail.as_ref().is_some_and(|d| d.id() == id);
                    let page = match &t.events.detail {
                        Some(Detail::Arena { id: d, page, .. }) if *d == id => *page,
                        _ => 1,
                    };
                    let renew = tick % 4 == 0;
                    let (i, dg) = (id.clone(), t.events.detail_gen);
                    t.in_account(
                        cx,
                        move || {
                            let a = li_events::arena(&i, page, Some(&token));
                            if let Ok(full) = &a {
                                let free = full.me.as_ref().is_some_and(|m| !m.withdraw && m.game_id.is_empty());
                                if renew && full.started && !full.finished && free {
                                    let _ = li_events::join_arena(&token, &i, "", "", true);
                                }
                            }
                            a
                        },
                        move |t, r, cx| {
                            if let Ok(a) = &r {
                                t.events_note_arena(a, cx);
                            }
                            if showing && t.events.detail_gen == dg {
                                if let Some(Detail::Arena { data, .. }) = &mut t.events.detail {
                                    if r.is_ok() {
                                        *data = Load::from(r);
                                    }
                                }
                            }
                        },
                    );
                    true
                });
                if !matches!(alive, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    fn events_join(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        if self.events.busy {
            return;
        }
        let (pw, team) = (self.events.password.clone(), self.events.team_choice.clone());
        match &self.events.detail {
            Some(Detail::Arena { id, data, .. }) => {
                let a = data.ready().cloned();
                let already = a.as_ref().is_some_and(|a| a.me.as_ref().is_some_and(|m| !m.withdraw));
                if a.as_ref().is_some_and(|a| !a.teams.is_empty()) && team.is_empty() && !already {
                    self.events.result = Some(Err("This is a team battle: pick the team you play for.".into()));
                    cx.notify();
                    return;
                }
                let started = a.as_ref().is_some_and(|a| a.started);
                let id = id.clone();
                self.events.busy = true;
                self.events.result = None;
                self.in_account(cx, {
                    let id = id.clone();
                    move || li_events::join_arena(&token, &id, &pw, &team, started)
                }, move |t, r, cx| {
                    if t.events.detail.as_ref().is_none_or(|d| d.id() != id) {
                        return;
                    }
                    t.events.busy = false;
                    match r {
                        Ok(()) => {
                            t.events.result = Some(Ok(if started {
                                "You joined. Lichess pairs you as soon as an opponent is free.".into()
                            } else {
                                "You joined. Your first game starts when the tournament begins.".into()
                            }));
                            t.events.password.clear();
                            t.events.typing = false;
                            t.events_activate(id, cx);
                            t.events_reload_detail(cx);
                        }
                        Err(e) => t.events.result = Some(Err(e)),
                    }
                });
            }
            Some(Detail::Swiss { id, .. }) => {
                let id = id.clone();
                self.events.busy = true;
                self.events.result = None;
                let asked = id.clone();
                self.in_account(cx, move || li_events::join_swiss(&token, &id, &pw), move |t, r, cx| {
                    if t.events.detail.as_ref().is_none_or(|d| d.id() != asked) {
                        return;
                    }
                    t.events.busy = false;
                    match r {
                        Ok(()) => {
                            t.events.result = Some(Ok("You joined. Lichess pairs every round at its set time.".into()));
                            t.events.password.clear();
                            t.events.typing = false;
                            t.events_ensure_stream(cx);
                            t.events_reload_detail(cx);
                        }
                        Err(e) => t.events.result = Some(Err(e)),
                    }
                });
            }
            None => {}
        }
        cx.notify();
    }

    fn events_withdraw(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else { return };
        let Some(d) = &self.events.detail else { return };
        let swiss = matches!(d, Detail::Swiss { .. });
        let id = d.id().to_string();
        if self.events.active.as_deref() == Some(id.as_str()) {
            self.events.active = None;
        }
        self.events.busy = true;
        self.events.result = None;
        self.in_account(
            cx,
            move || if swiss { li_events::withdraw_swiss(&token, &id) } else { li_events::withdraw_arena(&token, &id) },
            |t, r, cx| {
                t.events.busy = false;
                t.events.result = Some(r.map(|_| "Done. You will not be paired until you join again.".to_string()));
                t.events_reload_detail(cx);
            },
        );
        cx.notify();
    }

    pub(super) fn events_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        if ks.key == "escape" {
            if self.events.typing {
                self.events.typing = false;
            } else {
                self.events.detail = None;
                self.events_load_tab(false, cx);
            }
        } else if self.events.typing {
            if ks.key == "enter" {
                self.events_join(cx);
                return;
            }
            edit_free(&mut self.events.password, ks, cx, 100);
        } else {
            return;
        }
        cx.notify();
    }

    // ----- rendering -----------------------------------------------------------

    pub(super) fn render_events(&mut self, _sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let tab = self.events.tab;
        let mut tabs = shell::seg_box().w(u(460.));
        for (t, label, key) in TABS {
            tabs = tabs.child(
                shell::seg_button(SharedString::from(format!("etab-{key}")), label, t == tab && self.events.detail.is_none())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.events_set_tab(t, cx))),
            );
        }
        let mut content = div()
            .child(shell::page_title("Tournaments", "Arenas and Swiss events on Lichess: join, follow the standings, play your games."))
            .children(self.signin_upgrade_banner(cx))
            .child(tabs)
            .child(self.events_play_card(cx));
        let body = if self.events.detail.is_some() {
            self.render_events_detail(cx)
        } else {
            match tab {
                Tab::Arenas => self.render_events_arenas(cx),
                Tab::Swiss => self.render_events_swiss(cx),
                Tab::Mine => self.render_events_mine(cx),
            }
        };
        content = content.child(body);
        let scroll_id = match &self.events.detail {
            Some(d) => SharedString::from(format!("events-{}", d.id())),
            None => SharedString::from(format!("events-tab-{}", tab as usize)),
        };
        page(gpui::ElementId::Name(scroll_id), content)
    }

    /// Where tournament games are played.
    fn events_play_card(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        if !self.signed_in() {
            return muted("Sign in to Lichess under Accounts to join tournaments. You can browse them without signing in.");
        }
        let alert = self.events.game_alert.is_some();
        let mut c = card()
            .p(u(14.))
            .flex()
            .items_center()
            .gap(u(14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(if alert {
                        "Your tournament game has started"
                    } else {
                        "Your games open on the Play screen automatically"
                    }))
                    .child(faint(SPEED_NOTE)),
            )
            .child(button("events-play", "Go to Play", alert).flex_shrink_0().on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.events.game_alert = None;
                t.open_play(cx)
            })));
        if alert {
            c = c.border_color(rgb(th().brass));
        }
        if let Some(id) = self.events.active.clone() {
            let name = match &self.events.detail {
                Some(Detail::Arena { id: d, data: Load::Ready(a), .. }) if *d == id => a.arena.name.clone(),
                _ => "an arena".into(),
            };
            c = div().flex().flex_col().gap(u(6.)).child(c).child(faint(format!(
                "You are playing in {name}. Keep this app open: it asks Lichess to pair you after each game."
            )));
        }
        c
    }

    fn events_arena_row(&self, prefix: &'static str, i: usize, a: &Arena, extra: Option<String>, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let id = a.id.clone();
        let mut facts = vec![a.clock(), if a.rated { "rated".into() } else { "casual".into() }, format!("{} players", a.players)];
        if a.max_rating > 0 {
            facts.push(format!("rated {} or less", a.max_rating));
        }
        if let Some(e) = extra {
            facts.push(e);
        }
        list_row((prefix, i))
            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.events_open(id.clone(), false, cx)))
            .child(speed_pill(a.limit, a.inc, &a.variant).w(u(128.)).justify_center())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(a.name.clone()))
                    .child(faint(facts.join(" · "))),
            )
            .child(div().flex_shrink_0().text_size(u(12.)).text_color(rgb(th().muted)).child(arena_when(a)))
    }

    fn render_events_arenas(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(8.));
        let kind = self.events.list_kind;
        let counts = self.events.arenas.ready().map(|l| [l.started.len(), l.created.len(), l.finished.len()]).unwrap_or_default();
        let mut chips = div().flex().flex_wrap().items_center().gap(u(6.));
        for (k, label) in [(0u8, "Playing now"), (1, "Starting soon"), (2, "Finished")] {
            let text = if counts[k as usize] > 0 { format!("{label} ({})", counts[k as usize]) } else { label.to_string() };
            chips = chips.child(chip(SharedString::from(format!("ak-{k}")), text, kind == k).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.events.list_kind = k;
                cx.notify()
            })));
        }
        chips = chips.child(div().flex_1()).child(
            button("arena-refresh", "Refresh", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.events_load_tab(true, cx);
                cx.notify()
            })),
        );
        c = c.child(chips);
        if let Some(s) = load_state(&self.events.arenas, "Loading tournaments…", None, |_| false) {
            return c.child(s);
        }
        let lists = self.events.arenas.ready().cloned().unwrap_or_default();
        let list = match kind {
            0 => lists.started,
            1 => lists.created,
            _ => lists.finished,
        };
        if list.is_empty() {
            return c.child(muted("No tournaments here right now. Try another list."));
        }
        for (i, a) in list.iter().enumerate() {
            let extra = (!a.winner.is_empty()).then(|| format!("won by {}", a.winner));
            c = c.child(self.events_arena_row("arena", i, a, extra, cx));
        }
        c
    }

    fn render_events_swiss(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(8.)).child(
            div()
                .flex()
                .items_center()
                .child(heading("Swiss tournaments of your teams").flex_1())
                .child(button("swiss-refresh", "Refresh", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.events_load_tab(true, cx);
                    cx.notify()
                }))),
        );
        if !self.signed_in() {
            return c.child(muted("Sign in to Lichess under Accounts to see the Swiss tournaments of your teams. Swiss events are open to team members only."));
        }
        if let Some(s) = load_state(
            &self.events.swiss,
            "Loading your teams' tournaments…",
            Some("Your teams have no Swiss tournaments. Join a team under Community, Teams."),
            |l| l.is_empty(),
        ) {
            return c.child(s);
        }
        for (i, sw) in self.events.swiss.ready().cloned().unwrap_or_default().into_iter().enumerate() {
            let id = sw.id.clone();
            let facts = [
                sw.clock(),
                if sw.rated { "rated".into() } else { "casual".into() },
                format!("{} rounds", sw.rounds),
                format!("{} players", sw.players),
                sw.team.clone(),
            ];
            c = c.child(
                list_row(("swiss", i))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.events_open(id.clone(), true, cx)))
                    .child(speed_pill(sw.limit, sw.inc, &sw.variant).w(u(128.)).justify_center())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(sw.name.clone()))
                            .child(faint(facts.join(" · "))),
                    )
                    .child(div().flex_shrink_0().text_size(u(12.)).text_color(rgb(th().muted)).child(swiss_when(&sw))),
            );
        }
        c
    }

    fn render_events_mine(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let kind = self.events.mine_kind;
        let mut chips = div().flex().gap(u(6.));
        for (k, label) in [(0u8, "Played"), (1, "Created")] {
            chips = chips.child(chip(SharedString::from(format!("mk-{k}")), label, kind == k).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.events.mine_kind = k;
                t.events_load_tab(false, cx);
                cx.notify()
            })));
        }
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(8.)).child(chips);
        if self.cfg.lichess_username.is_empty() {
            return c.child(muted("Sign in to Lichess under Accounts to see your tournaments."));
        }
        if kind == 0 {
            if let Some(s) = load_state(&self.events.played, "Loading…", Some("You have not played an arena yet."), |l| l.is_empty()) {
                return c.child(s);
            }
            for (i, p) in self.events.played.ready().cloned().unwrap_or_default().iter().enumerate() {
                let extra = Some(format!("you: #{} with {} points in {} games", p.rank, p.score, p.games));
                c = c.child(self.events_arena_row("played", i, &p.arena, extra, cx));
            }
        } else {
            if let Some(s) = load_state(&self.events.created, "Loading…", Some("You have not created an arena."), |l| l.is_empty()) {
                return c.child(s);
            }
            for (i, a) in self.events.created.ready().cloned().unwrap_or_default().iter().enumerate() {
                c = c.child(self.events_arena_row("created", i, a, None, cx));
            }
        }
        c
    }

    fn render_events_detail(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let back = div().flex().gap(u(8.)).child(button("t-back", "Back to the list", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.events.detail = None;
            t.events.typing = false;
            t.events_load_tab(false, cx);
            cx.notify()
        }))).child(button("t-refresh", "Refresh", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.events_reload_detail(cx);
            cx.notify()
        })));
        let body = match &self.events.detail {
            Some(Detail::Arena { .. }) => self.render_events_arena(cx),
            Some(Detail::Swiss { .. }) => self.render_events_swiss_page(cx),
            None => div(),
        };
        div().flex().flex_col().gap(u(16.)).child(back).child(body)
    }

    /// Join / withdraw controls shared by both kinds.
    fn events_join_box(&mut self, joined: bool, resume: bool, started: bool, finished: bool, playable: bool, private: bool, teams: &[(String, String)], join_with: &[String], cx: &mut Context<Self>) -> gpui::Div {
        let mut c = card().p(u(20.)).flex().flex_col().gap(u(10.));
        if finished {
            return c.child(muted("This tournament is over."));
        }
        if !self.signed_in() {
            return c.child(muted("Sign in to Lichess under Accounts to join tournaments."));
        }
        if !self.has_scope("tournament:write") {
            return c.child(muted("Sign in to Lichess again to join tournaments from here."));
        }
        let busy = self.events.busy;
        if joined {
            c = c.child(div().flex().items_center().gap(u(10.)).child(pill("You are in", th().win)).child(
                button("t-withdraw", if busy { "Working…" } else if started { "Pause" } else { "Withdraw" }, false)
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        if !t.events.busy {
                            t.events_withdraw(cx)
                        }
                    })),
            ));
            if resume {
                c = c.child(muted("You joined this arena earlier. Ask Lichess to pair you from here to play your next game.")).child(
                    div().flex().child(button("t-resume", if busy { "Working…" } else { "Pair me" }, true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        if !t.events.busy {
                            t.events_join(cx)
                        }
                    }))),
                );
            }
        } else if !playable {
            c = c.child(muted(SPEED_NOTE));
        } else {
            if !teams.is_empty() {
                let mine: Vec<(String, String)> = teams
                    .iter()
                    .filter(|(id, _)| join_with.contains(id) || self.events.my_teams.iter().any(|m| m.0 == *id))
                    .cloned()
                    .collect();
                let shown = if mine.is_empty() { teams.to_vec() } else { mine };
                let mut row = div().flex().flex_wrap().gap(u(6.));
                for (id, name) in shown {
                    let on = self.events.team_choice == id;
                    row = row.child(chip(SharedString::from(format!("tb-{id}")), name, on).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        t.events.team_choice = id.clone();
                        cx.notify()
                    })));
                }
                c = c.child(heading("Team battle: play for")).child(row);
            }
            if private {
                c = c.child(div().id("t-pw").on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.events.typing = true;
                    cx.notify()
                })).child(text_box(&self.events.password, "Tournament password or entry code", self.events.typing, true)));
            }
            c = c.child(div().flex().child(button("t-join", if busy { "Joining…" } else { "Join" }, true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    if !t.events.busy {
                        t.events_join(cx)
                    }
                }))));
        }
        c.children(self.events.result.clone().map(|r| match r {
            Ok(t) => ok_line(t),
            Err(e) => error_line(e),
        }))
    }

    fn events_standings(&mut self, list: &[Standing], swiss: bool, cx: &mut Context<Self>) -> gpui::Div {
        let me = self.cfg.lichess_username.to_lowercase();
        let mut col = div().flex().flex_col();
        for (i, st) in list.iter().enumerate() {
            let name = st.name.clone();
            let mine = !me.is_empty() && st.name.to_lowercase() == me;
            let score = if swiss { social_view::half(st.score as f64 / 2.0) } else { st.score.to_string() };
            let mut row = list_row(("stand", i))
                .min_h(u(36.))
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.social_open_profile(name.clone(), cx)))
                .child(div().w(u(40.)).text_color(rgb(th().muted)).font_weight(FontWeight::BOLD).child(format!("{}", st.rank)))
                .child(titled(&st.name, &st.title, 14.).flex_1())
                .child(div().w(u(50.)).text_size(u(12.)).text_color(rgb(th().muted)).child(st.rating.to_string()));
            if !swiss {
                row = row.child(div().w(u(220.)).text_size(u(12.)).text_color(rgb(th().faint)).truncate().child(st.sheet.clone()));
            } else if st.performance > 0 {
                row = row.child(div().w(u(110.)).text_size(u(12.)).text_color(rgb(th().faint)).child(format!("performance {}", st.performance)));
            }
            row = row
                .child(div().w(u(18.)).children(st.fire.then(|| div().size(u(8.)).rounded(round_r()).bg(rgb(th().loss)))))
                .child(div().w(u(44.)).text_size(u(15.)).font_weight(FontWeight::BOLD).child(score));
            if mine {
                row = row.bg(hex_alpha(th().brass, 0.14));
            }
            col = col.child(row);
        }
        col
    }

    fn render_events_arena(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let Some(Detail::Arena { data, page, .. }) = &self.events.detail else { return div() };
        let page = *page;
        let a = match data {
            Load::Ready(a) => a.clone(),
            other => return card().p(u(20.)).child(load_state(other, "Loading the tournament…", None, |_| false).unwrap_or_else(|| div())),
        };
        let ar = &a.arena;
        let status = if a.finished {
            format!("Finished {}", date_of(ar.finishes_at))
        } else if a.started {
            format!("Playing now, ends in {}", span_words(a.seconds_to_finish as i64))
        } else if a.seconds_to_start > 0 {
            format!("Starts in {}", span_words(a.seconds_to_start as i64))
        } else {
            format!("Starts {}", date_of(ar.starts_at))
        };
        let mut facts = vec![
            ar.clock(),
            if ar.variant.is_empty() || ar.variant == "standard" { li_social::perf_label(&ar.perf) } else { ar.variant_name.clone() },
            if ar.rated { "rated".into() } else { "casual".into() },
            format!("{} minutes", ar.minutes),
            format!("{} players", ar.players),
        ];
        if !ar.created_by.is_empty() {
            facts.push(format!("by {}", ar.created_by));
        }
        if a.berserkable {
            facts.push("berserk allowed".into());
        }
        let mut head = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(8.))
            .child(div().flex().items_center().gap(u(10.)).child(speed_pill(ar.limit, ar.inc, &ar.variant)).child(
                div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).child(ar.name.clone()),
            ))
            .child(muted(facts.join(" · ")))
            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(status));
        if !a.description.is_empty() {
            head = head.child(div().text_size(u(13.)).child(a.description.clone()));
        }
        for (cond, ok) in &a.conditions {
            head = head.child(
                div()
                    .text_size(u(13.))
                    .text_color(rgb(if *ok { th().win } else { th().loss }))
                    .child(format!("{} {cond}", if *ok { "Met:" } else { "Not met:" })),
            );
        }
        if !a.accepted && !a.finished {
            head = head.child(error_line("You do not meet all the entry conditions yet."));
        }
        if let Some(me) = &a.me {
            if me.rank > 0 {
                head = head.child(div().text_size(u(14.)).text_color(rgb(th().brass)).font_weight(FontWeight::SEMIBOLD).child(format!("You are ranked #{}", me.rank)));
            }
        }
        let joined = a.me.as_ref().is_some_and(|m| !m.withdraw) || self.events.active.as_deref() == Some(ar.id.as_str());
        let resume = joined && a.started && !a.finished && ar.playable_here() && self.events.active.as_deref() != Some(ar.id.as_str());
        let join = self.events_join_box(joined, resume, a.started, a.finished, ar.playable_here(), a.private, &a.teams, &a.join_with, cx);
        let mut col = div().flex().flex_col().gap(u(16.)).child(head).child(join);
        if !a.podium.is_empty() {
            let mut pod = div().flex().gap(u(10.));
            for p in &a.podium {
                pod = pod.child(
                    div()
                        .flex_1()
                        .p(u(14.))
                        .rounded(rad(10.))
                        .bg(rgb(th().raised))
                        .flex()
                        .flex_col()
                        .gap(u(2.))
                        .child(div().text_size(u(12.)).text_color(rgb(th().brass)).font_weight(FontWeight::BOLD).child(format!("#{}", p.rank)))
                        .child(titled(&p.name, &p.title, 15.))
                        .child(faint(format!(
                            "{} points{}",
                            p.score,
                            if p.performance > 0 { format!(" · performance {}", p.performance) } else { String::new() }
                        ))),
                );
            }
            col = col.child(card().p(u(20.)).flex().flex_col().gap(u(10.)).child(heading("Podium")).child(pod));
        }
        let mut st = card().p(u(20.)).flex().flex_col().gap(u(6.)).child(heading("Standings"));
        if a.standings.is_empty() {
            st = st.child(muted(if a.started || a.finished { "No players on this page." } else { "Nobody has joined yet." }));
        } else {
            let rows = self.events_standings(&a.standings, false, cx);
            st = st.child(rows);
        }
        let more = a.standings.len() >= 10;
        let pager = div()
            .flex()
            .items_center()
            .gap(u(10.))
            .pt(u(6.))
            .child(button("st-prev", "Previous", false).when(page <= 1, |b| b.opacity(0.4)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                if page > 1 {
                    t.events_page(page - 1, cx)
                }
            })))
            .child(muted(format!("Page {page}")))
            .child(button("st-next", "Next", false).when(!more, |b| b.opacity(0.4)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                if more {
                    t.events_page(page + 1, cx)
                }
            })));
        col.child(st.child(pager))
    }

    fn events_page(&mut self, p: u32, cx: &mut Context<Self>) {
        if let Some(Detail::Arena { page, .. }) = &mut self.events.detail {
            *page = p;
        }
        self.events_reload_detail(cx);
        cx.notify();
    }

    fn render_events_swiss_page(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let Some(Detail::Swiss { data, results, .. }) = &self.events.detail else { return div() };
        let sw = match data {
            Load::Ready(s) => s.clone(),
            other => return card().p(u(20.)).child(load_state(other, "Loading the tournament…", None, |_| false).unwrap_or_else(|| div())),
        };
        let res: Vec<Standing> = results.ready().cloned().unwrap_or_default();
        let res_state = load_state(results, "Loading standings…", Some("Nobody has joined yet."), |l| l.is_empty());
        let me = self.cfg.lichess_username.to_lowercase();
        let joined = !me.is_empty() && res.iter().any(|s| s.name.to_lowercase() == me && !s.withdraw);
        let facts = [
            sw.clock(),
            if sw.rated { "rated".into() } else { "casual".into() },
            format!("{} rounds", sw.rounds),
            format!("{} players", sw.players),
            format!("by {}", sw.created_by),
        ];
        let mut head = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(8.))
            .child(div().flex().items_center().gap(u(10.)).child(speed_pill(sw.limit, sw.inc, &sw.variant)).child(
                div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).child(sw.name.clone()),
            ))
            .child(muted(facts.join(" · ")))
            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(capitalize(&swiss_when(&sw))));
        if sw.ongoing > 0 {
            head = head.child(muted(format!("{} games being played", sw.ongoing)));
        }
        for (cond, ok) in &sw.conditions {
            head = head.child(
                div()
                    .text_size(u(13.))
                    .text_color(rgb(if *ok { th().win } else { th().loss }))
                    .child(format!("{} {cond}", if *ok { "Met:" } else { "Not met:" })),
            );
        }
        if !sw.accepted && sw.status != "finished" {
            head = head.child(error_line("You do not meet all the entry conditions yet."));
        }
        let join = self.events_join_box(joined, false, sw.status == "started", sw.status == "finished", sw.playable_here(), true, &[], &[], cx);
        let mut st = card().p(u(20.)).flex().flex_col().gap(u(6.)).child(heading("Standings"));
        if let Some(s) = res_state {
            st = st.child(s);
        } else {
            let rows = self.events_standings(&res[..res.len().min(150)], true, cx);
            st = st.child(rows);
            if res.len() > 150 {
                st = st.child(faint(format!("And {} more players.", res.len() - 150)));
            }
        }
        div().flex().flex_col().gap(u(16.)).child(head).child(join).child(st)
    }
}
