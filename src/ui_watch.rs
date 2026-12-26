//! Watch: Lichess TV, live games, broadcasts and streamers.
//!
//! One network stream at a time (the TV feed or one game), run on a thread and handed to
//! the UI through a channel. A poller started by `open_watch` reads it every 100 ms and
//! stops everything as soon as another screen is shown. Broadcast rounds are polled
//! every 10 seconds while they are being played.

use super::*;
use crate::li_watch::{self as lw, BGame, Broadcast, FeedMsg, GameLine, Ply, RoundGames, Streamer, Tour, TvChannel, WPlayer};
use crate::play::format_clock;
use board_view::mini_board;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const BROADCAST_POLL: Duration = Duration::from_secs(10);
const RETRY_AFTER: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tab {
    Tv,
    Broadcasts,
    Streamers,
    Find,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::Tv => "tv",
            Tab::Broadcasts => "broadcasts",
            Tab::Streamers => "streamers",
            Tab::Find => "find",
        }
    }
    fn from_key(k: &str) -> Tab {
        match k {
            "broadcasts" => Tab::Broadcasts,
            "streamers" => Tab::Streamers,
            "find" => Tab::Find,
            _ => Tab::Tv,
        }
    }
}

/// Messages from the stream thread. The number is the stream generation: old ones are ignored.
enum Msg {
    Tv(u64, FeedMsg),
    Game(u64, GameLine),
    Ended(u64, Option<String>),
}

#[derive(Clone, Copy, PartialEq)]
enum Src {
    Tv,
    Lichess,
    Broadcast,
}

/// The game shown big: a TV game, any Lichess game, or a broadcast game.
struct Watched {
    src: Src,
    id: String,
    round_id: String,
    white: WPlayer,
    black: WPlayer,
    /// Speed, rated, round: one line under the status.
    info: String,
    plies: Vec<Ply>,
    /// Position shown; None follows the latest one.
    cursor: Option<usize>,
    flipped: bool,
    /// Set when the game is over, in words.
    result: Option<String>,
    winner: Option<Color>,
    /// When the latest clocks arrived.
    updated: Instant,
    /// Broadcasts: clocks of the latest position (ms) and seconds already thought then.
    live_clocks: Option<(Option<u64>, Option<u64>)>,
    think_s: u64,
    error: Option<String>,
    /// A restarted stream sends everything again: start over at its first position.
    reset_on_next: bool,
}

impl Watched {
    fn new(src: Src, id: &str) -> Watched {
        Watched {
            src,
            id: id.to_string(),
            round_id: String::new(),
            white: WPlayer::default(),
            black: WPlayer::default(),
            info: String::new(),
            plies: Vec::new(),
            cursor: None,
            flipped: false,
            result: None,
            winner: None,
            updated: Instant::now(),
            live_clocks: None,
            think_s: 0,
            error: None,
            reset_on_next: false,
        }
    }

    fn view(&self) -> usize {
        let last = self.plies.len().saturating_sub(1);
        self.cursor.map_or(last, |c| c.min(last))
    }

    fn at_latest(&self) -> bool {
        self.view() + 1 >= self.plies.len()
    }

    /// Clock of one side at the shown position, counting down at the latest one.
    fn clock(&self, c: Color, now: Instant) -> Option<u64> {
        let i = self.view();
        let ply = self.plies.get(i)?;
        let pick = |w: Option<u64>, b: Option<u64>| if c == Color::White { w } else { b };
        let latest = self.at_latest();
        let base = match (latest, self.live_clocks) {
            (true, Some((w, b))) => pick(w, b).or(pick(ply.wc, ply.bc)),
            _ => pick(ply.wc, ply.bc),
        }?;
        if self.running() && latest && ply.turn() == c {
            let gone = now.saturating_duration_since(self.updated).as_millis() as u64 + self.think_s * 1000;
            Some(base.saturating_sub(gone))
        } else {
            Some(base)
        }
    }

    /// The clocks are ticking (game going on, both sides have moved).
    fn running(&self) -> bool {
        if self.result.is_some() {
            return false;
        }
        match self.src {
            Src::Broadcast => self.live_clocks.is_some(),
            _ => self.plies.last().is_some_and(|p| p.fullmove() > 1),
        }
    }

    fn url(&self) -> String {
        match self.src {
            Src::Broadcast => format!("{}/broadcast/-/-/{}/{}", lichess::HOST, self.round_id, self.id),
            _ => format!("{}/{}", lichess::HOST, self.id),
        }
    }

    fn step(&mut self, delta: i64) {
        let last = self.plies.len().saturating_sub(1) as i64;
        let to = (self.view() as i64 + delta).clamp(0, last) as usize;
        self.goto(to);
    }

    fn goto(&mut self, i: usize) {
        let last = self.plies.len().saturating_sub(1);
        self.cursor = if i >= last { None } else { Some(i) };
    }
}

pub(super) struct WatchUi {
    tab: Tab,
    loaded_prefs: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    generation: u64,
    stop: Option<Arc<AtomicBool>>,
    /// What the running stream follows ("tv:blitz", "game:abcdefgh").
    active: Option<String>,
    retry_at: Option<Instant>,
    stream_error: Option<String>,
    poller: bool,
    moves_scroll: gpui::ScrollHandle,
    scrolled_rows: usize,

    // TV
    channels: Vec<TvChannel>,
    channels_loading: bool,
    channels_error: Option<String>,
    channels_at: Option<Instant>,
    channel: String,
    tv: Option<Watched>,

    // A single game (Find, Streamers, Broadcasts)
    game: Option<Watched>,
    game_from: Tab,

    // Broadcasts
    list: Option<(Vec<Broadcast>, Vec<Broadcast>)>,
    list_loading: bool,
    list_error: Option<String>,
    tour: Option<Tour>,
    tour_loading: bool,
    tour_error: Option<String>,
    round_id: Option<String>,
    round: Option<RoundGames>,
    round_loading: bool,
    round_error: Option<String>,
    polled_at: Option<Instant>,
    pgn_loading: Option<(String, String)>,
    /// When the round on screen arrived (clocks count down from it).
    round_at: Option<Instant>,
    /// Increase with every player lookup and tournament request: late answers are dropped.
    lookup_gen: u64,
    tour_gen: u64,
    /// Last redraw for the ticking clocks of the round's boards.
    grid_drawn: Option<Instant>,

    // Streamers
    streamers: Option<Vec<Streamer>>,
    streamers_loading: bool,
    streamers_error: Option<String>,
    /// Streamer whose game is being looked up, or the note about them.
    streamer_busy: Option<String>,
    streamer_note: Option<(String, String)>,

    // Find a game
    game_input: String,
    user_input: String,
    /// 0 none, 1 game link, 2 username.
    field: u8,
    find_busy: bool,
    find_error: Option<String>,
}

impl WatchUi {
    pub(super) fn new() -> WatchUi {
        let (tx, rx) = channel();
        WatchUi {
            tab: Tab::Tv,
            loaded_prefs: false,
            tx,
            rx,
            generation: 0,
            stop: None,
            active: None,
            retry_at: None,
            stream_error: None,
            poller: false,
            moves_scroll: gpui::ScrollHandle::new(),
            scrolled_rows: 0,
            channels: Vec::new(),
            channels_loading: false,
            channels_error: None,
            channels_at: None,
            channel: "best".into(),
            tv: None,
            game: None,
            game_from: Tab::Find,
            list: None,
            list_loading: false,
            list_error: None,
            tour: None,
            tour_loading: false,
            tour_error: None,
            round_id: None,
            round: None,
            round_loading: false,
            round_error: None,
            polled_at: None,
            pgn_loading: None,
            round_at: None,
            lookup_gen: 0,
            tour_gen: 0,
            grid_drawn: None,
            streamers: None,
            streamers_loading: false,
            streamers_error: None,
            streamer_busy: None,
            streamer_note: None,
            game_input: String::new(),
            user_input: String::new(),
            field: 0,
            find_busy: false,
            find_error: None,
        }
    }

