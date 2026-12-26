//! Lichess play: the lobby (pick an opponent and a time, your games in progress) and the
//! live game board with chat, takebacks, draws, premoves, sounds and rematches.
//!
//! Lichess forbids engine help during a game, so nothing here starts Stockfish.
//! The review becomes available once the game is over.

use super::*;
use crate::li_play::{self, ChatLine, NewGame, Ongoing, PlayMsg};
use crate::lichess::{Challenge, Event};
use crate::play::{LiveGame, Sound, browse, format_clock};
use crate::storage::PlaySettings;
use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Move, PositionError};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

/// (minutes, increment seconds, Blitz). Lichess allows Blitz only against the computer or a friend.
const TIMES: [(u32, u32, bool); 8] = [
    (10, 0, false),
    (10, 5, false),
    (15, 10, false),
    (30, 0, false),
    (30, 20, false),
    (3, 2, true),
    (5, 0, true),
    (5, 3, true),
];

const MODE_RANDOM: u8 = 0;
const MODE_COMPUTER: u8 = 1;
const MODE_FRIEND: u8 = 2;

/// Lichess's limit for one chat line.
const CHAT_MAX: usize = 140;

/// Messages from the network threads to the UI.
enum Incoming {
    Event(Result<Event, String>),
    Game { id: String, msg: PlayMsg },
    /// `serial` tells which connection ended: a replaced one is ignored.
    GameStreamEnded { id: String, serial: u64, error: Option<String> },
    /// The event stream stands.
    EventsConnected,
    MoveFailed { id: String, error: String },
    ChatHistory { id: String, lines: Vec<ChatLine> },
    Playing(Result<Vec<Ongoing>, String>),
    /// A seek or friend challenge finished waiting. `generation` tells which wait it belonged to.
    WaitDone { generation: u64, result: Result<String, String> },
    ChallengeId { generation: u64, id: String },
    AiGame { generation: u64, result: Result<String, String> },
    /// A correspondence seek was posted (it stays open on Lichess).
    CorrSeek { generation: u64, result: Result<String, String> },
    ActionFailed(String),
}

enum Phase {
    Lobby,
    Waiting { text: String, stop: Arc<AtomicBool>, challenge_id: Option<String> },
    Live(Box<Live>),
}

/// Who a new game is against.
enum Opp {
    Seek,
    Ai(u8),
    User(String),
}

struct Live {
    id: String,
    game: Option<LiveGame>,
    stop: Arc<AtomicBool>,
    /// Number of the connection that follows the game now.
    serial: u64,
    /// The action waiting for a confirmation ("resign", "abort", "draw/yes").
    confirm: Option<&'static str>,
    /// We offered a draw and Lichess has not answered yet.
    offered_draw: bool,
    error: Option<String>,
    /// A move picked while the opponent was thinking, played as soon as it is legal.
    premove: Option<Move>,
    /// An earlier position on the board (moves played in it), or None for the live game.
    view: Option<usize>,
    chat: Vec<ChatLine>,
    /// Lines we sent that Lichess has not echoed back yet.
    chat_pending: Vec<String>,
    draft: String,
    /// The chat field has the keyboard.
    typing: bool,
    chat_scroll: gpui::ScrollHandle,
    berserked: bool,
    low_warned: bool,
}

pub(super) struct PlayState {
    settings: PlaySettings,
    phase: Phase,
    challenges: Vec<Challenge>,
    /// Games in progress on the account (from /api/account/playing and game start events).
    games: Vec<Ongoing>,
    games_loading: bool,
    games_error: Option<String>,
    error: Option<String>,
    info: Option<String>,
    /// A short success note (e.g. a correspondence seek was posted).
    notice: Option<String>,
    /// The player a challenge went to, for the "declined" message.
    opponent_name: String,
    events_stop: Option<Arc<AtomicBool>>,
    tx: Sender<Incoming>,
    rx: Receiver<Incoming>,
    poller: bool,
    generation: u64,
    serial: u64,
    /// Games already running when the current wait began.
    before_wait: Vec<String>,
}

impl PlayState {
    pub(super) fn new(settings: PlaySettings) -> PlayState {
        let (tx, rx) = channel();
        PlayState {
            settings,
            phase: Phase::Lobby,
            challenges: Vec::new(),
            games: Vec::new(),
            games_loading: false,
            games_error: None,
            error: None,
            info: None,
            notice: None,
            opponent_name: String::new(),
            events_stop: None,
            tx,
            rx,
            poller: false,
            generation: 0,
            serial: 0,
            before_wait: Vec::new(),
        }
    }

    /// Stop every stream (on sign-out).
    pub(super) fn shut_down(&mut self) {
        if let Some(s) = self.events_stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        self.stop_phase();
        self.phase = Phase::Lobby;
        self.challenges.clear();
        self.games.clear();
    }

    /// Another account is active: nothing of the old one stays, and late answers go nowhere.
    pub(super) fn account_changed(&mut self) {
        self.shut_down();
        let (poller, generation) = (self.poller, self.generation + 1);
        *self = PlayState { poller, generation, ..PlayState::new(self.settings.clone()) };
    }

    fn stop_phase(&mut self) {
        match &self.phase {
            Phase::Waiting { stop, .. } => stop.store(true, Ordering::Relaxed),
            Phase::Live(l) => l.stop.store(true, Ordering::Relaxed),
            Phase::Lobby => {}
        }
    }

    /// A real-time game is being played right now (leaving the screen is blocked).
    /// Correspondence games can be left and picked up again.
    pub(super) fn in_running_game(&self) -> bool {
        match &self.phase {
            Phase::Live(l) => l.game.as_ref().is_none_or(|g| !g.is_over() && !g.is_correspondence()),
            _ => false,
        }
    }

    fn time_ok(&self, i: usize) -> bool {
        self.settings.mode != MODE_RANDOM || !TIMES[i].2
    }

    fn live_id(&self) -> Option<&str> {
        match &self.phase {
            Phase::Live(l) => Some(l.id.as_str()),
            _ => None,
        }
    }
}

/// Typing a chat line: any printable text up to Lichess's limit; Backspace; Cmd+V or Ctrl+V.
fn edit_chat(text: &mut String, ks: &gpui::Keystroke, cx: &mut Context<ChessApp>) {
    let room = |t: &String| CHAT_MAX.saturating_sub(t.chars().count());
    if os::shortcut(&ks.modifiers) && ks.key == "v" {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            let n = room(text);
            text.extend(t.replace('\n', " ").chars().filter(|c| !c.is_control()).take(n));
        }
    } else if ks.key == "backspace" {
        text.pop();
    } else if os::typing(&ks.modifiers) {
        if let Some(ch) = &ks.key_char {
            if ch.chars().all(|c| !c.is_control()) && room(text) >= ch.chars().count() {
                text.push_str(ch);
            }
        }
    }
}

/// "3 days", "5 h" or "4:05" left to move.
fn time_left_words(secs: u64) -> String {
    if secs >= 2 * 86_400 {
        format!("{} days", secs / 86_400)
    } else if secs >= 2 * 3600 {
        format!("{} h", secs / 3600)
    } else {
        format_clock(secs * 1000)
    }
}

fn days_words(d: u32) -> String {
    if d == 1 { "1 day per move".into() } else { format!("{d} days per move") }
}

impl ChessApp {
    fn token_str(&self) -> String {
        self.token.clone().unwrap_or_default()
    }

    pub(super) fn open_play(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() {
            self.screen = Screen::Login;
            cx.notify();
            return;
        }
        self.screen = Screen::Play;
        self.play.error = None;
        self.ensure_play_running(cx);

        if !matches!(self.play.phase, Phase::Live(_)) {
            self.refresh_games();
        }
        cx.notify();
    }

    pub(super) fn leave_play(&mut self, cx: &mut Context<Self>) {
        if self.play.in_running_game() {
            return;
        }
        // Leaving while waiting cancels the search; a finished game is closed.
        self.play.stop_phase();
        self.play.phase = Phase::Lobby;
        self.screen = Screen::Games;
        cx.notify();
    }

    fn back_to_lobby(&mut self) {
        self.play.stop_phase();
        self.play.phase = Phase::Lobby;
        self.board.reset();
        self.refresh_games();
    }

    fn sound_on(&self) -> bool {
        self.pref("play.sound") != Some("off")
    }

    fn chat_on(&self) -> bool {
        self.pref("play.chat") != Some("off")
    }

    /// Play a system sound without waiting for it.
    fn play_sound(&self, s: Sound) {
        if self.sound_on() {
            os::play_sound(s);
        }
    }

    /// Ask Lichess for the games in progress (and whose turn it is).
    fn refresh_games(&mut self) {
        if self.play.games_loading || !self.signed_in() {
            return;
        }
        self.play.games_loading = true;
        let (token, tx) = (self.token_str(), self.play.tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Incoming::Playing(li_play::playing(&token)));
        });
    }

    /// Start the event stream and the loop that hands network messages to the UI.
    pub(super) fn ensure_play_running(&mut self, cx: &mut Context<Self>) {
        if self.play.events_stop.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            self.play.events_stop = Some(stop.clone());
            let (token, me, tx) = (self.token_str(), self.cfg.lichess_username.clone(), self.play.tx.clone());
            std::thread::spawn(move || {
                let tx2 = tx.clone();
                li_play::stream_events(
                    &token,
                    &me,
                    &stop,
                    move || {
                        let _ = tx2.send(Incoming::EventsConnected);
                    },
                    |e| {
                        let _ = tx.send(Incoming::Event(e));
                    },
                );
            });
        }
        if !self.play.poller {
            self.play.poller = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let alive = this.update(cx, |this, cx| {
                        let mut changed = false;
                        while let Ok(msg) = this.play.rx.try_recv() {
                            this.handle_incoming(msg, cx);
                            changed = true;
                        }
                        this.play_tick();
                        // Redraw for the ticking clocks.
                        if changed || (matches!(this.screen, Screen::Play) && this.play.in_running_game()) {
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
    }

    /// Every tick: warn once when the user's clock runs low.
    fn play_tick(&mut self) {
        let Phase::Live(l) = &mut self.play.phase else { return };
        let Some(g) = l.game.as_ref() else { return };
        if !l.low_warned && g.moves.len() >= 2 && g.low_time(g.me, Instant::now()) {
            l.low_warned = true;
            self.play_sound(Sound::LowTime);
        }
    }

    fn handle_incoming(&mut self, msg: Incoming, cx: &mut Context<Self>) {
        let p = &mut self.play;
        match msg {
            Incoming::EventsConnected => {
                if matches!(p.phase, Phase::Lobby) {
                    p.info = None;
                }
            }
            Incoming::MoveFailed { id, error } => {
                if p.live_id() == Some(id.as_str()) {
                    // The board shows a move Lichess does not have: ask for the real position.
                    if let Phase::Live(l) = &mut p.phase {
                        l.error = Some(error);
                    }
                    self.follow_game(Duration::ZERO);
                }
            }
            Incoming::Event(Ok(ev)) => match ev {
                Event::GameStart(gs) => {
                    if p.live_id() == Some(gs.id.as_str()) {
                        return;
                    }
                    let listed = p.games.iter().any(|g| g.id == gs.id);
                    let waiting = matches!(p.phase, Phase::Waiting { .. });
                    // While waiting, the games list may show the new game before this event does.
                    let known = if waiting { p.before_wait.contains(&gs.id) } else { listed };
                    // A real-time game in progress (after a restart) is picked up from the lobby.
                    let running = !gs.speed.to_lowercase().contains("correspondence")
                        && matches!(p.phase, Phase::Lobby);
                    // A finished game or a correspondence game makes way for a new game.
                    // A tournament pairing opens the board by itself, as on lichess.org.
                    let tournament = matches!(gs.source.as_str(), "arena" | "swiss");
                    let free = waiting
                        || (tournament && matches!(p.phase, Phase::Lobby))
                        || matches!(&p.phase, Phase::Live(l) if l.game.as_ref().is_some_and(|g| g.is_over() || g.is_correspondence()));
                    if gs.playable && ((free && !known) || running) {
                        self.open_live(gs.id.clone(), cx);
                        if waiting || tournament || running {
                            self.enter_live_screen();
                        }
                    } else if !listed {
                        p.games.push(Ongoing {
                            id: gs.id,
                            opponent: gs.opponent,
                            color: gs.color,
                            speed: gs.speed,
                            variant: String::new(),
                            my_turn: None,
                            seconds_left: None,
                            fen: String::new(),
                            playable: gs.playable,
                        });
                    }
                }
                Event::GameFinish(id) => p.games.retain(|g| g.id != id),
                Event::Challenge(c) => {
                    if c.incoming && c.playable && !p.challenges.iter().any(|x| x.id == c.id) {
                        p.challenges.push(c);
                    }
                }
                Event::ChallengeGone { id, declined_by_them, reason } => {
                    p.challenges.retain(|c| c.id != id);
                    if let Phase::Waiting { challenge_id: Some(cid), stop, .. } = &p.phase {
                        if *cid == id && declined_by_them {
                            stop.store(true, Ordering::Relaxed);
                            p.phase = Phase::Lobby;
                            p.error = Some(if reason.is_empty() {
                                format!("{} declined the challenge.", p.opponent_name)
                            } else {
                                format!("{} declined: {reason}", p.opponent_name)
                            });
                        }
                    }
                }
            },
            Incoming::Event(Err(e)) => {
                if e.contains("expired") {
                    self.sign_in_expired(cx);
                } else {
                    p.info = Some("Reconnecting to Lichess…".into());
                }
            }
            Incoming::Game { id, msg } => {
                p.info = None;
                if let (Phase::Live(l), PlayMsg::Full(..)) = (&mut p.phase, &msg) {
                    if l.id == id {
                        l.error = None;
                    }
                }
                let me = self.cfg.lichess_username.clone();
                let mut sound = None;
                let mut ended = false;
                let mut try_premove = false;
                if let Phase::Live(l) = &mut p.phase {
                    if l.id != id {
                        return;
                    }
                    match msg {
                        PlayMsg::Full(full, extra, st) => {
                            let fresh = l.game.is_none();
                            let mut g = LiveGame::new(full, &extra, &me);
                            g.takeback = st.takeback();
                            if fresh && !g.is_over() && g.moves.len() < 2 && !g.is_correspondence() {
                                sound = Some(Sound::Start);
                            }
                            l.game = Some(g);
                            try_premove = true;
                        }
                        PlayMsg::State(st, ex) => {
                            if let Some(g) = l.game.as_mut() {
                                let before = g.moves.len();
                                let was_over = g.is_over();
                                g.apply(st);
                                g.takeback = ex.takeback();
                                if g.moves.len() > before {
                                    sound = Some(g.last_move_sound());
                                } else if g.moves.len() < before {
                                    // A takeback: whatever was picked no longer fits.
                                    self.board.reset();
                                    l.premove = None;
                                    l.view = None;
                                }
                                if g.draw_offer.is_none() {
                                    l.offered_draw = false;
                                }
                                if g.is_over() {
                                    l.confirm = None;
                                    l.premove = None;
                                    self.board.reset();
                                    l.offered_draw = false;
                                    if !was_over {
                                        sound = Some(Sound::End);
                                        ended = true;
                                    }
                                }
                                try_premove = true;
                            }
                        }
                        PlayMsg::Chat(line) => {
                            let mine = line.user.eq_ignore_ascii_case(&me);
                            if let Some(i) = l.chat_pending.iter().position(|t| mine && *t == line.text) {
                                // Our own line coming back: it is already shown.
                                l.chat_pending.remove(i);
                            } else {
                                l.chat.push(line);
                            }
                            l.chat_scroll.scroll_to_bottom();
                        }
                        PlayMsg::OpponentGone(gone) => {
                            if let Some(g) = l.game.as_mut() {
                                g.opponent_gone = gone.map(|s| (s, Instant::now()));
                            }
                        }
                    }
                }
                if let Some(s) = sound {
                    self.play_sound(s);
                }
                if ended {
                    self.auto_after_game(cx);
                }
                if try_premove {
                    self.run_premove();
                }
            }
            Incoming::ChatHistory { id, lines } => {
                if let Phase::Live(l) = &mut p.phase {
                    if l.id == id {
                        let mut merged = lines;
                        for x in l.chat.drain(..) {
                            if !merged.contains(&x) {
                                merged.push(x);
                            }
                        }
                        l.chat = merged;
                        l.chat_scroll.scroll_to_bottom();
                    }
                }
            }
            Incoming::Playing(result) => {
                p.games_loading = false;
                match result {
                    Ok(list) => {
                        p.games = list;
                        p.games_error = None;
                    }
                    Err(e) => p.games_error = Some(e),
                }
            }
            Incoming::GameStreamEnded { id, serial, error } => {
                if let Phase::Live(l) = &mut p.phase {
                    if l.id == id && l.serial == serial && l.game.as_ref().is_none_or(|g| !g.is_over()) {
                        if error.as_ref().is_some_and(|e| e.contains("expired")) {
                            l.error = error;
                        } else {
                            // Dropped or closed early: follow the game again, keeping chat and premove.
                            l.error = error;
                            self.follow_game(Duration::from_secs(3));
                        }
                    }
                }
            }
            Incoming::WaitDone { generation, result } => {
                if generation != p.generation || !matches!(p.phase, Phase::Waiting { .. }) {
                    return;
                }
                match result {
                    // Seek accepted or challenge accepted: the game start event opens the board.
                    Ok(r) if r.is_empty() || r == "accepted" => {
                        if let Phase::Waiting { text, .. } = &mut p.phase {
                            *text = "Opponent found. Starting the game…".into();
                        }
                    }
                    Ok(r) => {
                        p.phase = Phase::Lobby;
                        p.error = Some(if r == "declined" {
                            format!("{} declined the challenge.", p.opponent_name)
                        } else {
                            "The challenge ran out without an answer.".into()
                        });
                    }
                    Err(e) => {
                        p.phase = Phase::Lobby;
                        p.error = Some(e);
                    }
                }
            }
            Incoming::ChallengeId { generation, id } => {
                if generation == p.generation {
                    if let Phase::Waiting { challenge_id, .. } = &mut p.phase {
                        *challenge_id = Some(id);
                    }
                }
            }
            Incoming::AiGame { generation, result } => {
                if generation != p.generation || !matches!(p.phase, Phase::Waiting { .. }) {
                    return;
                }
                match result {
                    Ok(id) => {
                        self.open_live(id, cx);
                        self.enter_live_screen();
                    }
                    Err(e) => {
                        p.phase = Phase::Lobby;
                        p.error = Some(e);
                    }
                }
            }
            Incoming::CorrSeek { generation, result } => {
                if generation != p.generation || !matches!(p.phase, Phase::Waiting { .. }) {
                    return;
                }
                p.phase = Phase::Lobby;
                match result {
                    Ok(_) => {
                        p.notice = Some(
                            "Your correspondence seek is posted. The game shows under Your games once someone joins."
                                .into(),
                        )
                    }
                    Err(e) => p.error = Some(e),
                }
            }
            Incoming::ActionFailed(e) => match &mut p.phase {
                Phase::Live(l) => l.error = Some(e),
                _ => p.error = Some(e),
            },
        }
    }

    /// Show a game on the board and follow it.
    fn open_live(&mut self, id: String, _cx: &mut Context<Self>) {
        self.play.stop_phase();
        self.board.reset();
        self.play.phase = Phase::Live(Box::new(Live {
            id: id.clone(),
            game: None,
            stop: Arc::new(AtomicBool::new(false)),
            serial: 0,
            confirm: None,
            offered_draw: false,
            error: None,
            premove: None,
            view: None,
            chat: Vec::new(),
            chat_pending: Vec::new(),
            draft: String::new(),
            typing: false,
            chat_scroll: gpui::ScrollHandle::new(),
            berserked: false,
            low_warned: false,
        }));
        self.play.error = None;
        self.play.notice = None;
        let (token, tx) = (self.token_str(), self.play.tx.clone());
        {
            let (token, tx, id) = (token.clone(), tx.clone(), id.clone());
            std::thread::spawn(move || {
                if let Ok(lines) = li_play::fetch_chat(&token, &id) {
                    let _ = tx.send(Incoming::ChatHistory { id, lines });
                }
            });
        }
        self.follow_game(Duration::ZERO);
    }

    /// (Re)connect to the game on the board, after `delay`.
    fn follow_game(&mut self, delay: Duration) {
        let (token, tx) = (self.token_str(), self.play.tx.clone());
        self.play.serial += 1;
        let serial = self.play.serial;
        let Phase::Live(l) = &mut self.play.phase else { return };
        l.stop.store(true, Ordering::Relaxed);
        l.stop = Arc::new(AtomicBool::new(false));
        l.serial = serial;
        let (id, stop) = (l.id.clone(), l.stop.clone());
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let tx2 = tx.clone();
            let gid = id.clone();
            let result = li_play::stream_game(&token, &id, &stop, |msg| {
                let _ = tx2.send(Incoming::Game { id: gid.clone(), msg });
            });
            let _ = tx.send(Incoming::GameStreamEnded { id, serial, error: result.err() });
        });
    }

    /// A live game takes over the window: no engine may run beside it.
    fn enter_live_screen(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.board.reset();
        self.screen = Screen::Play;
    }

    // ----- lobby actions -------------------------------------------------

    /// Open Play in friend mode with this opponent filled in.
    pub(super) fn open_play_with_friend(&mut self, name: &str, cx: &mut Context<Self>) {
        self.play.settings.mode = MODE_FRIEND;
        self.play.settings.friend = name.to_string();
        if !self.play.time_ok(self.play.settings.time) {
            self.play.settings.time = 0;
        }
        self.save_play_settings();
        // A finished game makes way for the challenge form.
        if matches!(&self.play.phase, Phase::Live(l) if l.game.as_ref().is_some_and(|g| g.is_over())) {
            self.back_to_lobby();
        }
        self.open_play(cx);
    }

    fn save_play_settings(&mut self) {
        self.cfg.play = self.play.settings.clone();
        storage::save_config(&self.cfg);
    }

    /// Days per move chosen in the lobby; 0 means a real-time game.
    fn lobby_days(&self) -> u32 {
        self.pref("play.days").and_then(|d| d.parse().ok()).filter(|d| li_play::DAYS.contains(d)).unwrap_or(0)
    }

    /// "standard" or "chess960" (random opponents always play standard).
    fn lobby_variant(&self) -> String {
        if self.play.settings.mode == MODE_RANDOM {
            return "standard".into();
        }
        match self.pref("play.variant") {
            Some("chess960") => "chess960".into(),
            _ => "standard".into(),
        }
    }

    fn start_game(&mut self, cx: &mut Context<Self>) {
        let st = self.play.settings.clone();
        let (minutes, inc, _) = TIMES[st.time.min(TIMES.len() - 1)];
        if st.mode == MODE_FRIEND && st.friend.trim().is_empty() {
            self.play.error = Some("Type your friend's Lichess username first.".into());
            cx.notify();
            return;
        }
        self.save_play_settings();
        let days = self.lobby_days();
        let game = NewGame {
            clock: (days == 0).then_some((minutes * 60, inc)),
            days: (days > 0).then_some(days),
            rated: st.rated && st.mode != MODE_COMPUTER,
            color: if st.mode == MODE_RANDOM { "random".into() } else { st.color.clone() },
            variant: self.lobby_variant(),
            fen: None,
        };
        let opp = match st.mode {
            MODE_COMPUTER => Opp::Ai(st.ai_level),
            MODE_FRIEND => Opp::User(st.friend.trim().to_string()),
            _ => Opp::Seek,
        };
        self.launch(opp, game, cx);
    }

    /// Start a game: a seek, a game against the computer, or a challenge to a player.
    fn launch(&mut self, opp: Opp, game: NewGame, cx: &mut Context<Self>) {
        self.play.stop_phase();
        self.board.reset();
        self.play.error = None;
        self.play.notice = None;
        self.play.generation += 1;
        self.play.before_wait = self.play.games.iter().map(|g| g.id.clone()).collect();
        let generation = self.play.generation;
        let stop = Arc::new(AtomicBool::new(false));
        let (token, tx) = (self.token_str(), self.play.tx.clone());
        let kind = if game.rated { "rated" } else { "casual" };
        let what = if game.variant == "standard" {
            game.time_words()
        } else {
            format!("{} {}", li_play::variant_name(&game.variant), game.time_words())
        };
        let text = match &opp {
            Opp::Ai(level) => format!("Starting a {what} game against the computer (level {level})…"),
            Opp::User(u) => format!("Waiting for {u} to accept ({what}, {kind})…"),
            Opp::Seek if game.clock.is_none() => "Posting your correspondence seek…".into(),
            Opp::Seek => format!("Looking for an opponent ({what}, {kind})…"),
        };
        self.play.opponent_name = match &opp {
            Opp::User(u) => u.clone(),
            _ => String::new(),
        };
        self.play.phase = Phase::Waiting { text, stop: stop.clone(), challenge_id: None };
        std::thread::spawn(move || match opp {
            Opp::Ai(level) => {
                let result = li_play::challenge_ai(&token, level, &game);
                let _ = tx.send(Incoming::AiGame { generation, result });
            }
            Opp::User(user) => {
                let tx2 = tx.clone();
                let result = li_play::challenge_user(&token, &user, &game, &stop, |id| {
                    let _ = tx2.send(Incoming::ChallengeId { generation, id });
                });
                let _ = tx.send(Incoming::WaitDone { generation, result });
            }
            Opp::Seek => match li_play::seek(&token, &game, &stop) {
                Ok(Some(id)) => {
                    let _ = tx.send(Incoming::CorrSeek { generation, result: Ok(id) });
                }
                Ok(None) => {
                    let _ = tx.send(Incoming::WaitDone { generation, result: Ok(String::new()) });
                }
                Err(e) => {
                    let _ = tx.send(if game.clock.is_none() {
                        Incoming::CorrSeek { generation, result: Err(e) }
                    } else {
                        Incoming::WaitDone { generation, result: Err(e) }
                    });
                }
            },
        });
        cx.notify();
    }

    /// The finished game's settings, for a rematch or a new opponent.
    fn same_game(g: &LiveGame) -> NewGame {
        NewGame {
            clock: g.clock.map(|(i, inc)| ((i / 1000) as u32, (inc / 1000) as u32)),
            days: g.days,
            rated: g.rated,
            color: if g.me == Color::White { "black".into() } else { "white".into() },
            variant: g.variant.clone(),
            fen: if g.variant == "fromPosition" { g.initial_fen.clone() } else { None },
        }
    }

    /// Same opponent, same time, colours swapped.
    fn rematch(&mut self, cx: &mut Context<Self>) {
        let Phase::Live(l) = &self.play.phase else { return };
        let Some(g) = l.game.as_ref() else { return };
        let game = Self::same_game(g);
        let opp = match g.opponent_side().ai_level {
            Some(level) => Opp::Ai(level),
            None => Opp::User(g.opponent_side().name.clone()),
        };
        self.launch(opp, game, cx);
    }

    /// A random opponent at the same time, when Lichess allows that time for apps.
    fn new_opponent(&mut self, cx: &mut Context<Self>) {
        let Phase::Live(l) = &self.play.phase else { return };
        let Some(g) = l.game.as_ref() else { return };
        let mut game = Self::same_game(g);
        game.color = "random".into();
        game.variant = "standard".into();
        game.fen = None;
        if game.seek_allowed() {
            self.launch(Opp::Seek, game, cx);
        } else {
            self.back_to_lobby();
            self.play.settings.mode = MODE_RANDOM;
            if !self.play.time_ok(self.play.settings.time) {
                self.play.settings.time = 0;
            }
            self.play.error = Some("Lichess pairs apps with random opponents only at 10 minutes or longer. Pick a time below.".into());
            cx.notify();
        }
    }

    fn cancel_wait(&mut self, cx: &mut Context<Self>) {
        if let Phase::Waiting { stop, .. } = &self.play.phase {
            // Closing the connection cancels the seek or challenge on Lichess.
            stop.store(true, Ordering::Relaxed);
        }
        self.play.phase = Phase::Lobby;
        cx.notify();
    }

    fn answer_challenge(&mut self, id: String, accept: bool, cx: &mut Context<Self>) {
        self.play.challenges.retain(|c| c.id != id);
        if accept {
            self.play.stop_phase();
            self.play.generation += 1;
            self.play.before_wait = self.play.games.iter().map(|g| g.id.clone()).collect();
            self.play.phase = Phase::Waiting {
                text: "Starting the game…".into(),
                stop: Arc::new(AtomicBool::new(false)),
                challenge_id: None,
            };
        }
        let (token, tx, generation) = (self.token_str(), self.play.tx.clone(), self.play.generation);
        std::thread::spawn(move || {
            if let Err(e) = lichess::challenge_action(&token, &id, if accept { "accept" } else { "decline" }) {
                let _ = tx.send(if accept {
                    Incoming::WaitDone { generation, result: Err(e) }
                } else {
                    Incoming::ActionFailed(e)
                });
            }
        });
        cx.notify();
    }

    // ----- game actions --------------------------------------------------

    fn send_board_action(&mut self, action: String) {
        let Phase::Live(l) = &self.play.phase else { return };
        let (token, tx, id) = (self.token_str(), self.play.tx.clone(), l.id.clone());
        std::thread::spawn(move || {
            if let Err(e) = lichess::board_action(&token, &id, &action) {
                let _ = tx.send(if action.starts_with("move/") {
                    Incoming::MoveFailed { id, error: e }
                } else {
                    Incoming::ActionFailed(e)
                });
            }
        });
    }

    /// The position the user may move in and their colour: the live position on their turn,
    /// and a premove position while the opponent is thinking.
    pub(super) fn play_board_source(&self) -> Option<(Chess, Color)> {
        let Phase::Live(l) = &self.play.phase else { return None };
        let g = l.game.as_ref()?;
        // Looking back at an earlier position, nothing can be moved.
        if g.is_over() || g.unsupported || l.view.is_some() {
            return None;
        }
        if g.my_turn() {
            Some((g.position().clone(), g.me))
        } else {
            g.premove_position().map(|p| (p, g.me))
        }
    }

    pub(super) fn make_move(&mut self, m: Move) {
        let Phase::Live(l) = &mut self.play.phase else { return };
        let Some(g) = l.game.as_mut() else { return };
        if g.is_over() {
            return;
        }
        if !g.my_turn() {
            // Played as soon as it is the user's turn, if still legal.
            l.premove = Some(m);
            self.board.reset();
            return;
        }
        // Show it at once; the next state from Lichess confirms or corrects it.
        g.play_local(m);
        let sound = g.last_move_sound();
        let action = format!("move/{}", g.uci(m));
        l.premove = None;
        l.error = None;
        self.board.reset();
        self.play_sound(sound);
        self.send_board_action(action);
    }

    /// Play the premove now if it is the user's turn and the move is legal; drop it otherwise.
    fn run_premove(&mut self) {
        let Phase::Live(l) = &mut self.play.phase else { return };
        let Some(pm) = l.premove else { return };
        let Some(g) = l.game.as_ref() else { return };
        if g.is_over() {
            l.premove = None;
            return;
        }
        if !g.my_turn() {
            return;
        }
        l.premove = None;
        if let Some(m) = g.premove_now(pm) {
            self.make_move(m);
        }
    }

    /// Draw offers need a second click to confirm; resign and abort ask in a row of their own.
    fn game_button(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let Phase::Live(l) = &mut self.play.phase else { return };
        if l.confirm != Some(action) {
            l.confirm = Some(action);
            cx.notify();
            return;
        }
        self.confirm_action(cx);
    }

    fn confirm_action(&mut self, cx: &mut Context<Self>) {
        let Phase::Live(l) = &mut self.play.phase else { return };
        let Some(action) = l.confirm.take() else { return };
        if action == "draw/yes" {
            l.offered_draw = true;
        }
        self.send_board_action(action.to_string());
        cx.notify();
    }

    fn send_chat(&mut self, cx: &mut Context<Self>) {
        let me = self.cfg.lichess_username.clone();
        let (token, tx) = (self.token_str(), self.play.tx.clone());
        let Phase::Live(l) = &mut self.play.phase else { return };
        let text = l.draft.trim().to_string();
        if text.is_empty() {
            return;
        }
        l.draft.clear();
        l.chat.push(ChatLine { room: "player".into(), user: me, text: text.clone() });
        l.chat_pending.push(text.clone());
        l.chat_scroll.scroll_to_bottom();
        let id = l.id.clone();
        std::thread::spawn(move || {
            if let Err(e) = li_play::send_chat(&token, &id, &text) {
                let _ = tx.send(Incoming::ActionFailed(format!("The message was not sent. {e}")));
            }
        });
        cx.notify();
    }

    fn review_finished_game(&mut self, cx: &mut Context<Self>) {
        let Phase::Live(l) = &self.play.phase else { return };
        let Some(g) = l.game.as_ref().filter(|g| g.reviewable()) else { return };
        let game = g.to_game();
        self.games.retain(|x| x.id != game.id);
        self.games.insert(0, game.clone());
        self.play.phase = Phase::Lobby;
        let me = self.cfg.lichess_username.clone();
        self.review_game(game, me, cx);
    }

    pub(super) fn play_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        let mut send = false;
        match &mut self.play.phase {
            Phase::Lobby if self.play.settings.mode == MODE_FRIEND => {
                if ks.key == "enter" {
                    self.start_game(cx);
                    return;
                }
                edit_text(&mut self.play.settings.friend, ks, cx);
            }
            Phase::Waiting { .. } if ks.key == "escape" => self.cancel_wait(cx),
            // Arrows go through the moves, also from the chat field, which has no text cursor.
            Phase::Live(l) if matches!(ks.key.as_str(), "left" | "right" | "up" | "down" | "home" | "end") => {
                let moves = l.game.as_ref().map_or(0, |g| g.moves.len());
                let view = browse(l.view, &ks.key, moves);
                if view != l.view {
                    l.view = view;
                    self.board.reset();
                }
            }
            // While the chat field has the keyboard, every other key is text.
            Phase::Live(l) if l.typing => match ks.key.as_str() {
                "enter" => send = true,
                "escape" => l.typing = false,
                _ => edit_chat(&mut l.draft, ks, cx),
            },
            Phase::Live(l) if ks.key == "escape" && l.view.is_some() => l.view = None,
            Phase::Live(l) if ks.key == "escape" => {
                self.board.reset();
                l.confirm = None;
                l.premove = None;
            }
            _ => {}
        }
        if send {
            self.send_chat(cx);
        }
        cx.notify();
    }

    // ----- rendering -----------------------------------------------------

    pub(super) fn render_play(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        match &self.play.phase {
            Phase::Live(_) => self.render_live(sq, cx),
            _ => self.render_lobby(cx),
        }
    }

    fn render_lobby(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let st = self.play.settings.clone();
        let days = self.lobby_days();
        let variant = self.lobby_variant();
        let section = |title: &'static str| {
            div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(title)
        };
        let row = || div().flex().flex_wrap().gap(u(8.));

        let mut content = div()
            .w_full()
            .max_w(u(640.))
            .flex()
            .flex_col()
            .gap(u(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(u(4.))
                    .child(
                        div()
                            .font_family(title_font())
                            .text_size(u(32.))
                            .line_height(u(38.))
                            .font_weight(FontWeight::BOLD)
                            .child("Play on Lichess"),
                    )
                    .child(div().text_color(rgb(th().muted)).text_size(u(14.)).child(
                        "Moves go straight to lichess.org; the engine stays off until the game ends.",
                    )),
            )
            .child(div().flex().flex_col().gap(u(8.)).child(section("Playing as")).child(self.account_chips(cx)));

        if !self.has_scope("board:play") {
            content = content.child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(
                "Your Lichess sign-in does not allow playing yet. Sign out and in again to play games.",
            ));
        }

        if let Phase::Waiting { text, .. } = &self.play.phase {
            content = content.child(
                card()
                    .p(u(22.))
                    .flex()
                    .items_center()
                    .gap(u(16.))
                    .child(img(crate::skins::piece_image(&crate::skins::current(), Role::Knight, Color::White, 40.)).size(u(40.)))
                    .child(div().flex_1().min_w_0().text_size(u(16.)).child(text.clone()))
                    .child(button("cancel-wait", "Cancel", false).on_click(
                        cx.listener(|t, _: &ClickEvent, _, cx| t.cancel_wait(cx)),
                    )),
            );
        } else {
            // Opponent.
            let mode_chip = |id: &'static str, label: &'static str, mode: u8, cx: &mut Context<Self>| {
                chip(id, label, st.mode == mode).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.play.settings.mode = mode;
                    if !t.play.time_ok(t.play.settings.time) {
                        t.play.settings.time = 0;
                    }
                    t.play.error = None;
                    cx.notify()
                }))
            };
            content = content.child(
                div().flex().flex_col().gap(u(8.)).child(section("Opponent")).child(
                    row()
                        .child(mode_chip("m-random", "Random opponent", MODE_RANDOM, cx))
                        .child(mode_chip("m-ai", "Computer", MODE_COMPUTER, cx))
                        .child(mode_chip("m-friend", "Friend", MODE_FRIEND, cx)),
                ),
            );
            if st.mode == MODE_COMPUTER {
                let mut levels = row();
                for lvl in 1..=8u8 {
                    levels = levels.child(
                        chip(SharedString::from(format!("lvl{lvl}")), lvl.to_string(), st.ai_level == lvl)
                            .w(u(40.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                                t.play.settings.ai_level = lvl;
                                cx.notify()
                            })),
                    );
                }
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(8.))
                        .child(section("Strength (1 is easiest)"))
                        .child(levels),
                );
            }
            if st.mode == MODE_FRIEND {
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(8.))
                        .child(section("Friend's Lichess username"))
                        .child(text_field(&st.friend, "username", true)),
                );
            }
            // Variant (computer and friend games).
            if st.mode != MODE_RANDOM {
                let var_chip = |id: &'static str, label: &'static str, key: &'static str, cx: &mut Context<Self>| {
                    chip(id, label, variant == key).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        t.set_pref("play.variant", key);
                        cx.notify()
                    }))
                };
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(8.))
                        .child(section("Variant"))
                        .child(
                            row()
                                .child(var_chip("v-std", "Standard", "standard", cx))
                                .child(var_chip("v-960", "Chess960", "chess960", cx)),
                        )
                        .children((variant == "chess960").then(|| {
                            div().text_size(u(12.)).text_color(rgb(th().muted)).child(
                                "The back-rank pieces start in a random order. Castling: move the king onto its rook.",
                            )
                        })),
                );
            }
            // Time.
            let mut times = row();
            for (i, (m, inc, blitz)) in TIMES.iter().enumerate() {
                if !self.play.time_ok(i) {
                    continue;
                }
                let label = format!("{m}+{inc}{}", if *blitz { " blitz" } else { "" });
                times = times.child(
                    chip(SharedString::from(format!("t{i}")), label, days == 0 && st.time == i).on_click(cx.listener(
                        move |t, _: &ClickEvent, _, cx| {
                            t.play.settings.time = i;
                            t.set_pref("play.days", "0");
                            cx.notify()
                        },
                    )),
                );
            }
            times = times.child(chip("t-corr", "Correspondence", days > 0).on_click(cx.listener(
                |t, _: &ClickEvent, _, cx| {
                    if t.lobby_days() == 0 {
                        t.set_pref("play.days", "3");
                    }
                    cx.notify()
                },
            )));
            let mut time_box = div().flex().flex_col().gap(u(8.)).child(section("Time (minutes + seconds per move)")).child(times);
            if days > 0 {
                let mut drow = row();
                for d in li_play::DAYS {
                    drow = drow.child(
                        chip(SharedString::from(format!("d{d}")), if d == 1 { "1 day".to_string() } else { format!("{d} days") }, days == d)
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                                t.set_pref("play.days", d.to_string());
                                cx.notify()
                            })),
                    );
                }
                time_box = time_box.child(section("Days per move")).child(drow).child(
                    div().text_size(u(12.)).text_color(rgb(th().muted)).child(
                        "Correspondence games run for days. Leave and come back any time: they wait under Your games.",
                    ),
                );
            } else if st.mode == MODE_RANDOM {
                time_box = time_box.child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(
                    "Lichess lets apps play random opponents only at 10 minutes or longer. Blitz works against the computer or a friend.",
                ));
            }
            content = content.child(time_box);
            // Rated, colour.
            let mut extras = div().flex().gap(u(28.));
            if st.mode != MODE_COMPUTER {
                extras = extras.child(
                    div().flex().flex_col().gap(u(8.)).child(section("Rating")).child(
                        row()
                            .child(chip("casual", "Casual", !st.rated).on_click(cx.listener(
                                |t, _: &ClickEvent, _, cx| {
                                    t.play.settings.rated = false;
                                    cx.notify()
                                },
                            )))
                            .child(chip("rated", "Rated", st.rated).on_click(cx.listener(
                                |t, _: &ClickEvent, _, cx| {
                                    t.play.settings.rated = true;
                                    cx.notify()
                                },
                            ))),
                    ),
                );
            }
            if st.mode != MODE_RANDOM {
                let col_chip = |id: &'static str, label: &'static str, val: &'static str, cx: &mut Context<Self>| {
                    chip(id, label, st.color == val).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        t.play.settings.color = val.into();
                        cx.notify()
                    }))
                };
                extras = extras.child(
                    div().flex().flex_col().gap(u(8.)).child(section("Your pieces")).child(
                        row()
                            .child(col_chip("c-random", "Random", "random", cx))
                            .child(col_chip("c-white", "White", "white", cx))
                            .child(col_chip("c-black", "Black", "black", cx)),
                    ),
                );
            }
            content = content.child(extras);
            let go = match st.mode {
                MODE_COMPUTER => "Start game",
                MODE_FRIEND => "Send challenge",
                _ if days > 0 => "Post seek",
                _ => "Find opponent",
            };
            content = content.child(
                button("go", go, true)
                    .h(u(46.))
                    .text_size(u(15.))
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.start_game(cx))),
            );
        }

        content = content
            .children(self.play.error.clone().map(|e| div().text_color(rgb(th().loss)).text_size(u(13.)).child(e)))
            .children(self.play.notice.clone().map(|e| div().text_color(rgb(th().win)).text_size(u(13.)).child(e)))
            .children(self.play.info.clone().map(|e| div().text_color(rgb(th().muted)).text_size(u(13.)).child(e)));

        // Challenges sent to the user.
        if !self.play.challenges.is_empty() {
            let mut list = card().p(u(16.)).flex().flex_col().gap(u(10.)).child(section("Challenges for you"));
            for c in self.play.challenges.clone() {
                let (a, d) = (c.id.clone(), c.id.clone());
                let rating = if c.rating > 0 { format!(" ({})", c.rating) } else { String::new() };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(12.))
                        .child(avatar(&c.from, false))
                        .child(div().flex_1().min_w_0().child(format!(
                            "{}{rating} challenges you: {} {}, {}",
                            c.from,
                            c.time,
                            c.speed,
                            if c.rated { "rated" } else { "casual" }
                        )))
                        .child(button(SharedString::from(format!("acc-{a}")), "Accept", true).h(u(30.)).on_click(
                            cx.listener(move |t, _: &ClickEvent, _, cx| t.answer_challenge(a.clone(), true, cx)),
                        ))
                        .child(button(SharedString::from(format!("dec-{d}")), "Decline", false).h(u(30.)).on_click(
                            cx.listener(move |t, _: &ClickEvent, _, cx| t.answer_challenge(d.clone(), false, cx)),
                        )),
                );
            }
            content = content.child(list);
        }

        // Games in progress.
        content = content.child(self.render_your_games(cx));

        // Sounds.
        let sound = self.sound_on();
        content = content.child(super::shell::setting_row(
            "Sounds",
            "Moves, captures, checks, game start and end, low time",
            super::shell::switch("play-sound", sound).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.set_pref("play.sound", if sound { "off" } else { "on" });
                cx.notify()
            })),
        ));

        div().flex_1().min_h_0().flex().child(
            div()
                .id("lobby")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .justify_center()
                .px_6()
                .pb_6()
                .child(content),
        )
    }

    /// The account's games in progress, with whose turn it is.
    fn render_your_games(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let p = &self.play;
        let my_turns = p.games.iter().filter(|g| g.my_turn == Some(true)).count();
        let header = div()
            .flex()
            .items_center()
            .gap(u(10.))
            .child(
                div().flex_1().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child(
                    if my_turns > 0 { format!("Your games ({my_turns} waiting for your move)") } else { "Your games".to_string() },
                ),
            )
            .child(
                button("games-refresh", if p.games_loading { "Loading…" } else { "Refresh" }, false)
                    .h(u(28.))
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                        t.refresh_games();
                        cx.notify()
                    })),
            );
        let mut list = card().p(u(16.)).flex().flex_col().gap(u(10.)).child(header);
        if let Some(e) = &p.games_error {
            list = list.child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(format!("{e} Press Refresh to try again.")));
        }
        let shown: Vec<Ongoing> = p.games.iter().filter(|g| Some(g.id.as_str()) != p.live_id()).cloned().collect();
        if shown.is_empty() && p.games_error.is_none() {
            list = list.child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(if p.games_loading {
                "Looking for your games…"
            } else {
                "No games in progress. Start one above; correspondence games wait here between moves."
            }));
        }
        let skin = crate::skins::current();
        for g in shown {
            let id = g.id.clone();
            let pos = g.fen.parse::<Fen>().ok().and_then(|f| {
                f.into_position::<Chess>(CastlingMode::Chess960).or_else(PositionError::ignore_invalid_castling_rights).ok()
            });
            let turn = match g.my_turn {
                Some(true) => "Your move".to_string(),
                Some(false) => format!("Waiting for {}", g.opponent),
                None => "In progress".to_string(),
            };
            let left = g.seconds_left.map(|s| format!(" · {} left", time_left_words(s))).unwrap_or_default();
            let variant = if g.variant.is_empty() || g.variant == "standard" {
                String::new()
            } else {
                format!("{} ", li_play::variant_name(&g.variant))
            };
            let mut item = div()
                .flex()
                .items_center()
                .gap(u(12.))
                .children(pos.map(|p| super::board_view::mini_board(&skin, &p, g.color == Color::Black, 56.)))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(u(2.))
                        .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(format!("Against {}", g.opponent)))
                        .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!(
                            "{variant}{} · you play {}{left}",
                            capitalize(&g.speed),
                            if g.color == Color::White { "White" } else { "Black" }
                        )))
                        .child(
                            div()
                                .text_size(u(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if g.my_turn == Some(true) { th().brass } else { th().muted }))
                                .child(turn),
                        ),
                );
            item = if g.playable {
                item.child(
                    button(SharedString::from(format!("open-{id}")), "Open", g.my_turn == Some(true)).h(u(30.)).on_click(
                        cx.listener(move |t, _: &ClickEvent, _, cx| {
                            t.open_live(id.clone(), cx);
                            cx.notify()
                        }),
                    ),
                )
            } else {
                item.child(
                    div().max_w(u(150.)).text_size(u(12.)).text_color(rgb(th().muted)).child("This variant plays only on lichess.org."),
                )
            };
            list = list.child(item);
        }
        list
    }

    fn render_live(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let Phase::Live(l) = &self.play.phase else { return div() };
        let Some(g) = l.game.as_ref() else {
            return div().flex_1().flex().items_center().justify_center().child(
                div().flex().flex_col().gap(u(12.)).items_center()
                    .child(div().text_size(u(18.)).child("Connecting to the game…"))
                    .children(l.error.clone().map(|e| div().text_color(rgb(th().loss)).child(e)))
                    .child(button("conn-back", "Back to the lobby", false).on_click(cx.listener(
                        |t, _: &ClickEvent, _, cx| {
                            t.back_to_lobby();
                            cx.notify()
                        },
                    ))),
            );
        };
        if g.unsupported {
            let id = g.id.clone();
            return div().flex_1().flex().items_center().justify_center().child(
                div().flex().flex_col().gap(u(12.)).items_center()
                    .child(format!(
                        "This game is {}, which this app's board can't play. Play it on lichess.org/{id}.",
                        li_play::variant_name(&g.variant)
                    ))
                    .child(button("unsup-back", "Back to the lobby", false).on_click(cx.listener(
                        |t, _: &ClickEvent, _, cx| {
                            t.back_to_lobby();
                            cx.notify()
                        },
                    ))),
            );
        }
        let now = Instant::now();
        let flipped = g.me == Color::Black;
        let board_px = 8.0 * sq;

        // ----- board -----
        let skin = crate::skins::current();
        let mut highlights = Vec::new();
        let view = l.view.filter(|&i| i < g.moves.len());
        let shown = view.unwrap_or(g.moves.len());
        if let Some(m) = shown.checked_sub(1).map(|i| g.moves[i]) {
            if let Some(f) = m.from() {
                highlights.push((f, skin.last_from_color()));
            }
            highlights.push((m.to(), skin.last_color()));
        }
        if let Some(pm) = l.premove.filter(|_| view.is_none()) {
            if let Some(f) = pm.from() {
                highlights.push((f, hex_alpha(th().brass, 0.35)));
            }
            highlights.push((pm.to(), hex_alpha(th().brass, 0.5)));
        }
        let pos = g.positions[shown].clone();
        let board = self.board_el(
            BoardSpec { pos: &pos, flipped, s: sq, highlights, badge_at: None, arrows: Vec::new(), input: Some(BoardKind::Play), coords: None, pieces: None },
            cx,
        );
        // A click on the board cancels a premove (a new one can be made right away) and
        // takes the keyboard away from the chat.
        let board = div().child(board).capture_any_mouse_down(cx.listener(|t, _: &MouseDownEvent, _, cx| {
            if let Phase::Live(l) = &mut t.play.phase {
                l.typing = false;
                if l.premove.take().is_some() {
                    cx.notify();
                }
            }
        }));
        let chat_on = self.chat_on();
        let sound_on = self.sound_on();
        let Phase::Live(l) = &self.play.phase else { return div() };
        let Some(g) = l.game.as_ref() else { return div() };

        // ----- players and clocks -----
        let player_bar = |color: Color| {
            let side = if color == Color::White { &g.white } else { &g.black };
            let running = !g.is_over() && g.turn() == color && g.moves.len() >= 2 && g.clock.is_some();
            let ms = g.time_left(color, now);
            let low = g.low_time(color, now);
            let clock_text = match (g.clock, g.days) {
                (Some(_), _) => format_clock(ms),
                (None, Some(d)) => if d == 1 { "1 day".to_string() } else { format!("{d} days") },
                (None, None) => "∞".into(),
            };
            let clock = div()
                .w(u(116.))
                .h(u(38.))
                .flex()
                .items_center()
                .justify_end()
                .px(u(12.))
                .rounded(rad(8.))
                .font_family(title_font())
                .text_size(u(if g.clock.is_some() { 22. } else { 16. }))
                .font_weight(FontWeight::BOLD)
                .border(bw())
                .border_color(if low { rgb(th().loss).into() } else { hex_alpha(th().line, 0.0) })
                .bg(rgb(if running { if low { 0x5a2320 } else { 0xf3eee2 } } else { th().raised }))
                .text_color(rgb(if running && !low { 0x1b2233 } else if low { th().loss } else { th().muted }))
                .child(clock_text);
            div()
                .flex()
                .items_center()
                .gap(u(10.))
                .h(u(52.))
                .w(u(board_px))
                .child(avatar(&side.name, color == Color::White))
                .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(side.name.clone()))
                .children((side.rating > 0).then(|| {
                    div().text_size(u(13.)).text_color(rgb(th().muted)).child(side.rating.to_string())
                }))
                .children((color == g.me).then(|| {
                    div()
                        .px(u(7.))
                        .h(u(18.))
                        .flex()
                        .items_center()
                        .rounded(round_r())
                        .bg(hex_alpha(th().brass, 0.18))
                        .text_color(rgb(th().brass))
                        .text_size(u(11.))
                        .font_weight(FontWeight::BOLD)
                        .child("You")
                }))
                .child(div().flex_1())
                .child(clock)
        };
        let board_col = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(u(6.))
            .child(player_bar(!g.me))
            .child(board)
            .child(player_bar(g.me));

        // ----- side panel -----
        let opp = g.opponent_side().name.clone();
        let human = !g.against_computer();
        let status = if g.is_over() {
            g.result_text()
        } else if g.my_turn() {
            if g.moves.len() < 2 && !g.is_correspondence() {
                "Your move. The clock starts after both first moves.".into()
            } else {
                "Your move".into()
            }
        } else {
            format!("Waiting for {opp}")
        };
        let mut panel = card().p(u(20.)).flex().flex_col().gap(u(14.)).child(
            div()
                .font_family(title_font())
                .text_size(u(if g.is_over() { 26. } else { 20. }))
                .line_height(u(if g.is_over() { 32. } else { 26. }))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(match (g.is_over(), g.winner) {
                    (true, Some(w)) if w == g.me => th().win,
                    (true, Some(_)) => th().loss,
                    _ => th().text,
                }))
                .child(status),
        );
        let time = match (g.clock, g.days) {
            (Some((i, inc)), _) => {
                if i % 60_000 == 0 { format!("{}+{}", i / 60_000, inc / 1000) } else { format!("{}+{}", i as f32 / 60_000.0, inc / 1000) }
            }
            (None, Some(d)) => days_words(d),
            (None, None) => "Unlimited".into(),
        };
        let mut meta = Vec::new();
        if g.variant != "standard" {
            meta.push(li_play::variant_name(&g.variant).to_string());
        }
        meta.push(format!("{} {time}", capitalize(&g.speed)));
        meta.push((if g.rated { "rated" } else { "casual" }).to_string());
        if g.tournament_id.is_some() {
            meta.push("arena".into());
        }
        panel = panel.child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(meta.join(" · ")));

        let banner = || div().flex().items_center().gap(u(10.)).p(u(12.)).rounded(rad(10.)).bg(hex_alpha(th().brass, 0.12));
        let note = |t: String| div().text_size(u(13.)).text_color(rgb(th().brass)).child(t);

        if let Some(i) = view {
            let at = match i.checked_sub(1) {
                None => "the start position".to_string(),
                Some(j) => {
                    let before = &g.positions[j];
                    let dots = if before.turn() == Color::White { "." } else { "…" };
                    format!("after {}{dots} {}", before.fullmoves(), g.sans[j])
                }
            };
            panel = panel.child(
                banner()
                    .child(div().flex_1().min_w_0().child(format!("Looking back: {at}")))
                    .child(button("view-live", "Back to the game", true).h(u(30.)).on_click(cx.listener(
                        |t, _: &ClickEvent, _, cx| {
                            if let Phase::Live(l) = &mut t.play.phase {
                                l.view = None;
                            }
                            cx.notify()
                        },
                    ))),
            );
        }

        if g.is_over() {
            let mut actions = div().flex().flex_wrap().gap(u(10.));
            if g.reviewable() {
                actions = actions.child(
                    button("review-live", "Review this game", true)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.review_finished_game(cx))),
                );
            }
            actions = actions.child(
                button("rematch", "Rematch", !g.reviewable())
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.rematch(cx))),
            );
            if human {
                actions = actions.child(
                    button("new-opp", "New opponent", false)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.new_opponent(cx))),
                );
            }
            actions = actions.child(button("new-game", "New game", false).on_click(cx.listener(
                |t, _: &ClickEvent, _, cx| {
                    t.back_to_lobby();
                    cx.notify()
                },
            )));
            panel = panel.child(actions);
            if !g.reviewable() && g.initial_fen.is_some() && !g.moves.is_empty() {
                panel = panel.child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(
                    "The review works for games from the normal start position only.",
                ));
            }
        } else {
            // Premove.
            if let Some(pm) = l.premove {
                let from = pm.from().map(|s| s.to_string()).unwrap_or_default();
                panel = panel.child(note(format!("Premove {from} to {}. Click the board or press Esc to cancel.", pm.to())));
            }
            // Opponent's draw offer.
            if g.draw_offer.is_some_and(|c| c != g.me) {
                panel = panel.child(
                    banner()
                        .border(bw())
                        .border_color(rgb(th().brass))
                        .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(format!("{opp} offers a draw.")))
                        .child(button("draw-acc", "Accept", true).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, _| t.send_board_action("draw/yes".into()),
                        )))
                        .child(button("draw-dec", "Decline", false).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, _| t.send_board_action("draw/no".into()),
                        ))),
                );
            } else if l.offered_draw || g.draw_offer == Some(g.me) {
                panel = panel.child(note("Draw offered. Waiting for an answer.".into()));
            }
            // Takebacks.
            match g.takeback {
                Some(c) if c != g.me => {
                    panel = panel.child(
                        banner()
                            .border(bw())
                            .border_color(rgb(th().brass))
                            .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(format!("{opp} asks to take back a move.")))
                            .child(button("tb-acc", "Accept", true).h(u(30.)).on_click(cx.listener(
                                |t, _: &ClickEvent, _, _| t.send_board_action("takeback/yes".into()),
                            )))
                            .child(button("tb-dec", "Decline", false).h(u(30.)).on_click(cx.listener(
                                |t, _: &ClickEvent, _, _| t.send_board_action("takeback/no".into()),
                            ))),
                    );
                }
                Some(_) => {
                    panel = panel.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(u(10.))
                            .child(div().flex_1().child(note("Takeback asked. Waiting for an answer.".into())))
                            .child(button("tb-cancel", "Cancel", false).h(u(28.)).on_click(cx.listener(
                                |t, _: &ClickEvent, _, _| t.send_board_action("takeback/no".into()),
                            ))),
                    );
                }
                None => {}
            }
            // Threefold repetition.
            if g.threefold() {
                panel = panel.child(
                    banner()
                        .child(div().flex_1().child("The same position has come up three times."))
                        .child(button("claim-3f", "Claim draw", true).h(u(30.)).on_click(cx.listener(
                            // Lichess turns a draw offer into a claim when the repetition is there.
                            |t, _: &ClickEvent, _, _| t.send_board_action("draw/yes".into()),
                        ))),
                );
            }
            // Opponent left.
            if let Some((secs, since)) = g.opponent_gone {
                let left = secs.saturating_sub(now.saturating_duration_since(since).as_secs());
                panel = panel.child(if left == 0 {
                    div().flex().flex_wrap().items_center().gap(u(10.))
                        .child(div().flex_1().min_w(u(120.)).child(format!("{opp} left the game.")))
                        .child(button("claim", "Claim the win", true).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, _| t.send_board_action("claim-victory".into()),
                        )))
                        .child(button("claim-draw", "Call it a draw", false).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, _| t.send_board_action("claim-draw".into()),
                        )))
                } else {
                    note(format!("{opp} left the game. You can claim the win in {left} s."))
                });
            }
            // Berserk (arena games, before the first move).
            let my_moves = g.moves.len() / 2 + usize::from(g.me == Color::White && g.moves.len() % 2 == 1);
            if g.tournament_id.is_some() && g.clock.is_some() && my_moves == 0 {
                panel = panel.child(if l.berserked {
                    note("You went berserk: half the time, an extra point if you win.".into())
                } else {
                    div()
                        .flex()
                        .items_center()
                        .gap(u(10.))
                        .child(div().flex_1().text_size(u(13.)).text_color(rgb(th().muted)).child(
                            "Arena game: berserk halves your clock for an extra point if you win.",
                        ))
                        .child(button("berserk", "Berserk", false).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, cx| {
                                if let Phase::Live(l) = &mut t.play.phase {
                                    l.berserked = true;
                                }
                                t.send_board_action("berserk".into());
                                cx.notify()
                            },
                        )))
                });
            }
            // Resign / abort, asked once more.
            if let Some(action @ ("resign" | "abort")) = l.confirm {
                let (q, yes) = if action == "resign" {
                    ("Resign this game?", "Resign")
                } else {
                    ("Abort this game? It won't count.", "Abort")
                };
                panel = panel.child(
                    banner()
                        .bg(hex_alpha(th().loss, 0.12))
                        .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(q))
                        .child(button("confirm-yes", yes, true).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, cx| t.confirm_action(cx),
                        )))
                        .child(button("confirm-no", "Keep playing", false).h(u(30.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, cx| {
                                if let Phase::Live(l) = &mut t.play.phase {
                                    l.confirm = None;
                                }
                                cx.notify()
                            },
                        ))),
                );
            }
            let confirm = l.confirm;
            let mut actions = div().flex().flex_wrap().gap(u(10.));
            if g.can_abort() {
                actions = actions.child(
                    button("abort", "Abort", false)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.game_button("abort", cx))),
                );
            } else {
                actions = actions.child(
                    button("resign", "Resign", false)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.game_button("resign", cx))),
                );
                if human && !l.offered_draw && g.draw_offer.is_none() {
                    actions = actions.child(
                        button(
                            "offer-draw",
                            if confirm == Some("draw/yes") { "Click again to offer" } else { "Offer draw" },
                            false,
                        )
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.game_button("draw/yes", cx))),
                    );
                }
            }
            if my_moves > 0 && g.takeback.is_none() {
                actions = actions.child(
                    button("takeback", "Takeback", false)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, _| t.send_board_action("takeback/yes".into()))),
                );
            }
            if g.is_correspondence() {
                actions = actions.child(button("corr-back", "Your games", false).on_click(cx.listener(
                    |t, _: &ClickEvent, _, cx| {
                        t.back_to_lobby();
                        cx.notify()
                    },
                )));
            }
            panel = panel.child(actions);
        }
        panel = panel.children(l.error.clone().map(|e| div().text_color(rgb(th().loss)).text_size(u(13.)).child(e)));

        // ----- chat -----
        let chat_card = (human && chat_on).then(|| {
            let mut lines = div()
                .id("chat-lines")
                .track_scroll(&l.chat_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(u(4.));
            if l.chat.is_empty() {
                lines = lines.child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("Say hello to {opp}.")));
            }
            for (i, c) in l.chat.iter().enumerate() {
                let line = div().id(("chat", i)).text_size(u(13.)).flex().flex_wrap().gap(u(6.));
                lines = lines.child(if c.from_lichess() {
                    line.text_color(rgb(th().muted)).child(c.text.clone())
                } else {
                    line.child(div().font_weight(FontWeight::SEMIBOLD).child(c.user.clone()))
                        .children((c.room == "spectator").then(|| div().text_color(rgb(th().faint)).child("(spectator)")))
                        .child(div().min_w_0().child(c.text.clone()))
                });
            }
            let typing = l.typing;
            let field = div()
                .id("chat-field")
                .flex_1()
                .flex()
                .items_center()
                .h(u(34.))
                .px(u(12.))
                .rounded(rad(9.))
                .bg(rgb(th().raised))
                .border(bw())
                .border_color(rgb(if typing { th().brass } else { th().line }))
                .text_size(u(13.))
                .cursor_text()
                .overflow_hidden()
                .child(if l.draft.is_empty() {
                    div().text_color(rgb(th().muted)).child(if typing { "Type, then press Enter" } else { "Click to write a message" })
                } else {
                    // The end of a long line stays in view, next to the caret.
                    div().flex().min_w_0().overflow_hidden().justify_end().whitespace_nowrap().text_color(rgb(th().text))
                        .child(div().flex_shrink_0().child(l.draft.clone()))
                })
                .children(typing.then(|| div().w(u(2.)).h(u(16.)).ml(u(1.)).bg(rgb(th().brass))))
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    if let Phase::Live(l) = &mut t.play.phase {
                        l.typing = true;
                    }
                    cx.notify()
                }));
            card()
                .flex_1()
                .min_h(u(150.))
                .max_h(u(260.))
                .p(u(14.))
                .flex()
                .flex_col()
                .gap(u(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(div().flex_1().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child("Chat"))
                        .child(chip("chat-hide", "Hide", false).h(u(24.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            if let Phase::Live(l) = &mut t.play.phase {
                                l.typing = false;
                            }
                            t.set_pref("play.chat", "off");
                            cx.notify()
                        }))),
                )
                .child(lines)
                .child(
                    div().flex().gap(u(8.)).child(field).child(
                        button("chat-send", "Send", true)
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.send_chat(cx))),
                    ),
                )
        });

        // ----- move list -----
        let mut moves = div().id("live-moves").flex().flex_col().gap(u(2.)).overflow_y_scroll().flex_1().min_h_0();
        for (i, pair) in g.sans.chunks(2).enumerate() {
            moves = moves.child(
                div()
                    .flex()
                    .gap(u(10.))
                    .text_size(u(14.))
                    .child(div().w(u(34.)).text_color(rgb(th().muted)).child(format!("{}.", i + 1)))
                    .child(div().w(u(80.)).child(pair[0].clone()))
                    .children(pair.get(1).map(|m| div().w(u(80.)).child(m.clone()))),
            );
        }
        let mut header = div()
            .flex()
            .items_center()
            .gap(u(6.))
            .child(div().flex_1().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().muted)).child("Moves"));
        if human && !chat_on {
            header = header.child(chip("chat-show", "Show chat", false).h(u(24.)).on_click(cx.listener(
                |t, _: &ClickEvent, _, cx| {
                    t.set_pref("play.chat", "on");
                    cx.notify()
                },
            )));
        }
        header = header.child(
            chip("snd", if sound_on { "Sound on" } else { "Sound off" }, sound_on).h(u(24.)).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    t.set_pref("play.sound", if sound_on { "off" } else { "on" });
                    cx.notify()
                },
            )),
        );
        let move_card = card().flex_1().min_h(u(80.)).p(u(16.)).flex().flex_col().gap(u(8.)).child(header).child(moves);

        let side = div()
            .flex_1()
            .min_w(u(320.))
            .max_w(u(460.))
            .h(u(board_px + 52. * 2. + 12.))
            .flex()
            .flex_col()
            .gap(u(12.))
            .child(panel)
            .children(chat_card)
            .child(move_card);

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .justify_center()
            .gap(u(28.))
            .px(u(24.))
            .pt(u(4.))
            .child(board_col)
            .child(side)
    }
}