    fn stop_stream(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        // Whatever the stopped stream still sends is now ignored.
        self.generation += 1;
        self.active = None;
    }

    /// The game shown on the current tab, if any.
    fn shown(&self) -> Option<&Watched> {
        match self.tab {
            Tab::Tv => self.tv.as_ref(),
            t if t == self.game_from => self.game.as_ref(),
            _ => None,
        }
    }

    fn shown_mut(&mut self) -> Option<&mut Watched> {
        match self.tab {
            Tab::Tv => self.tv.as_mut(),
            t if t == self.game_from => self.game.as_mut(),
            _ => None,
        }
    }

    /// The stream the current view needs.
    fn wanted_stream(&self) -> Option<String> {
        match self.tab {
            Tab::Tv => Some(format!("tv:{}", self.channel)),
            t if t == self.game_from => match &self.game {
                Some(g) if g.src == Src::Lichess && g.result.is_none() && g.error.is_none() => Some(format!("game:{}", g.id)),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Typing a link or a name: any printable text, Backspace, Cmd+V.
fn edit_line(text: &mut String, ks: &gpui::Keystroke, cx: &mut Context<ChessApp>) {
    const MAX: usize = 120;
    if ks.modifiers.platform && ks.key == "v" {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            let room = MAX.saturating_sub(text.chars().count());
            text.extend(t.trim().chars().filter(|c| !c.is_control()).take(room));
        }
    } else if ks.key == "backspace" {
        text.pop();
    } else if !ks.modifiers.platform && !ks.modifiers.control {
        if let Some(ch) = &ks.key_char {
            if ch.chars().all(|c| !c.is_control()) && text.chars().count() < MAX {
                text.push_str(ch);
            }
        }
    }
}

fn result_text(status: &str, winner: Option<Color>) -> String {
    let side = |c: Color| if c == Color::White { "White" } else { "Black" };
    match (status, winner) {
        ("aborted", _) => "Game aborted".into(),
        ("noStart", _) => "The game never started".into(),
        ("outoftime", Some(w)) => format!("{} won on time", side(w)),
        ("variantEnd", Some(w)) => format!("{} won", side(w)),
        (st, Some(w)) => format!("{} won by {}", side(w), lichess::status_words(st)),
        ("outoftime", None) => "Draw: time ran out with too little material".into(),
        (st, None) => format!("Draw by {}", lichess::status_words(st)),
    }
}

fn speed_line(g: &lw::GameInfo) -> String {
    let mut parts = Vec::new();
    if !g.speed.is_empty() {
        let mut sp = capitalize(&g.speed);
        if let Some((i, inc)) = g.clock {
            let mins = if i % 60 == 0 { (i / 60).to_string() } else { format!("{:.1}", i as f64 / 60.0) };
            sp = format!("{sp} {mins}+{inc}");
        }
        parts.push(sp);
    }
    if g.variant != "standard" && !g.variant.is_empty() {
        parts.push(capitalize(&g.variant));
    }
    parts.push(if g.rated { "rated".into() } else { "casual".into() });
    parts.join(" · ")
}

/// "Starts in 3 h", "Started 20 min ago".
fn when_text(ms: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let mins = (ms - now) / 60_000;
    let span = |m: i64| {
        let m = m.abs();
        if m < 60 {
            format!("{} min", m.max(1))
        } else if m < 48 * 60 {
            format!("{} h", m / 60)
        } else {
            format!("{} days", m / (60 * 24))
        }
    };
    if mins >= 0 { format!("Starts in {}", span(mins)) } else { format!("Started {} ago", span(mins)) }
}

impl ChessApp {
    pub(super) fn open_watch(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Watch;
        if !self.watch.loaded_prefs {
            self.watch.loaded_prefs = true;
            if let Some(t) = self.pref("watch.tab") {
                self.watch.tab = Tab::from_key(t);
            }
            if let Some(c) = self.pref("watch.channel") {
                self.watch.channel = c.to_string();
            }
        }
        self.watch.retry_at = None;
        self.watch_tab_opened(cx);
        self.watch_sync(cx);
        if !self.watch.poller {
            self.watch.poller = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let keep = this.update(cx, |t, cx| t.watch_tick(cx));
                    if !matches!(keep, Ok(true)) {
                        return;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    /// Runs every 100 ms while the Watch screen is open. False ends the poller.
    fn watch_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(self.screen, Screen::Watch) {
            self.watch.stop_stream();
            self.watch.poller = false;
            return false;
        }
        let mut changed = false;
        while let Ok(msg) = self.watch.rx.try_recv() {
            self.watch_incoming(msg);
            changed = true;
        }
        self.watch_sync(cx);
        // Broadcast rounds being played: ask again every few seconds.
        let w = &self.watch;
        let round_live = w.round.as_ref().is_some_and(|r| r.round.ongoing || r.games.iter().any(BGame::playing));
        let due = w.polled_at.is_none_or(|at| at.elapsed() >= BROADCAST_POLL);
        if w.tab == Tab::Broadcasts && round_live && due && !w.round_loading {
            self.watch.polled_at = Some(Instant::now());
            self.load_round(false, cx);
            let big = self.watch.game.as_ref().filter(|g| g.src == Src::Broadcast && self.watch.game_from == Tab::Broadcasts);
            if big.is_some_and(|g| g.result.is_none()) {
                self.load_broadcast_pgn(cx);
            }
        }
        // The round's boards show clocks too: redraw them once a second.
        let w = &mut self.watch;
        let grid_tick = w.tab == Tab::Broadcasts
            && w.shown().is_none()
            && round_live
            && w.grid_drawn.is_none_or(|at| at.elapsed() >= Duration::from_secs(1));
        if grid_tick {
            w.grid_drawn = Some(Instant::now());
        }
        if changed || grid_tick || self.watch.shown().is_some_and(|g| g.running()) {
            cx.notify();
        }
        true
    }

    /// Start, stop or switch the stream to what the screen shows.
    fn watch_sync(&mut self, _cx: &mut Context<Self>) {
        let w = &mut self.watch;
        let wanted = w.wanted_stream();
        if wanted == w.active {
            return;
        }
        w.stop_stream();
        let Some(key) = wanted else { return };
        if w.retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        w.retry_at = None;
        w.generation += 1;
        let generation = w.generation;
        let stop = Arc::new(AtomicBool::new(false));
        w.stop = Some(stop.clone());
        w.active = Some(key.clone());
        let tx = w.tx.clone();
        if let Some(ch) = key.strip_prefix("tv:") {
            let ch = ch.to_string();
            std::thread::spawn(move || {
                let r = lw::stream_tv(&ch, &stop, |m| {
                    let _ = tx.send(Msg::Tv(generation, m));
                });
                let _ = tx.send(Msg::Ended(generation, r.err()));
            });
        } else if let Some(id) = key.strip_prefix("game:") {
            if let Some(g) = w.game.as_mut() {
                g.reset_on_next = !g.plies.is_empty();
            }
            let id = id.to_string();
            std::thread::spawn(move || {
                let r = lw::stream_game(&id, &stop, |l| {
                    let _ = tx.send(Msg::Game(generation, l));
                });
                let _ = tx.send(Msg::Ended(generation, r.err()));
            });
        }
    }

    fn watch_incoming(&mut self, msg: Msg) {
        let w = &mut self.watch;
        match msg {
            Msg::Tv(g, m) if g == w.generation => {
                w.stream_error = None;
                match m {
                    FeedMsg::Featured { id, flipped, white, black, fen } => {
                        let mut tv = Watched::new(Src::Tv, &id);
                        tv.white = white.0;
                        tv.black = black.0;
                        tv.flipped = flipped;
                        tv.plies.push(Ply::start(&fen, white.1.map(|s| s * 1000), black.1.map(|s| s * 1000)));
                        tv.info = w
                            .channels
                            .iter()
                            .find(|c| c.key == w.channel)
                            .map(|c| format!("{} channel", c.label))
                            .unwrap_or_default();
                        w.tv = Some(tv);
                        w.scrolled_rows = 0;
                    }
                    FeedMsg::Fen { fen, lm, wc, bc } => {
                        if let Some(tv) = w.tv.as_mut() {
                            if tv.plies.last().is_some_and(|p| p.fen == fen) {
                                return;
                            }
                            let (wc, bc) = (wc.map(|s| s * 1000), bc.map(|s| s * 1000));
                            let next = match tv.plies.last() {
                                Some(p) if !lm.is_empty() => p.next(&fen, &lm, wc, bc),
                                _ => Ply::start(&fen, wc, bc),
                            };
                            tv.plies.push(next);
                            tv.updated = Instant::now();
                        }
                    }
                }
            }
            Msg::Game(g, line) if g == w.generation => {
                w.stream_error = None;
                let Some(game) = w.game.as_mut() else { return };
                match line {
                    GameLine::Info(info) => {
                        if info.id != game.id && !info.id.is_empty() {
                            return;
                        }
                        game.white = info.white.clone();
                        game.black = info.black.clone();
                        game.info = speed_line(&info);
                        if let Some(st) = &info.status {
                            game.result = Some(result_text(st, info.winner));
                            game.winner = info.winner;
                        }
                    }
                    GameLine::Pos { fen, lm, wc, bc } => {
                        if game.reset_on_next {
                            game.reset_on_next = false;
                            game.plies.clear();
                        }
                        let (wc, bc) = (wc.map(|s| s * 1000), bc.map(|s| s * 1000));
                        let next = match game.plies.last() {
                            Some(p) if !lm.is_empty() => p.next(&fen, &lm, wc, bc),
                            _ => Ply::start(&fen, wc, bc),
                        };
                        game.plies.push(next);
                        game.updated = Instant::now();
                    }
                }
            }
            Msg::Ended(g, err) if g == w.generation => {
                w.stop = None;
                w.active = None;
                let on_game = w.active_is_game();
                if let (true, Some(game)) = (on_game, w.game.as_mut()) {
                    if game.plies.is_empty() && game.result.is_none() {
                        // Never got anything: a wrong id, most likely.
                        game.error = Some(match err {
                            Some(e) if e.contains("404") => "Lichess has no game with this id. Check the link and try again.".into(),
                            Some(e) => e,
                            None => "Lichess sent nothing for this game. Check the link and try again.".into(),
                        });
                        return;
                    }
                }
                // Lichess closes the stream of a finished game: nothing to reconnect to.
                if on_game && w.game.as_ref().is_some_and(|g| g.result.is_some()) {
                    w.stream_error = None;
                    return;
                }
                w.stream_error = Some(match err {
                    Some(e) => format!("{e} Reconnecting…"),
                    None => "The stream closed. Reconnecting…".into(),
                });
                w.retry_at = Some(Instant::now() + RETRY_AFTER);
            }
            _ => {}
        }
    }

    // ----- opening things ---------------------------------------------------------

    fn watch_set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.watch.tab = tab;
        self.watch.lookup_gen += 1;
        self.watch.find_busy = false;
        self.watch.streamer_busy = None;
        self.watch.field = if tab == Tab::Find { self.watch.field } else { 0 };
        self.set_pref("watch.tab", tab.key());
        self.watch_tab_opened(cx);
        self.watch_sync(cx);
        cx.notify();
    }

    /// Load what the tab lists, once.
    fn watch_tab_opened(&mut self, cx: &mut Context<Self>) {
        match self.watch.tab {
            Tab::Tv => {
                let stale = self.watch.channels_at.is_none_or(|at| at.elapsed() > Duration::from_secs(60));
                if stale && !self.watch.channels_loading {
                    self.load_channels(cx);
                }
            }
            Tab::Broadcasts => {
                if self.watch.list.is_none() && !self.watch.list_loading {
                    self.load_broadcasts(cx);
                }
            }
            Tab::Streamers => {
                if self.watch.streamers.is_none() && !self.watch.streamers_loading {
                    self.load_streamers(cx);
                }
            }
            Tab::Find => {}
        }
    }

    fn load_channels(&mut self, cx: &mut Context<Self>) {
        self.watch.channels_loading = true;
        self.watch.channels_error = None;
        self.in_background(cx, lw::tv_channels, |t, r, _| {
            t.watch.channels_loading = false;
            match r {
                Ok(c) => {
                    t.watch.channels = c;
                    t.watch.channels_at = Some(Instant::now());
                }
                Err(e) => t.watch.channels_error = Some(e),
            }
        });
    }

    fn watch_channel(&mut self, key: String, cx: &mut Context<Self>) {
        if self.watch.channel != key {
            self.watch.channel = key.clone();
            self.watch.tv = None;
            self.watch.retry_at = None;
            self.set_pref("watch.channel", key);
        }
        self.watch_sync(cx);
        // Refresh the channel list now and then (it shows who is playing).
        if self.watch.channels_at.is_none_or(|at| at.elapsed() > Duration::from_secs(60)) && !self.watch.channels_loading {
            self.load_channels(cx);
        }
        cx.notify();
    }

    fn open_lichess_game(&mut self, id: String, from: Tab, cx: &mut Context<Self>) {
        let w = &mut self.watch;
        w.lookup_gen += 1;
        w.game = Some(Watched::new(Src::Lichess, &id));
        w.game_from = from;
        w.retry_at = None;
        w.stream_error = None;
        w.scrolled_rows = 0;
        w.field = 0;
        // A new id means a new stream even when the old one was the same kind.
        w.stop_stream();
        if w.tab != from {
            self.watch_set_tab(from, cx);
        } else {
            self.watch_sync(cx);
        }
        cx.notify();
    }

    fn close_game(&mut self, cx: &mut Context<Self>) {
        self.watch.game = None;
        self.watch.stream_error = None;
        self.watch_sync(cx);
        cx.notify();
    }

    fn submit_game_link(&mut self, cx: &mut Context<Self>) {
        let input = self.watch.game_input.trim().to_string();
        match lw::parse_game_id(&input) {
            Some(id) => {
                self.watch.find_error = None;
                self.open_lichess_game(id, Tab::Find, cx);
            }
            None => {
                self.watch.find_error = Some(if input.is_empty() {
                    "Paste a lichess.org game link or an 8-letter game id first.".into()
                } else {
                    "That doesn't look like a Lichess game link. It should look like lichess.org/abcd1234.".into()
                });
                cx.notify();
            }
        }
    }

    fn submit_username(&mut self, cx: &mut Context<Self>) {
        let name = self.watch.user_input.trim().to_string();
        if name.is_empty() {
            self.watch.find_error = Some("Type a Lichess username first.".into());
            cx.notify();
            return;
        }
        self.watch.find_busy = true;
        self.watch.find_error = None;
        self.watch.lookup_gen += 1;
        let asked = self.watch.lookup_gen;
        self.in_background(cx, move || lw::current_game(&name), move |t, r, cx| {
            if t.watch.lookup_gen != asked || !matches!(t.screen, Screen::Watch) {
                t.watch.find_busy = false;
                return;
            }
            t.watch.find_busy = false;
            match r {
                Ok((id, _)) => t.open_lichess_game(id, Tab::Find, cx),
                Err(e) => t.watch.find_error = Some(e),
            }
        });
        cx.notify();
    }

    fn watch_streamer_game(&mut self, user: String, cx: &mut Context<Self>) {
        self.watch.streamer_busy = Some(user.clone());
        self.watch.streamer_note = None;
        let name = user.clone();
        self.watch.lookup_gen += 1;
        let asked = self.watch.lookup_gen;
        self.in_background(cx, move || lw::current_game(&name), move |t, r, cx| {
            if t.watch.lookup_gen != asked {
                return;
            }
            t.watch.streamer_busy = None;
            if !matches!(t.screen, Screen::Watch) {
                return;
            }
            match r {
                Ok((id, true)) => t.open_lichess_game(id, Tab::Streamers, cx),
                Ok((_, false)) => {
                    t.watch.streamer_note = Some((user, "Not playing on Lichess right now.".into()))
                }
                Err(e) => t.watch.streamer_note = Some((user, e)),
            }
        });
        cx.notify();
    }

    fn load_streamers(&mut self, cx: &mut Context<Self>) {
        self.watch.streamers_loading = true;
        self.watch.streamers_error = None;
        self.in_background(cx, lw::live_streamers, |t, r, _| {
            t.watch.streamers_loading = false;
            match r {
                Ok(s) => t.watch.streamers = Some(s),
                Err(e) => t.watch.streamers_error = Some(e),
            }
        });
    }

    fn load_broadcasts(&mut self, cx: &mut Context<Self>) {
        self.watch.list_loading = true;
        self.watch.list_error = None;
        self.in_background(cx, lw::broadcast_top, |t, r, _| {
            t.watch.list_loading = false;
            match r {
                Ok(l) => t.watch.list = Some(l),
                Err(e) => t.watch.list_error = Some(e),
            }
        });
    }

    fn open_tour(&mut self, id: String, round: Option<String>, cx: &mut Context<Self>) {
        let w = &mut self.watch;
        w.tour_gen += 1;
        let asked = w.tour_gen;
        w.tour = None;
        w.tour_loading = true;
        w.tour_error = None;
        w.round = None;
        w.round_id = None;
        w.round_error = None;
        let tid = id.clone();
        self.in_background(cx, move || lw::broadcast_tour(&tid), move |t, r, cx| {
            if t.watch.tour_gen != asked {
                return;
            }
            t.watch.tour_loading = false;
            match r {
                Ok(tour) => {
                    let pick = round
                        .filter(|r| tour.rounds.iter().any(|x| &x.id == r))
                        .or_else(|| tour.rounds.iter().find(|r| r.ongoing).map(|r| r.id.clone()))
                        .or_else(|| tour.default_round.clone());
                    t.watch.tour = Some(tour);
                    if let Some(rid) = pick {
                        t.open_round(rid, cx);
                    }
                }
                Err(e) => t.watch.tour_error = Some(format!("{e} ({id})")),
            }
        });
        cx.notify();
    }

    fn open_round(&mut self, rid: String, cx: &mut Context<Self>) {
        if self.watch.round_id.as_deref() != Some(rid.as_str()) {
            self.watch.round = None;
        }
        self.watch.round_id = Some(rid);
        self.watch.round_error = None;
        self.load_round(true, cx);
        cx.notify();
    }

    /// Fetch the games of the open round (`shown` = the user asked: show loading and errors).
    fn load_round(&mut self, shown: bool, cx: &mut Context<Self>) {
        let Some(rid) = self.watch.round_id.clone() else { return };
        self.watch.round_loading = true;
        self.watch.polled_at = Some(Instant::now());
        let id = rid.clone();
        self.in_background(cx, move || lw::broadcast_round(&id), move |t, r, _| {
            if t.watch.round_id.as_deref() != Some(rid.as_str()) {
                return;
            }
            t.watch.round_loading = false;
            match r {
                Ok(rg) => {
                    t.watch.round_error = None;
                    // The big board follows the round's clocks and results.
                    if let Some(g) = t.watch.game.as_mut().filter(|g| g.src == Src::Broadcast && g.round_id == rid) {
                        if let Some(bg) = rg.games.iter().find(|b| b.id == g.id) {
                            apply_round_game(g, bg);
                        }
                    }
                    t.watch.round = Some(rg);
                    t.watch.round_at = Some(Instant::now());
                }
                Err(e) if shown || t.watch.round.is_none() => t.watch.round_error = Some(e),
                Err(_) => {}
            }
        });
    }

    fn open_broadcast_game(&mut self, bg: &BGame, cx: &mut Context<Self>) {
        let Some(rid) = self.watch.round_id.clone() else { return };
        let mut g = Watched::new(Src::Broadcast, &bg.id);
        g.round_id = rid;
        g.white = bg.white.player.clone();
        g.black = bg.black.player.clone();
        g.info = match (&self.watch.tour, &self.watch.round) {
            (Some(t), Some(r)) => format!("{} · {}", t.name, r.round.name),
            (Some(t), None) => t.name.clone(),
            _ => String::new(),
        };
        g.plies.push(Ply::start(&bg.fen, None, None));
        apply_round_game(&mut g, bg);
        self.watch.game = Some(g);
        self.watch.game_from = Tab::Broadcasts;
        self.watch.stream_error = None;
        self.watch.retry_at = None;
        self.watch.scrolled_rows = 0;
        self.load_broadcast_pgn(cx);
        self.watch_sync(cx);
        cx.notify();
    }

    fn load_broadcast_pgn(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.watch.game.as_ref().filter(|g| g.src == Src::Broadcast) else { return };
        let asked = (g.round_id.clone(), g.id.clone());
        if self.watch.pgn_loading.as_ref() == Some(&asked) {
            return;
        }
        self.watch.pgn_loading = Some(asked.clone());
        let (rid, gid) = asked;
        let (rid2, gid2) = (rid.clone(), gid.clone());
        self.in_background(cx, move || lw::broadcast_game_pgn(&rid, &gid), move |t, r, _| {
            if t.watch.pgn_loading.as_ref() == Some(&(rid2.clone(), gid2.clone())) {
                t.watch.pgn_loading = None;
            }
            let Some(g) = t.watch.game.as_mut().filter(|g| g.src == Src::Broadcast && g.id == gid2 && g.round_id == rid2) else {
                return;
            };
            match r {
                Ok(pgn) => {
                    // Keep the round's latest position if the PGN is behind it.
                    if pgn.plies.len() >= g.plies.len() || g.plies.len() <= 1 {
                        g.plies = pgn.plies;
                    }
                    if let Some(words) = lw::result_words(&pgn.result) {
                        g.result = Some(words.to_string());
                    }
                    g.error = None;
                }
                Err(e) => g.error = Some(e),
            }
        });
    }

    pub(super) fn watch_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        let w = &mut self.watch;
        if w.tab == Tab::Find && w.field != 0 && w.shown().is_none() {
            match ks.key.as_str() {
                "enter" => {
                    if w.field == 1 {
                        self.submit_game_link(cx);
                    } else {
                        self.submit_username(cx);
                    }
                    return;
                }
                "escape" => w.field = 0,
                "tab" => w.field = if w.field == 1 { 2 } else { 1 },
                _ => {
                    let text = if w.field == 1 { &mut w.game_input } else { &mut w.user_input };
                    edit_line(text, ks, cx);
                }
            }
            cx.notify();
            return;
        }
        let tab = w.tab;
        let Some(g) = w.shown_mut() else {
            if ks.key == "escape" && tab == Tab::Broadcasts && w.tour.is_some() {
                w.tour = None;
                w.round = None;
                w.round_id = None;
                cx.notify();
            }
            return;
        };
        match ks.key.as_str() {
            "left" => g.step(-1),
            "right" => g.step(1),
            "up" | "home" => g.goto(0),
            "down" | "end" => g.goto(usize::MAX),
            "f" => g.flipped = !g.flipped,
            "escape" if tab != Tab::Tv => {
                self.close_game(cx);
                return;
            }
            _ => return,
        }
        cx.notify();
    }

    // ----- drawing -----------------------------------------------------------------

    pub(super) fn render_watch(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let tab = self.watch.tab;
        let mut seg = shell::seg_box().w(u(520.));
        for (t, label) in [(Tab::Tv, "TV"), (Tab::Broadcasts, "Broadcasts"), (Tab::Streamers, "Streamers"), (Tab::Find, "Find a game")] {
            seg = seg.child(
                shell::seg_button(SharedString::from(format!("watch-tab-{}", t.key())), label, tab == t)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.watch_set_tab(t, cx))),
            );
        }
        let header = div()
            .flex()
            .items_center()
            .gap(u(20.))
            .child(div().font_family(title_font()).text_size(u(24.)).font_weight(FontWeight::BOLD).child("Watch"))
            .child(seg);
        // The header takes some of the height the board would have.
        let s = (sq - 6.0).max(34.0);
        let body = if self.watch.shown().is_some() {
            self.render_watched(s, cx)
        } else {
            match tab {
                Tab::Tv => self.render_tv_waiting(cx),
                Tab::Broadcasts => self.render_broadcasts(cx),
                Tab::Streamers => self.render_streamers(cx),
                Tab::Find => self.render_find(cx),
            }
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(u(12.))
            .px(u(24.))
            .pt(u(6.))
            .pb(u(14.))
            .child(header)
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
    }

    fn render_tv_waiting(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let w = &self.watch;
        let text = match &w.stream_error {
            Some(e) => e.clone(),
            None => "Tuning in to Lichess TV…".into(),
        };
        div()
            .flex_1()
            .flex()
            .gap(u(28.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(th().muted))
                    .child(text),
            )
            .child(card().w(u(380.)).flex_shrink_0().p(u(20.)).flex().flex_col().gap(u(12.)).child(self.channel_chips(cx)))
    }

    fn channel_chips(&self, cx: &mut Context<Self>) -> gpui::Div {
        let w = &self.watch;
        let label = div().text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child("Channels");
        let mut chips = div().flex().flex_wrap().gap(u(6.));
        let list: Vec<(String, String)> = if w.channels.is_empty() {
            lw::CHANNELS.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect()
        } else {
            w.channels.iter().map(|c| (c.key.clone(), c.label.clone())).collect()
        };
        for (key, name) in list {
            let on = w.channel == key;
            let k = key.clone();
            chips = chips.child(
                chip(SharedString::from(format!("tv-{key}")), name, on)
                    .h(u(28.))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.watch_channel(k.clone(), cx))),
            );
        }
        let top = w.channels.iter().find(|c| c.key == w.channel).map(|c| {
            let mut t = String::new();
            if !c.player.title.is_empty() {
                t.push_str(&c.player.title);
                t.push(' ');
            }
            t.push_str(&c.player.name);
            if let Some(r) = c.player.rating {
                t.push_str(&format!(" ({r})"));
            }
            div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("Featuring {t}"))
        });
        div()
            .flex()
            .flex_col()
            .gap(u(8.))
            .child(label)
            .child(chips)
            .children(top)
            .children(w.channels_error.clone().map(|e| div().text_size(u(12.)).text_color(rgb(th().loss)).child(e)))
    }

    /// Board on the left, players and clocks around it, info and moves on the right.
    fn render_watched(&mut self, s: f32, cx: &mut Context<Self>) -> gpui::Div {
        let now = Instant::now();
        let skin = crate::skins::current();
        let Some(g) = self.watch.shown() else { return div() };
        let board_px = 8.0 * s;
        let view = g.view();
        let ply = g.plies.get(view);
        let mut highlights = Vec::new();
        if let Some(p) = ply {
            let (from, to) = lw::uci_squares(&p.uci);
            if let Some(f) = from {
                highlights.push((f, skin.last_from_color()));
            }
            if let Some(t) = to {
                highlights.push((t, skin.last_color()));
            }
        }
        let url = g.url();
        let board: gpui::Div = match ply.and_then(|p| p.pos.as_ref()) {
            Some(pos) => self.board_el(
                BoardSpec { pos, flipped: g.flipped, s, highlights, badge_at: None, arrows: Vec::new(), input: None, coords: None, pieces: None },
                cx,
            ),
            None => {
                let text = if ply.is_none() {
                    if g.error.is_some() { "No game to show." } else { "Loading the game…" }
                } else {
                    "This variant can't be drawn on this board."
                };
                let u2 = url.clone();
                div()
                    .size(u(board_px))
                    .rounded(rad(10.))
                    .bg(rgb(th().surface))
                    .border(bw())
                    .border_color(rgb(th().line))
                    .flex()
                    .flex_col()
                    .gap(u(12.))
                    .items_center()
                    .justify_center()
                    .child(div().text_color(rgb(th().muted)).child(text))
                    .children(ply.is_some().then(|| {
                        button("watch-open-site", "Open on lichess.org", false)
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&u2)))
                    }))
            }
        };
        let Some(g) = self.watch.shown() else { return div() };
        let turn = ply.map(|p| p.turn());
        let player_bar = |color: Color| {
            let p = if color == Color::White { &g.white } else { &g.black };
            let ms = g.clock(color, now);
            let running = g.running() && g.at_latest() && turn == Some(color);
            let low = running && ms.is_some_and(|m| m < 20_000);
            let won = g.result.is_some() && g.winner == Some(color);
            let clock = ms.map(|ms| {
                div()
                    .w(u(116.))
                    .h(u(36.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .px(u(12.))
                    .rounded(rad(8.))
                    .font_family(title_font())
                    .text_size(u(21.))
                    .font_weight(FontWeight::BOLD)
                    .bg(rgb(if running { if low { 0x5a2320 } else { 0xf3eee2 } } else { th().raised }))
                    .text_color(rgb(if running && !low { 0x1b2233 } else if low { th().loss } else { th().muted }))
                    .child(format_clock(ms))
            });
            let name = if p.name.is_empty() { "…".to_string() } else { p.name.clone() };
            div()
                .flex()
                .items_center()
                .gap(u(10.))
                .h(u(44.))
                .w(u(board_px))
                .child(avatar(&name, color == Color::White))
                .children((!p.title.is_empty()).then(|| {
                    div()
                        .text_size(u(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if p.title == "BOT" { th().muted } else { th().brass }))
                        .child(p.title.clone())
                }))
                .child(div().min_w_0().truncate().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(name))
                .children(p.rating.map(|r| div().text_size(u(13.)).text_color(rgb(th().muted)).child(r.to_string())))
                .children((!p.fed.is_empty()).then(|| div().text_size(u(12.)).text_color(rgb(th().faint)).child(p.fed.clone())))
                .children(won.then(|| div().text_size(u(12.)).font_weight(FontWeight::BOLD).text_color(rgb(th().win)).child("Winner")))
                .child(div().flex_1())
                .children(clock)
        };
        let top = if g.flipped { Color::White } else { Color::Black };
        let board_col = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(u(4.))
            .child(player_bar(top))
            .child(board)
            .child(player_bar(!top));

        // ----- side panel -----
        let tab = self.watch.tab;
        let live = g.result.is_none() && g.error.is_none() && !g.plies.is_empty();
        let (status, status_color) = match (&g.result, &g.error) {
            (_, Some(e)) => (e.clone(), th().loss),
            (Some(r), _) => (r.clone(), th().text),
            (None, _) if g.plies.is_empty() => ("Connecting…".into(), th().muted),
            (None, _) => match turn {
                Some(Color::White) => ("White to move".into(), th().text),
                _ => ("Black to move".into(), th().text),
            },
        };
        let live_pill = live.then(|| {
            div()
                .px(u(8.))
                .h(u(20.))
                .flex()
                .items_center()
                .rounded(round_r())
                .bg(hex_alpha(th().brass, 0.18))
                .text_color(rgb(th().brass))
                .text_size(u(11.))
                .font_weight(FontWeight::BOLD)
                .child("Live")
        });
        let head = div()
            .flex()
            .flex_col()
            .gap(u(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(
                        div()
                            .flex_1()
                            .font_family(title_font())
                            .text_size(u(20.))
                            .line_height(u(26.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(status_color))
                            .child(status),
                    )
                    .children(live_pill),
            )
            .children((!g.info.is_empty()).then(|| div().text_size(u(13.)).text_color(rgb(th().muted)).child(g.info.clone())))
            .children(self.watch.stream_error.clone().map(|e| div().text_size(u(12.)).text_color(rgb(th().brass)).child(e)))
            .children(match g.src {
                Src::Lichess if live => Some(
                    div()
                        .text_size(u(12.))
                        .text_color(rgb(th().faint))
                        .child("Ongoing games are shown a few moves behind, as on lichess.org."),
                ),
                Src::Tv if g.plies.len() <= 1 => Some(
                    div().text_size(u(12.)).text_color(rgb(th().faint)).child("Moves appear here from the moment you tuned in."),
                ),
                _ => None,
            });

        // Move list: one row per move number.
        let mut rows: Vec<(u32, Option<(usize, String)>, Option<(usize, String)>)> = Vec::new();
        for i in 1..g.plies.len() {
            let before = &g.plies[i - 1];
            let n = before.fullmove();
            let cell = Some((i, g.plies[i].san.clone()));
            if before.turn() == Color::White {
                rows.push((n, cell, None));
            } else {
                match rows.last_mut() {
                    Some(r) if r.0 == n && r.2.is_none() => r.2 = cell,
                    _ => rows.push((n, None, cell)),
                }
            }
        }
        let following = g.cursor.is_none();
        let n_rows = rows.len();
        let mut list = div()
            .id("watch-moves")
            .track_scroll(&self.watch.moves_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(u(4.));
        for (n, wm, bm) in rows {
            let cell = |m: Option<(usize, String)>| -> gpui::AnyElement {
                match m {
                    Some((i, san)) => {
                        let active = i == view;
                        let c = div()
                            .id(("watch-mv", i))
                            .flex_1()
                            .h(u(26.))
                            .flex()
                            .items_center()
                            .px(u(8.))
                            .rounded(rad(6.))
                            .cursor_pointer()
                            .text_size(u(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .border(bw())
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                                if let Some(g) = t.watch.shown_mut() {
                                    g.goto(i);
                                }
                                cx.notify();
                            }))
                            .child(san);
                        if active {
                            c.bg(rgb(th().raised)).border_color(rgb(th().brass)).into_any_element()
                        } else {
                            c.border_color(rgb(th().surface)).hover(|s| s.bg(rgb(th().raised))).into_any_element()
                        }
                    }
                    None => div().flex_1().px(u(8.)).text_color(rgb(th().faint)).child("…").into_any_element(),
                }
            };
            list = list.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(u(4.))
                    .child(div().w(u(36.)).pl(u(6.)).text_size(u(13.)).text_color(rgb(th().faint)).child(format!("{n}.")))
                    .child(cell(wm))
                    .child(cell(bm)),
            );
        }
        if n_rows == 0 {
            list = list.child(div().p(u(8.)).text_size(u(13.)).text_color(rgb(th().muted)).child("No moves yet."));
        }
        let moves_card = card().flex_1().min_h(u(80.)).flex().flex_col().overflow_hidden().child(list);

        let nav = |id: &'static str, label: &'static str, f: fn(&mut Watched)| {
            button(id, label, false).flex_1().min_w_0().px(u(4.)).h(u(32.)).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                if let Some(g) = t.watch.shown_mut() {
                    f(g);
                }
                cx.notify();
            }))
        };
        let nav_row = div()
            .flex()
            .gap(u(6.))
            .child(nav("watch-first", "First", |g| g.goto(0)))
            .child(nav("watch-prev", "Back", |g| g.step(-1)))
            .child(nav("watch-next", "Next", |g| g.step(1)))
            .child(nav("watch-last", if live { "Live" } else { "Last" }, |g| g.goto(usize::MAX)))
            .child(nav("watch-flip", "Flip", |g| g.flipped = !g.flipped));
        let open_url = url.clone();
        let mut actions = div().flex().gap(u(8.)).child(
            button("watch-site", "Open on lichess.org", false)
                .flex_1()
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&open_url))),
        );
        if tab != Tab::Tv {
            let back = match tab {
                Tab::Broadcasts => "Back to the round",
                Tab::Streamers => "Back to streamers",
                _ => "Watch another game",
            };
            actions = actions.child(
                button("watch-back", back, false).flex_1().on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.close_game(cx))),
            );
        }
        let mut panel = card()
            .w(u(380.))
            .flex_shrink_0()
            .p(u(18.))
            .flex()
            .flex_col()
            .gap(u(14.))
            .child(head);
        if tab == Tab::Tv {
            panel = panel.child(self.channel_chips(cx));
        }
        panel = panel
            .child(moves_card)
            .child(nav_row)
            .child(actions)
            .child(
                div()
                    .flex()
                    .gap(u(14.))
                    .child(hint("←", "Back"))
                    .child(hint("→", "Next"))
                    .child(hint("F", "Flip"))
                    .children((tab != Tab::Tv).then(|| hint("Esc", "Close"))),
            );

        // Keep the latest move in sight while following the game.
        if following && n_rows > 0 && self.watch.scrolled_rows != n_rows {
            self.watch.moves_scroll.scroll_to_item(n_rows - 1);
            self.watch.scrolled_rows = n_rows;
        }

        div().flex_1().min_h_0().flex().justify_center().gap(u(28.)).child(board_col).child(panel)
    }

    fn render_find(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let w = &self.watch;
        let label = |t: &'static str| div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(t);
        let field = |cx: &mut Context<Self>, id: &'static str, text: &str, placeholder: &'static str, n: u8| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.watch.field = n;
                    cx.notify();
                }))
                .child(text_field(text, placeholder, w.field == n))
        };
        let busy = w.find_busy;
        let game_card = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child("Watch a game"))
            .child(label("Paste a lichess.org game link or its id. Live games stream move by move; finished ones open at the end."))
            .child(
                div()
                    .flex()
                    .gap(u(10.))
                    .items_center()
                    .child(field(cx, "watch-game-field", &w.game_input, "lichess.org/abcd1234", 1))
                    .child(
                        button("watch-game-go", "Watch", true)
                            .h(u(46.))
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.submit_game_link(cx))),
                    ),
            );
        let user_card = card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child("Watch a player"))
            .child(label("Type a Lichess username to watch the game they're playing now, or their last one."))
            .child(
                div()
                    .flex()
                    .gap(u(10.))
                    .items_center()
                    .child(field(cx, "watch-user-field", &w.user_input, "Username", 2))
                    .child(
                        button("watch-user-go", if busy { "Looking…" } else { "Watch their game" }, true)
                            .h(u(46.))
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.submit_username(cx))),
                    ),
            );
        let last = self.watch.game.as_ref().filter(|_| self.watch.game_from != Tab::Find).map(|g| {
            div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!(
                "Still open elsewhere: {} vs {}.",
                g.white.name, g.black.name
            ))
        });
        div().flex_1().flex().justify_center().child(
            div()
                .w_full()
                .max_w(u(640.))
                .pt(u(10.))
                .flex()
                .flex_col()
                .gap(u(16.))
                .child(game_card)
                .child(user_card)
                .children(self.watch.find_error.clone().map(|e| div().text_size(u(13.)).text_color(rgb(th().loss)).child(e)))
                .child(
                    div()
                        .flex()
                        .gap(u(14.))
                        .child(hint("Tab", "Next field"))
                        .child(hint("Enter", "Watch"))
                        .child(hint("⌘V", "Paste")),
                )
                .children(last),
        )
    }

    fn render_streamers(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let w = &self.watch;
        let top = div()
            .flex()
            .items_center()
            .gap(u(12.))
            .child(div().flex_1().text_size(u(13.)).text_color(rgb(th().muted)).child("Lichess players streaming right now."))
            .child(
                button("streamers-refresh", if w.streamers_loading { "Refreshing…" } else { "Refresh" }, false)
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.load_streamers(cx);
                        cx.notify();
                    })),
            );
        let mut list = div().id("streamer-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(u(8.));
        match (&w.streamers, &w.streamers_error) {
            (_, Some(e)) => {
                list = list.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(10.))
                        .child(div().text_color(rgb(th().loss)).child(e.clone()))
                        .child(button("streamers-retry", "Try again", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            t.load_streamers(cx);
                            cx.notify();
                        }))),
                );
            }
            (None, None) => list = list.child(div().text_color(rgb(th().muted)).child("Asking Lichess who is streaming…")),
            (Some(s), None) if s.is_empty() => {
                list = list.child(div().text_color(rgb(th().muted)).child("Nobody is streaming right now. Try Refresh in a while."))
            }
            (Some(s), None) => {
                for (i, st) in s.iter().enumerate() {
                    let url = st.url.clone();
                    let user = st.user.clone();
                    let busy = w.streamer_busy.as_deref() == Some(st.user.as_str());
                    let note = w.streamer_note.as_ref().filter(|(u, _)| *u == st.user).map(|(_, n)| n.clone());
                    let shown_name = if st.display.is_empty() || st.display == st.user {
                        st.user.clone()
                    } else {
                        format!("{} ({})", st.display, st.user)
                    };
                    let service = match st.service.as_str() {
                        "twitch" => "Twitch",
                        "youtube" => "YouTube",
                        _ => "",
                    };
                    let meta: Vec<String> =
                        [service.to_string(), st.lang.to_uppercase()].into_iter().filter(|x| !x.is_empty()).collect();
                    list = list.child(
                        card()
                            .flex_shrink_0()
                            .p(u(14.))
                            .flex()
                            .items_center()
                            .gap(u(14.))
                            .child(avatar(&st.user, i % 2 == 0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(u(3.))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(u(8.))
                                            .items_center()
                                            .children((!st.title.is_empty()).then(|| {
                                                div()
                                                    .text_size(u(13.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(th().brass))
                                                    .child(st.title.clone())
                                            }))
                                            .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(shown_name))
                                            .children((!meta.is_empty()).then(|| {
                                                div().text_size(u(12.)).text_color(rgb(th().faint)).child(meta.join(" · "))
                                            })),
                                    )
                                    .child(div().text_size(u(13.)).truncate().child(st.status.clone()))
                                    .children((!st.headline.is_empty()).then(|| {
                                        div().text_size(u(12.)).truncate().text_color(rgb(th().muted)).child(st.headline.clone())
                                    }))
                                    .children(note.map(|n| div().text_size(u(12.)).text_color(rgb(th().brass)).child(n))),
                            )
                            .child(
                                button(SharedString::from(format!("stream-open-{i}")), "Open stream", false)
                                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url))),
                            )
                            .child(
                                button(
                                    SharedString::from(format!("stream-game-{i}")),
                                    if busy { "Looking…" } else { "Watch their game" },
                                    true,
                                )
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.watch_streamer_game(user.clone(), cx))),
                            ),
                    );
                }
            }
        }
        div().flex_1().min_h_0().flex().flex_col().gap(u(12.)).child(top).child(list)
    }

    fn render_broadcasts(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        if self.watch.tour.is_some() || self.watch.tour_loading || self.watch.tour_error.is_some() {
            return self.render_tour(cx);
        }
        let w = &self.watch;
        let mut list = div().id("broadcast-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(u(8.));
        match (&w.list, &w.list_error) {
            (_, Some(e)) => {
                list = list.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(10.))
                        .child(div().text_color(rgb(th().loss)).child(e.clone()))
                        .child(button("bc-retry", "Try again", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            t.load_broadcasts(cx);
                            cx.notify();
                        }))),
                )
            }
            (None, None) => list = list.child(div().text_color(rgb(th().muted)).child("Fetching broadcasts from Lichess…")),
            (Some((active, past)), None) => {
                let section = |t: &'static str| {
                    div().pt(u(6.)).text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(t)
                };
                if active.is_empty() && past.is_empty() {
                    list = list.child(div().text_color(rgb(th().muted)).child("No broadcasts right now. Try again later."));
                }
                for (title, items, prefix) in [("Now and next", active, "a"), ("Recently finished", past, "p")] {
                    if items.is_empty() {
                        continue;
                    }
                    list = list.child(section(title));
                    for (i, b) in items.iter().enumerate() {
                        let (tid, rid) = (b.tour_id.clone(), b.round_id.clone());
                        let right = if b.live {
                            div()
                                .px(u(8.))
                                .h(u(22.))
                                .flex()
                                .items_center()
                                .rounded(round_r())
                                .bg(hex_alpha(th().brass, 0.18))
                                .text_color(rgb(th().brass))
                                .text_size(u(12.))
                                .font_weight(FontWeight::BOLD)
                                .child(format!("Live · {}", b.round_name))
                        } else {
                            let when = match (prefix, b.starts_at) {
                                ("a", Some(ms)) => format!("{} · {}", b.round_name, when_text(ms)),
                                _ => b.round_name.clone(),
                            };
                            div().text_size(u(12.)).text_color(rgb(th().muted)).child(when)
                        };
                        list = list.child(
                            card()
                                .id(SharedString::from(format!("bc-{prefix}-{i}")))
                                .flex_shrink_0()
                                .px(u(16.))
                                .py(u(12.))
                                .flex()
                                .items_center()
                                .gap(u(14.))
                                .cursor_pointer()
                                .hover(|s| s.border_color(rgb(th().brass)))
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                                    let r = (!rid.is_empty()).then(|| rid.clone());
                                    t.open_tour(tid.clone(), r, cx)
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(u(3.))
                                        .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).truncate().child(b.name.clone()))
                                        .children((!b.info.is_empty()).then(|| {
                                            div().text_size(u(12.)).text_color(rgb(th().muted)).truncate().child(b.info.clone())
                                        })),
                                )
                                .child(right),
                        );
                    }
                }
            }
        }
        let top = div()
            .flex()
            .items_center()
            .gap(u(12.))
            .child(div().flex_1().text_size(u(13.)).text_color(rgb(th().muted)).child("Official over-the-board events, relayed live by Lichess."))
            .child(
                button("bc-refresh", if w.list_loading { "Refreshing…" } else { "Refresh" }, false)
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.load_broadcasts(cx);
                        cx.notify();
                    })),
            );
        div().flex_1().min_h_0().flex().flex_col().gap(u(12.)).child(top).child(list)
    }

    fn render_tour(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let skin = crate::skins::current();
        let w = &self.watch;
        let back = button("bc-back", "All broadcasts", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.watch.tour_gen += 1;
            t.watch.tour = None;
            t.watch.tour_error = None;
            t.watch.tour_loading = false;
            t.watch.round = None;
            t.watch.round_id = None;
            cx.notify();
        }));
        let Some(tour) = &w.tour else {
            let body = match &w.tour_error {
                Some(e) => div().text_color(rgb(th().loss)).child(e.clone()),
                None => div().text_color(rgb(th().muted)).child("Opening the broadcast…"),
            };
            return div().flex().flex_col().gap(u(12.)).child(div().flex().child(back)).child(body);
        };
        let url = tour.url.clone();
        let head = div()
            .flex()
            .items_center()
            .gap(u(12.))
            .child(back)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).truncate().child(tour.name.clone()))
                    .children((!tour.info.is_empty()).then(|| div().text_size(u(12.)).text_color(rgb(th().muted)).truncate().child(tour.info.clone()))),
            )
            .children((!url.is_empty()).then(|| {
                button("bc-site", "Open on lichess.org", false).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url)))
            }));
        let mut rounds = div().flex().flex_wrap().gap(u(6.));
        for r in &tour.rounds {
            let on = w.round_id.as_deref() == Some(r.id.as_str());
            let label = if r.ongoing { format!("{} · live", r.name) } else { r.name.clone() };
            let rid = r.id.clone();
            rounds = rounds.child(
                chip(SharedString::from(format!("round-{}", r.id)), label, on)
                    .h(u(28.))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.open_round(rid.clone(), cx))),
            );
        }
        let now = Instant::now();
        let mut grid = div().flex().flex_wrap().gap(u(12.));
        let mut status_line = None;
        match (&w.round, &w.round_error) {
            (_, Some(e)) => status_line = Some(div().text_color(rgb(th().loss)).child(e.clone())),
            (None, None) => status_line = Some(div().text_color(rgb(th().muted)).child("Loading the games…")),
            (Some(rg), None) if rg.games.is_empty() => {
                let when = rg.round.starts_at.map(when_text).map(|t| format!(" {t}.")).unwrap_or_default();
                status_line = Some(
                    div()
                        .text_color(rgb(th().muted))
                        .child(format!("No games in this round yet.{when} Pick another round above.")),
                );
            }
            (Some(rg), None) => {
                let fetched = w.round_at.unwrap_or(now);
                for (i, g) in rg.games.iter().enumerate() {
                    let size = 176.0;
                    let board = match &g.pos {
                        Some(pos) => mini_board(&skin, pos, false, size),
                        None => div().size(u(size)).rounded(rad(6.)).bg(rgb(th().raised)),
                    };
                    let line = |p: &lw::BPlayer, color: Color| {
                        let mut ms = p.clock;
                        let to_move = g.pos.as_ref().map(|x| x.turn()) == Some(color);
                        if g.playing() && to_move {
                            if let (Some(m), Some(th_s)) = (ms, g.think) {
                                let gone = th_s * 1000 + now.saturating_duration_since(fetched).as_millis() as u64;
                                ms = Some(m.saturating_sub(gone));
                            }
                        }
                        let right = if g.playing() {
                            ms.map(format_clock).unwrap_or_default()
                        } else {
                            match (g.status.as_str(), color) {
                                ("1-0", Color::White) | ("0-1", Color::Black) => "1".into(),
                                ("1-0", _) | ("0-1", _) => "0".into(),
                                ("½-½", _) | ("1/2-1/2", _) => "½".into(),
                                _ => String::new(),
                            }
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap(u(6.))
                            .w(u(size))
                            .text_size(u(12.))
                            .children((!p.player.title.is_empty()).then(|| {
                                div().font_weight(FontWeight::BOLD).text_color(rgb(th().brass)).child(p.player.title.clone())
                            }))
                            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(p.player.name.clone()))
                            .children(p.player.rating.map(|r| div().text_color(rgb(th().muted)).child(r.to_string())))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(if g.playing() && to_move { th().text } else { th().muted }))
                                    .child(right),
                            )
                    };
                    let bg = g.clone();
                    grid = grid.child(
                        card()
                            .id(("bc-game", i))
                            .p(u(10.))
                            .flex()
                            .flex_col()
                            .gap(u(6.))
                            .cursor_pointer()
                            .hover(|s| s.border_color(rgb(th().brass)))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.open_broadcast_game(&bg, cx)))
                            .child(line(&g.black, Color::Black))
                            .child(board)
                            .child(line(&g.white, Color::White)),
                    );
                }
                if rg.round.ongoing || rg.games.iter().any(BGame::playing) {
                    status_line = Some(
                        div().text_size(u(12.)).text_color(rgb(th().muted)).child("Live. The boards update every 10 seconds."),
                    );
                }
            }
        }
        let body = div().id("bc-games").flex_1().min_h_0().overflow_y_scroll().child(grid);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(u(12.))
            .child(head)
            .child(rounds)
            .children(status_line)
            .child(body)
    }
}

/// Copies a broadcast round's latest data (clocks, result) onto the big board.
fn apply_round_game(g: &mut Watched, bg: &BGame) {
    g.updated = Instant::now();
    if bg.playing() {
        g.live_clocks = Some((bg.white.clock, bg.black.clock));
        g.think_s = bg.think.unwrap_or(0);
        // The round may be ahead of the last PGN we have: show its position.
        if g.plies.last().is_some_and(|p| p.fen.split_whitespace().next() != bg.fen.split_whitespace().next()) {
            if let Some(last) = g.plies.last() {
                let next = if bg.last_move.is_empty() {
                    Ply::start(&bg.fen, bg.white.clock, bg.black.clock)
                } else {
                    last.next(&bg.fen, &bg.last_move, bg.white.clock, bg.black.clock)
                };
                // Only a single new move can be added this way; otherwise wait for the PGN.
                if next.pos.is_some() && !next.san.is_empty() && next.san != bg.last_move {
                    g.plies.push(next);
                }
            }
        }
    } else {
        g.live_clocks = None;
        g.think_s = 0;
        if let Some(words) = lw::result_words(&bg.status) {
            g.result = Some(words.to_string());
            g.winner = match bg.status.as_str() {
                "1-0" => Some(Color::White),
                "0-1" => Some(Color::Black),
                _ => None,
            };
        }
    }
}

impl WatchUi {
    fn active_is_game(&self) -> bool {
        // Called right after `active` was cleared: the game tab decides.
        self.tab == self.game_from && self.game.as_ref().is_some_and(|g| g.src == Src::Lichess)
    }
}
