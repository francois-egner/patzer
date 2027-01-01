//! The GPUI interface: start screen, game list, analysis progress, review and Lichess play.

#[path = "ui_play.rs"]
mod play_view;
#[path = "ui_board.rs"]
mod board_view;
#[path = "ui_puzzle.rs"]
mod puzzle_view;
#[path = "ui_shell.rs"]
mod shell;
#[path = "ui_explore.rs"]
mod explore_view;
#[path = "ui_watch.rs"]
mod watch_view;
#[path = "ui_social.rs"]
mod social_view;
#[path = "ui_events.rs"]
mod events_view;
#[path = "ui_learn.rs"]
mod learn_view;
#[path = "ui_accounts.rs"]
mod accounts_view;
#[path = "ui_result.rs"]
mod result_view;
#[path = "ui_desk.rs"]
mod desk;
#[path = "ui_lessons.rs"]
mod lessons_view;
#[path = "ui_auto.rs"]
mod auto_view;
#[path = "ui_retry.rs"]
mod retry_view;
#[path = "ui_training.rs"]
mod training_view;
#[path = "ui_found.rs"]
mod found_view;
#[path = "ui_today.rs"]
mod today_view;
#[path = "ui_drills.rs"]
mod drills_view;
#[path = "ui_scout.rs"]
mod scout_view;
#[path = "ui_gaps.rs"]
mod gaps_view;
#[path = "ui_openings.rs"]
mod openings_view;
#[path = "ui_insights.rs"]
mod insights_view;
#[path = "ui_setup.rs"]
mod setup_view;
#[path = "ui_update.rs"]
mod update_view;
#[path = "ui_offline.rs"]
mod offline_view;

use board_view::{BoardKind, BoardSpec, BoardUi};

use crate::badges;
use crate::chesscom;
use crate::games::{Game, Source};
use crate::lichess;
use crate::os;
use crate::pixel_ui;
use crate::engine::{self, Eval, Job};
use crate::review::{self, Class, GameReview};
use crate::storage;
use gpui::{
    App, Bounds, BoxShadow, ClickEvent, Context, FocusHandle, FontWeight, Hsla, KeyDownEvent,
    MouseButton, MouseDownEvent, PathBuilder, Pixels, Render, SharedString, Window, canvas, div,
    fill, img, point, prelude::*, px, rgb, rgba, size,
};
use shakmaty::{Chess, Color, File, Position, Rank, Role, Square};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Theme: night tournament hall — navy, ivory, brass.
// ---------------------------------------------------------------------------

/// Window colours for one theme.
struct Palette {
    bg: u32,
    side: u32,
    surface: u32,
    raised: u32,
    line: u32,
    text: u32,
    muted: u32,
    faint: u32,
    brass: u32,
    brass_hi: u32,
    accent_ink: u32,
    win: u32,
    loss: u32,
    draw: u32,
    shadow: u32,
}

const DARK: Palette = Palette {
    bg: 0x13161d,
    side: 0x0f1218,
    surface: 0x1a1e27,
    raised: 0x232835,
    line: 0x2a3040,
    text: 0xeef0f4,
    muted: 0x8a93a6,
    faint: 0x5d6678,
    brass: 0xe3b34f,
    brass_hi: 0xf0c565,
    accent_ink: 0x1d1505,
    win: 0x5cc27a,
    loss: 0xef6b5f,
    draw: 0x8a93a6,

    shadow: 0x000000,
};

const LIGHT: Palette = Palette {
    bg: 0xf3f4f6,
    side: 0xe8eaef,
    surface: 0xffffff,
    raised: 0xf0f2f5,
    line: 0xe0e3e9,
    text: 0x161a22,
    muted: 0x5f6878,
    faint: 0x9aa2b1,
    brass: 0xa8771b,
    brass_hi: 0x8f6512,
    accent_ink: 0xffffff,
    win: 0x2f9a52,
    loss: 0xd6453a,
    draw: 0x6c7486,

    shadow: 0x1e283c,
};

const PIXEL_DARK: Palette = Palette {
    bg: 0x1d1430, side: 0x140d22, surface: 0x2c1f45, raised: 0x3a2a5a, line: 0x0b0612,
    text: 0xf4e7c6, muted: 0xa48fcf, faint: 0x6f5a96, brass: 0xe8a33c, brass_hi: 0xf2bd5c,
    accent_ink: 0x1d1430, win: 0x6fd08c, loss: 0xef5b5b, draw: 0xa48fcf, shadow: 0x0b0612,
};
const PIXEL_LIGHT: Palette = Palette {
    bg: 0xefe3bf, side: 0xe6d6aa, surface: 0xfbf3dc, raised: 0xecdcb2, line: 0x2b1d3a,
    text: 0x2b1d3a, muted: 0x6b5888, faint: 0x9d8ab8, brass: 0xc0661f, brass_hi: 0xa85414,
    accent_ink: 0xfff8e6, win: 0x2f8a4a, loss: 0xc8372d, draw: 0x6b5888, shadow: 0x8f7bab,
};
const ANALOG_DARK: Palette = Palette {
    bg: 0x1f1812, side: 0x191410, surface: 0x2a2119, raised: 0x352a20, line: 0x45382a,
    text: 0xefe3cc, muted: 0xb09d80, faint: 0x7d6c55, brass: 0xd29a5a, brass_hi: 0xe0ad70,
    accent_ink: 0x1f1812, win: 0x8fbf74, loss: 0xe07a5f, draw: 0xb09d80, shadow: 0x000000,
};
const ANALOG_LIGHT: Palette = Palette {
    bg: 0xf4ecdc, side: 0xebdfc6, surface: 0xfbf6ea, raised: 0xefe4cc, line: 0xd8c7a4,
    text: 0x2a2118, muted: 0x7a6a52, faint: 0xa8977a, brass: 0x6b4426, brass_hi: 0x573519,
    accent_ink: 0xfbf6ea, win: 0x3d6b35, loss: 0xa8321f, draw: 0x7a6a52, shadow: 0x3b2414,
};
const SWISS_DARK: Palette = Palette {
    bg: 0x0e0e0e, side: 0x0a0a0a, surface: 0x151515, raised: 0x1e1e1e, line: 0x2a2a2a,
    text: 0xf2f2f2, muted: 0x8c8c8c, faint: 0x5a5a5a, brass: 0xff4433, brass_hi: 0xff6655,
    accent_ink: 0xffffff, win: 0x3fbf73, loss: 0xff4433, draw: 0x8c8c8c, shadow: 0x000000,
};
const SWISS_LIGHT: Palette = Palette {
    bg: 0xffffff, side: 0xf5f5f5, surface: 0xffffff, raised: 0xf2f2f2, line: 0xe5e5e5,
    text: 0x111111, muted: 0x6e6e6e, faint: 0xa6a6a6, brass: 0xe63322, brass_hi: 0xc92a1b,
    accent_ink: 0xffffff, win: 0x1f8a4c, loss: 0xe63322, draw: 0x6e6e6e, shadow: 0x000000,
};

/// How raised things cast a shadow.
#[derive(Clone, Copy, PartialEq)]
enum Shade {
    /// Blurred, as in Classic.
    Soft,
    /// A hard block offset down and right by this many design pixels (pixel art).
    Hard(f32),
    None,
}

/// A whole-window look: colours for night and day, type, corners, borders and shadows.
struct AppTheme {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    dark: Palette,
    light: Palette,
    /// Body text font, and the font of page titles and big numbers.
    body: &'static str,
    title: &'static str,
    /// Fonts used when `body` / `title` are bundled files that failed to load.
    body_fallback: &'static str,
    title_fallback: &'static str,
    /// Corner radius multiplier: 1 keeps the designed radius, 0 makes everything square.
    radius: f32,
    /// Whether round dots, pills and switches stay round.
    round: bool,
    /// Width of full borders, in design pixels.
    border: f32,
    shade: Shade,
    /// The board skin picked along with the theme.
    skin: &'static str,
    /// Use the pixel sprites (icons, badges, mascot) from `pixel_ui`.
    sprites: bool,
}

const THEMES: [AppTheme; 4] = [
    AppTheme {
        id: "classic", name: "Classic", desc: "Navy, ivory and brass.",
        dark: DARK, light: LIGHT, body: os::SANS, title: os::SERIF,
        body_fallback: os::SANS, title_fallback: os::SERIF,
        radius: 1.0, round: true, border: 1.0, shade: Shade::Soft, skin: "night", sprites: false,
    },
    AppTheme {
        id: "pixel", name: "Pixel arcade", desc: "Plum and gold, pixel frames, pixel font and sprites.",
        dark: PIXEL_DARK, light: PIXEL_LIGHT, body: "Departure Mono", title: "Silkscreen",
        body_fallback: os::MONO, title_fallback: os::MONO,
        radius: 0.0, round: false, border: 2.0, shade: Shade::Hard(4.0), skin: "pixel", sprites: true,
    },
    AppTheme {
        id: "analog", name: "Analog scoresheet", desc: "Cream paper, walnut, serif titles.",
        dark: ANALOG_DARK, light: ANALOG_LIGHT, body: os::SANS, title: os::SERIF,
        body_fallback: os::SANS, title_fallback: os::SERIF,
        radius: 0.35, round: true, border: 1.0, shade: Shade::None, skin: "walnut", sprites: false,
    },
    AppTheme {
        id: "swiss", name: "Minimal Swiss", desc: "White, black and one red accent.",
        dark: SWISS_DARK, light: SWISS_LIGHT, body: os::GROTESK, title: os::GROTESK,
        body_fallback: os::GROTESK, title_fallback: os::GROTESK,
        radius: 0.2, round: true, border: 1.0, shade: Shade::None, skin: "swiss", sprites: false,
    },
];

static LIGHT_THEME: AtomicBool = AtomicBool::new(false);
static THEME: AtomicUsize = AtomicUsize::new(0);
/// Set once the bundled pixel fonts are registered.
static PIXEL_FONTS: AtomicBool = AtomicBool::new(false);

fn theme() -> &'static AppTheme {
    &THEMES[THEME.load(Ordering::Relaxed).min(THEMES.len() - 1)]
}

/// Selects a window theme by id; unknown ids select Classic.
fn set_theme(id: &str) {
    THEME.store(THEMES.iter().position(|t| t.id == id).unwrap_or(0), Ordering::Relaxed);
}

/// Id of the current window theme.
pub fn theme_id() -> &'static str {
    theme().id
}

/// Whether the current theme uses the pixel sprites.
pub fn pixel_sprites() -> bool {
    theme().sprites
}

/// The current window colours.
fn th() -> &'static Palette {
    let t = theme();
    if LIGHT_THEME.load(Ordering::Relaxed) { &t.light } else { &t.dark }
}

/// Whether the bundled pixel fonts were registered.
pub(crate) fn pixel_fonts_loaded() -> bool {
    PIXEL_FONTS.load(Ordering::Relaxed)
}

fn fonts_ok(t: &AppTheme) -> bool {
    t.id != "pixel" || PIXEL_FONTS.load(Ordering::Relaxed)
}

/// Font for body text.
fn body_font() -> &'static str {
    let t = theme();
    os::font(if fonts_ok(t) { t.body } else { t.body_fallback })
}

/// Font for page titles, headings and big numbers.
fn title_font() -> &'static str {
    let t = theme();
    os::font(if fonts_ok(t) { t.title } else { t.title_fallback })
}

/// Font for sentences that quote moves. Silkscreen has capitals only, which would turn the
/// pawn capture "bxc6" into what reads as the bishop capture "Bxc6".
fn prose_font() -> &'static str {
    if title_font() == "Silkscreen" { body_font() } else { title_font() }
}

/// A corner radius, scaled by the theme (square in Pixel arcade).
fn rad(v: f32) -> Pixels {
    u(v * theme().radius)
}

/// Radius for dots, pills and switch knobs: round, or square where the theme is square.
fn round_r() -> Pixels {
    if theme().round { u(999.) } else { u(0.) }
}

/// Width of a full border.
fn bw() -> Pixels {
    u(theme().border)
}

/// Registers the pixel fonts from `assets/fonts` (next to the app bundle's resources, or the source folder).
fn load_fonts(cx: &mut App) {
    os::set_installed_fonts(&cx.text_system().all_font_names());
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    // Only development builds look in the source folder: a published app must not know its path.
    #[cfg(debug_assertions)]
    dirs.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(contents) = exe.parent().and_then(|p| p.parent()) {
            dirs.insert(0, contents.join("Resources/fonts"));
        }
        // Windows and Linux: beside the program.
        if let Some(folder) = exe.parent() {
            dirs.insert(0, folder.join("fonts"));
        }
    }
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let fonts: Vec<std::borrow::Cow<'static, [u8]>> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "ttf" || x == "otf"))
            .filter_map(|p| std::fs::read(p).ok().map(Into::into))
            .collect();
        if fonts.len() >= 2 && cx.text_system().add_fonts(fonts).is_ok() {
            PIXEL_FONTS.store(true, Ordering::Relaxed);
            return;
        }
    }
}

const TITLEBAR_H: f32 = 52.0;

/// The layout is designed for a window of this size; everything scales from it.
const DESIGN_W: f32 = 1360.0;
const DESIGN_H: f32 = 900.0;

/// Current interface scale (1.0 at the design size). Set at the start of each frame.
static UI_SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32

fn ui_scale() -> f32 {
    f32::from_bits(UI_SCALE.load(Ordering::Relaxed))
}

/// A length in design pixels, scaled to the window. Use instead of `px` for layout.
fn u(v: f32) -> Pixels {
    px(v * ui_scale())
}
const MAX_GAMES: usize = 60;

fn hex_alpha(c: u32, a: f32) -> Hsla {
    let a8 = (a.clamp(0.0, 1.0) * 255.0) as u32;
    rgba((c << 8) | a8).into()
}

fn soft_shadow(y: f32, blur: f32, alpha: f32) -> Vec<BoxShadow> {
    match theme().shade {
        Shade::None => return vec![],
        Shade::Hard(d) => {
            return vec![BoxShadow {
                color: hex_alpha(th().shadow, 1.0),
                offset: point(u(d), u(d)),
                blur_radius: u(0.),
                spread_radius: u(0.),
                inset: false,
            }];
        }
        Shade::Soft => {}
    }
    vec![BoxShadow {
        color: hex_alpha(th().shadow, alpha),
        offset: point(u(0.), u(y)),
        blur_radius: u(blur),
        spread_radius: u(0.),
        inset: false,
    }]
}


// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

enum Screen {
    /// The connected Lichess accounts (the welcome screen when there are none).
    Login,
    Home,
    Puzzles,
    Appearance,
    Games,
    Analyzing { title: String },
    Review,
    Play,
    /// Analysis board: opening explorer, tablebase, cloud eval, studies.
    Analysis,
    /// Lichess TV, live games, broadcasts, streamers.
    Watch,
    /// Players, following, messages, teams.
    Community,
    /// Arena and Swiss tournaments.
    Events,
    /// Lessons and drills: coordinates, board vision, mates, endgames, tactics.
    Learn,
    /// Your own mistakes, your openings, and statistics over your games.
    Training,
    /// Games against Stockfish on this Mac.
    Offline,
    /// Your games that reached a position.
    Found,
}

struct ReviewState {
    /// Where the game left your saved openings: the sentence, and the move to look at.
    openings: Option<(String, usize)>,
    /// Mistakes this review added to the training.
    added: usize,
    game: Game,
    /// The player whose games were listed: shown at the bottom of the board.
    user: String,
    review: GameReview,
    /// Position index currently shown (0 = start).
    cur: usize,
    /// When set, showing the engine's better line for the move into `cur`: number of line moves shown.
    line_step: Option<usize>,
    /// Another move is being tried instead of the one from the game.
    retry: Option<retry_view::Retry>,
    /// The moves that decided the game, for the summary.
    moments: Vec<usize>,
    flipped: bool,
    graph_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    moves_scroll: gpui::ScrollHandle,
    /// Position the move list was last scrolled to (so manual scrolling isn't fought).
    scrolled_to: Option<usize>,
}

pub struct ChessApp {
    /// Pending write of a new window size; replaced while the window is still changing.
    window_save: Option<gpui::Task<()>>,
    focus: FocusHandle,
    screen: Screen,
    cfg: storage::Config,
    /// The active account's games.
    games: Vec<Game>,
    games_loading: bool,
    games_error: Option<String>,
    /// Another player's games on the Games screen (None: the active account's).
    lookup: Option<accounts_view::Lookup>,
    lookup_text: String,
    lookup_gen: u64,
    /// Increases when another account becomes active, so answers for the old one are ignored.
    account_gen: u64,
    /// A note on the Accounts screen.
    account_notice: Option<String>,
    /// The active account's Lichess key, when signed in.
    token: Option<String>,
    /// Set while waiting for the browser sign-in; setting the flag cancels it.
    signing_in: Option<Arc<AtomicBool>>,
    play: play_view::PlayState,
    error: Option<String>,
    progress: Arc<AtomicUsize>,
    progress_total: usize,
    cancel: Arc<AtomicBool>,
    review: Option<ReviewState>,
    board: BoardUi,
    puzzles: puzzle_view::PuzzleUi,
    import: shell::ImportDraft,
    explore: explore_view::ExploreUi,
    watch: watch_view::WatchUi,
    social: social_view::SocialUi,
    events: events_view::EventsUi,
    learn: learn_view::LearnUi,
    desk: desk::Desk,
    batch: Option<desk::Batch>,
    auto: auto_view::AutoUi,
    training: training_view::TrainingUi,
    drills: drills_view::DrillsUi,
    library: crate::library::Library,
    found: Option<found_view::FoundUi>,
    /// A review to jump into once it is ready: the game and the half-move.
    open_at: Option<(String, usize)>,
    today: Option<today_view::Running>,
    scout: Option<scout_view::Scout>,
    scout_gen: u64,
    gaps: gaps_view::GapsUi,
    openings: openings_view::OpeningsUi,
    insights: insights_view::InsightsUi,
    /// Whether Stockfish is there, and its installation.
    setup: setup_view::SetupUi,
    /// A newer version of Patzer, and its installation.
    update: update_view::UpdateUi,
    offline: offline_view::OfflineUi,
    /// What the Lichess sign-in allows (None until checked or when signed out).
    scopes: Option<Vec<String>>,
}

impl ChessApp {
    fn remember_window_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // In full screen, keep the size the window returns to.
        let size = match window.window_bounds() {
            gpui::WindowBounds::Fullscreen(restore) => restore.size,
            _ => window.bounds().size,
        };
        let size = (f32::from(size.width), f32::from(size.height));
        if self.cfg.window == Some(size) {
            self.window_save = None;
            return;
        }
        self.window_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let _ = this.update(cx, |t, _| {
                t.cfg.window = Some(size);
                storage::save_config(&t.cfg);
            });
        }));
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_bounds(window, |t, window, cx| t.remember_window_size(window, cx)).detach();
        let mut cfg = storage::load_config();
        storage::migrate_sign_in(&mut cfg);
        let token = if cfg.is_connected(&cfg.lichess_username) { storage::load_token(&cfg.lichess_username) } else { None };
        let screen = if cfg.lichess_username.is_empty() { Screen::Login } else { Screen::Home };
        let lookup_text = Self::last_lookup(&cfg);
        let play = play_view::PlayState::new(cfg.play.clone());
        LIGHT_THEME.store(cfg.look.light_theme, Ordering::Relaxed);
        set_theme(&cfg.look.app_theme);
        shell::init_skins(&cfg.look);
        let board = BoardUi::new(&cfg.look);
        let training = training_view::TrainingUi::new();
        let mut app = ChessApp {
            window_save: None,
            focus,
            screen,
            cfg,
            games: Vec::new(),
            games_loading: false,
            games_error: None,
            lookup: None,
            lookup_text,
            lookup_gen: 0,
            account_gen: 0,
            account_notice: None,
            token,
            signing_in: None,
            play,
            error: None,
            progress: Arc::new(AtomicUsize::new(0)),
            progress_total: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            review: None,
            board,
            puzzles: puzzle_view::PuzzleUi::new(),
            import: shell::ImportDraft::default(),
            explore: explore_view::ExploreUi::new(),
            watch: watch_view::WatchUi::new(),
            social: social_view::SocialUi::new(),
            events: events_view::EventsUi::new(),
            learn: learn_view::LearnUi::new(),
            desk: desk::Desk::default(),
            batch: None,
            auto: auto_view::AutoUi::new(),
            drills: drills_view::DrillsUi::new(&training.deck),
            library: crate::library::Library::load(),
            found: None,
            open_at: None,
            today: None,
            scout: None,
            scout_gen: 0,
            gaps: Default::default(),
            training,
            openings: openings_view::OpeningsUi::new(),
            insights: insights_view::InsightsUi::new(),
            offline: offline_view::OfflineUi::new(),
            setup: setup_view::SetupUi::new(),
            update: Default::default(),
            scopes: None,
        };
        app.check_scopes(cx);
        // Listen for game starts and challenges from the start, so tournament pairings
        // and incoming challenges reach the app on any screen.
        if app.token.is_some() {
            app.ensure_play_running(cx);
        }
        app.setup_check(cx);
        app.update_begin(cx);
        app.load_games(cx);
        app.auto_begin(cx);
        app
    }

    /// True when signed in to Lichess with this permission (e.g. "msg:write").
    /// While the check is still running, assume yes.
    pub(super) fn has_scope(&self, scope: &str) -> bool {
        self.token.is_some() && self.scopes.as_ref().is_none_or(|s| s.iter().any(|x| x == scope))
    }

    /// Permissions of the current app that the Lichess sign-in lacks.
    pub(super) fn missing_scopes(&self) -> Vec<&'static str> {
        match (&self.token, &self.scopes) {
            (Some(_), Some(have)) => lichess::SCOPES.split(' ').filter(|s| !have.iter().any(|h| h == s)).collect(),
            _ => Vec::new(),
        }
    }

    /// A saved small setting of the newer screens.
    pub(super) fn pref(&self, key: &str) -> Option<&str> {
        self.cfg.prefs.get(key).map(String::as_str)
    }

    pub(super) fn set_pref(&mut self, key: &str, value: impl Into<String>) {
        self.cfg.prefs.insert(key.to_string(), value.into());
        storage::save_config(&self.cfg);
    }

    // ----- actions ---------------------------------------------------------

    /// Show a game's review, running Stockfish first unless it was reviewed before.
    /// `user` is the player whose side is shown at the bottom.
    fn review_game(&mut self, game: Game, user: String, cx: &mut Context<Self>) {
        let parsed = match review::parse_pgn(&game.pgn) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                return;
            }
        };
        if self.play.in_running_game() {
            self.error = Some("Finish your game first: Lichess forbids engine help while you play.".into());
            cx.notify();
            return;
        }
        self.error = None;
        let n = parsed.positions.len();
        let id = game.id();
        // This review replaces any that is still running.
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));

        if let Some(lines) = storage::load_analysis(&id, n) {
            self.show_review(game, user, review::build_review(parsed, &lines), cx);
            return;
        }

        let jobs: Vec<Job> = parsed
            .positions
            .iter()
            .map(|p| Job {
                fen: review::fen_of(p),
                white_to_move: p.turn() == Color::White,
                game_over: review::terminal_eval(p).is_some(),
            })
            .collect();
        self.progress = Arc::new(AtomicUsize::new(0));
        self.progress_total = n;
        self.screen = Screen::Analyzing {
            title: format!("{} vs {}", game.white.username, game.black.username),
        };
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        let (progress, cancel) = (self.progress.clone(), self.cancel.clone());
        let mine = cancel.clone();
        std::thread::spawn(move || {
            let _ = tx.send(engine::analyse_game(jobs, progress, cancel, false));
        });
        cx.spawn(async move |this, cx| {
            let result = loop {
                if let Ok(r) = rx.try_recv() {
                    break r;
                }
                cx.background_executor().timer(Duration::from_millis(100)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                if let Ok(lines) = &result {
                    storage::save_analysis(&id, lines);
                }
                // Replaced by a newer review, or the user has gone elsewhere: stay there.
                if !Arc::ptr_eq(&this.cancel, &mine) || !matches!(this.screen, Screen::Analyzing { .. }) {
                    return;
                }
                match result {
                    Ok(lines) => this.show_review(game, user, review::build_review(parsed, &lines), cx),
                    Err(e) => {
                        if e != "cancelled" {
                            this.error = Some(e);
                        }
                        this.screen = Screen::Games;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show_review(&mut self, game: Game, user: String, review: GameReview, cx: &mut Context<Self>) {
        let flipped = !game.user_is_white(&user);
        let added = self.learn_from(&game, &user, &review);
        let openings = self.openings_note(&game, &user, &review);
        self.auto_seen(&game.id);
        let moments = review.key_moments();
        self.board.reset();
        self.review = Some(ReviewState {
            retry: None,
            moments,
            openings,
            added,
            game,
            user,
            review,
            cur: 0,
            line_step: None,
            flipped,
            graph_bounds: Rc::new(Cell::new(None)),
            moves_scroll: gpui::ScrollHandle::new(),
            scrolled_to: None,
        });
        self.screen = Screen::Review;
        // Opened from the list of games that reached a position: go there.
        if let Some((id, ply)) = self.open_at.take() {
            if self.review.as_ref().is_some_and(|r| r.game.id == id) {
                self.goto(ply, cx);
            }
        }
        cx.notify();
    }

    fn goto(&mut self, pos: usize, cx: &mut Context<Self>) {
        self.retry_leave(cx);
        if let Some(r) = self.review.as_mut() {
            r.cur = pos.min(r.review.positions.len() - 1);
            r.line_step = None;
            cx.notify();
        }
    }

    fn step(&mut self, delta: i32, cx: &mut Context<Self>) {
        // The first step out of a try shows the game's move again.
        if self.retry_leave(cx) {
            return;
        }
        let Some(r) = self.review.as_mut() else { return };
        if let Some(k) = r.line_step {
            let len = r.review.moves[r.cur - 1].best_line.len();
            let nk = (k as i32 + delta).clamp(0, len as i32) as usize;
            r.line_step = if nk == 0 { None } else { Some(nk) };
        } else {
            let max = r.review.positions.len() as i32 - 1;
            r.cur = (r.cur as i32 + delta).clamp(0, max) as usize;
        }
        cx.notify();
    }

    fn toggle_best_line(&mut self, cx: &mut Context<Self>) {
        self.retry_leave(cx);
        let Some(r) = self.review.as_mut() else { return };
        if r.line_step.is_some() {
            r.line_step = None;
        } else if r.cur > 0 && !r.review.moves[r.cur - 1].best_line.is_empty() {
            r.line_step = Some(1);
        }
        cx.notify();
    }

    fn flip(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = self.review.as_mut() {
            r.flipped = !r.flipped;
        }
        cx.notify();
    }

    fn next_mistake(&mut self, cx: &mut Context<Self>) {
        self.retry_leave(cx);
        let both = self.review_both();
        let Some(r) = self.review.as_mut() else { return };
        // "My" mistakes, however the board is turned.
        let me = if r.game.user_is_white(&r.user) { Color::White } else { Color::Black };
        let start = r.cur; // moves[start] is the move into position start+1
        let found = r
            .review
            .moves
            .iter()
            .skip(start)
            .chain(r.review.moves.iter().take(start))
            .find(|m| (both || m.color == me) && m.class.is_error())
            .map(|m| m.ply + 1);
        if let Some(p) = found {
            r.cur = p;
            r.line_step = None;
        }
        cx.notify();
    }

    /// A game from a file between two other players: both sides are of interest.
    fn review_both(&self) -> bool {
        self.review.as_ref().is_some_and(|r| r.game.source == Source::File && !self.is_me(Source::File, &r.user))
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _w: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        if self.update_key(&ks.key, cx) {
            return;
        }
        if matches!(self.screen, Screen::Review) && self.retry_key(&ks.key, cx) {
            return;
        }
        match self.screen {
            Screen::Games => self.games_key(ks, cx),
            Screen::Play => self.play_key(ks, cx),
            Screen::Review => match ks.key.as_str() {
                "t" => self.retry_start(cx),
                "left" => self.step(-1, cx),
                "right" => self.step(1, cx),
                "up" | "home" => self.goto(0, cx),
                "down" | "end" => self.goto(usize::MAX, cx),
                "escape" => {
                    if let Some(r) = self.review.as_mut() {
                        r.line_step = None;
                    }
                    cx.notify();
                }
                "n" => self.next_mistake(cx),
                "b" => self.toggle_best_line(cx),
                "f" => self.flip(cx),
                _ => {}
            },
            Screen::Analyzing { .. } => {
                if ks.key == "escape" {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            }
            Screen::Appearance if self.import.naming => {
                if ks.key == "enter" || ks.key == "escape" {
                    self.import.naming = false;
                } else {
                    edit_name(&mut self.import.name, ks, cx);
                }
                cx.notify();
            }
            Screen::Puzzles if ks.key == "escape" => {
                self.board.reset();
                cx.notify();
            }
            Screen::Analysis => self.explore_key(ks, cx),
            Screen::Learn => self.learn_key(ks, cx),
            Screen::Training => self.training_key(ks, cx),
            Screen::Offline => self.offline_key(ks, cx),
            Screen::Watch => self.watch_key(ks, cx),
            Screen::Community => self.social_key(ks, cx),
            Screen::Events => self.events_key(ks, cx),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Small building blocks
// ---------------------------------------------------------------------------

/// Typing into a username field: letters, digits, "_" and "-"; Backspace; Cmd+V or Ctrl+V.
fn edit_text(text: &mut String, ks: &gpui::Keystroke, cx: &mut Context<ChessApp>) {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if os::shortcut(&ks.modifiers) && ks.key == "v" {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            text.extend(t.trim().chars().filter(|c| ok(*c)));
        }
    } else if ks.key == "backspace" {
        text.pop();
    } else if os::typing(&ks.modifiers) {
        if let Some(ch) = &ks.key_char {
            if ch.chars().all(ok) && text.len() < 30 {
                text.push_str(ch);
            }
        }
    }
}

/// Typing a free-form name (letters, digits, spaces and punctuation).
fn edit_name(text: &mut String, ks: &gpui::Keystroke, cx: &mut Context<ChessApp>) {
    let ok = |c: char| !c.is_control();
    if os::shortcut(&ks.modifiers) && ks.key == "v" {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            text.extend(t.trim().chars().filter(|c| ok(*c)).take(40));
        }
    } else if ks.key == "backspace" {
        text.pop();
    } else if os::typing(&ks.modifiers) {
        if let Some(ch) = &ks.key_char {
            if ch.chars().all(ok) && text.chars().count() < 40 {
                text.push_str(ch);
            }
        }
    }
}

/// A one-line text field. `active` shows the caret and the brass border.
fn text_field(text: &str, placeholder: &str, active: bool) -> gpui::Div {
    let content = if text.is_empty() {
        div().text_color(rgb(th().muted)).child(placeholder.to_string())
    } else {
        // A long entry shows its end, where the typing happens.
        div().flex().min_w_0().overflow_hidden().justify_end().whitespace_nowrap().text_color(rgb(th().text))
            .child(div().flex_shrink_0().child(text.to_string()))
    };
    div()
        .flex()
        .items_center()
        .h(u(46.))
        .px(u(16.))
        .rounded(rad(11.))
        .bg(rgb(th().surface))
        .border(bw())
        .border_color(rgb(if active { th().brass } else { th().line }))
        .text_size(u(16.))
        .cursor_text()
        .child(content)
        .children(active.then(|| div().w(u(2.)).h(u(20.)).ml(u(1.)).bg(rgb(th().brass))))
}

/// Small rounded choice button: `on` marks the selected option.
fn chip(id: impl Into<SharedString>, label: impl Into<SharedString>, on: bool) -> gpui::Stateful<gpui::Div> {
    let base = div()
        .id(gpui::ElementId::Name(id.into()))
        .flex()
        .items_center()
        .justify_center()
        .h(u(32.))
        .px(u(12.))
        .rounded(rad(8.))
        .text_size(u(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .border(bw())
        .child(label.into());
    if on {
        base.bg(hex_alpha(th().brass, 0.16)).border_color(rgb(th().brass)).text_color(rgb(th().brass_hi))
    } else {
        base.border_color(rgb(th().line)).text_color(rgb(th().text)).hover(|s| s.bg(rgb(th().raised)))
    }
}

fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    primary: bool,
) -> gpui::Stateful<gpui::Div> {
    let base = div()
        .id(gpui::ElementId::Name(id.into()))
        .flex()
        .items_center()
        .justify_center()
        .h(u(34.))
        .px(u(14.))
        .rounded(rad(9.))
        .text_size(u(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label.into());
    if primary {
        base.bg(rgb(th().brass)).text_color(rgb(th().accent_ink)).hover(|s| s.bg(rgb(th().brass_hi)))
    } else {
        base.border(bw())
            .border_color(rgb(th().line))
            .text_color(rgb(th().text))
            .hover(|s| s.bg(rgb(th().raised)))
    }
}

fn card() -> gpui::Div {
    div().rounded(rad(14.)).bg(rgb(th().surface)).border(bw()).border_color(rgb(th().line))
}

fn badge(class: Class, size_px: f32) -> gpui::Div {
    // Round, so a border or shadow added by the caller follows the circle.
    div()
        .flex_shrink_0()
        .size(u(size_px))
        .rounded(round_r())
        .child(img(badges::image(class, size_px)).size(u(size_px)))
}

/// Grade badge for the move list. Always `w` wide.
fn mark(class: Class, w: f32) -> gpui::Div {
    badge(class, w)
}

fn keycap(k: &'static str) -> gpui::Div {
    div()
        .px(u(6.))
        .h(u(20.))
        .min_w(u(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(rad(5.))
        .border(bw())
        .border_color(rgb(th().line))
        .bg(rgb(th().surface))
        .text_size(u(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(th().text))
        .child(k)
}

fn hint(k: &'static str, label: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(u(6.))
        .child(keycap(k))
        .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(label))
}

/// Top-left corner of a square on screen.
fn square_xy(sq: Square, flipped: bool, s: f32) -> (f32, f32) {
    let f = sq.file().to_u32() as f32;
    let r = sq.rank().to_u32() as f32;
    if flipped { ((7.0 - f) * s, r * s) } else { (f * s, (7.0 - r) * s) }
}

struct Arrow {
    from: Square,
    to: Square,
    color: Hsla,
}

fn eval_bar(eval: Eval, flipped: bool, height: f32) -> gpui::Div {
    let white = (eval.white_win_pct() / 100.0) as f32;
    let white_h = (height * white).clamp(4.0, height - 4.0);
    let fill_div = div().absolute().left_0().w(u(10.)).h(u(white_h)).bg(rgb(0xf3eee2));
    div()
        .relative()
        .w(u(10.))
        .h(u(height))
        .flex_shrink_0()
        .rounded(round_r())
        .overflow_hidden()
        .bg(rgb(0x070d18))
        .child(if flipped { fill_div.top_0() } else { fill_div.bottom_0() })
        .child(
            div().absolute().left_0().top(u(height / 2.0 - 1.0)).w(u(10.)).h(u(2.)).bg(rgb(th().brass)),
        )
}

fn avatar(name: &str, white: bool) -> gpui::Div {
    let initial = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    div()
        .size(u(30.))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(round_r())
        .bg(rgb(if white { 0xf3eee2 } else { 0x232a3d }))
        .border(bw())
        .border_color(rgb(if white { 0xf3eee2 } else { th().line }))
        .text_color(rgb(if white { 0x1b2233 } else { 0xf3eee2 }))
        .text_size(u(13.))
        .font_weight(FontWeight::BOLD)
        .child(initial)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

impl ChessApp {
    fn render_loading(&self, text: String, sub: Option<String>, pct: Option<f32>) -> gpui::Div {
        div().flex_1().flex().items_center().justify_center().child(
            div()
                .w(u(480.))
                .flex()
                .flex_col()
                .gap(u(14.))
                .when(crate::pixel_ui::has_mascot(), |d| {
                    d.child(img(pixel_ui::mascot(pixel_ui::Mood::Thinking, 96.)).size(u(96.)))
                })
                .child(
                    div()
                        .font_family(title_font())
                        .text_size(u(26.))
                        .line_height(u(32.))
                        .font_weight(FontWeight::BOLD)
                        .child(text),
                )
                .children(pct.map(|p| {
                    div().h(u(6.)).w_full().rounded(round_r()).bg(rgb(th().surface)).child(
                        div().h_full().w(gpui::relative(p.clamp(0.0, 1.0))).rounded(round_r()).bg(rgb(th().brass)),
                    )
                }))
                .children(sub.map(|s| div().text_color(rgb(th().muted)).text_size(u(14.)).child(s))),
        )
    }

    fn render_review(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let r = self.review.as_ref().expect("review state");
        let rv = &r.review;
        let cur = r.cur;
        let flipped = r.flipped;
        let mv = if cur > 0 { Some(&rv.moves[cur - 1]) } else { None };

        // ----- Board contents -----
        let trying = self.retry_view();
        let input = trying.is_some().then_some(BoardKind::Review);
        let (pos, highlights, badge_at, arrows, eval) = if let Some((p, marks, eval)) = trying {
            (p, marks, None, Vec::new(), eval)
        } else if let (Some(k), Some(m)) = (r.line_step, mv) {
            // Showing the engine's better line.
            let mut p = rv.positions[cur - 1].clone();
            let mut last = None;
            for lm in m.best_line.iter().take(k) {
                last = Some(*lm);
                p.play_unchecked(*lm);
            }
            let mut hl = Vec::new();
            let mut ar = Vec::new();
            if let Some(lm) = last {
                if let Some(f) = lm.from() {
                    hl.push((f, hex_alpha(th().brass, 0.45)));
                    hl.push((lm.to(), hex_alpha(th().brass, 0.55)));
                }
            }
            if let Some(next) = m.best_line.get(k) {
                if let Some(f) = next.from() {
                    ar.push(Arrow { from: f, to: next.to(), color: hex_alpha(0x4fb36a, 0.9) });
                }
            }
            (p, hl, None, ar, rv.evals[cur - 1])
        } else {
            let p = rv.positions[cur].clone();
            let mut hl = Vec::new();
            let mut ar = Vec::new();
            let mut bd = None;
            if let Some(m) = mv {
                if let Some(f) = m.from {
                    hl.push((f, hex_alpha(m.class.color(), 0.4)));
                }
                hl.push((m.to, hex_alpha(m.class.color(), 0.55)));
                bd = Some((m.to, m.class));
                let show_best =
                    !matches!(m.class, Class::Best | Class::Book | Class::Great | Class::Brilliant);
                if show_best {
                    if let Some((f, t)) = m.best_from_to {
                        ar.push(Arrow { from: f, to: t, color: hex_alpha(0x4fb36a, 0.92) });
                    }
                }
            }
            (p, hl, bd, ar, rv.evals[cur])
        };

        let board_px = 8.0 * sq;
        let user_white = r.game.user_is_white(&r.user);
        let both = self.review_both();
        let player_bar = |white: bool| {
            let p = if white { &r.game.white } else { &r.game.black };
            let acc = rv.accuracy[if white { 0 } else { 1 }];
            let is_user = white == user_white;
            div()
                .flex()
                .items_center()
                .gap(u(10.))
                .h(u(44.))
                .w(u(board_px))
                .child(avatar(&p.username, white))
                .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(p.username.clone()))
                .children((p.rating > 0).then(|| div().text_size(u(13.)).text_color(rgb(th().muted)).child(p.rating.to_string())))
                .children((is_user && p.username != crate::offline::ME && !both).then(|| {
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
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child("Accuracy"))
                .child(
                    div()
                        .font_family(title_font())
                        .text_size(u(19.))
                        .font_weight(FontWeight::BOLD)
                        .child(format!("{acc:.1}")),
                )
        };

        let nav = |id: &'static str, label: &'static str| {
            button(id, label, false).w(u(44.)).px_0().text_size(u(17.))
        };
        let board_col = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(div().pl(u(22.)).child(player_bar(flipped)))
            .child(
                div()
                    .flex()
                    .gap(u(12.))
                    .child(eval_bar(eval, flipped, board_px))
                    .child(self.board_el(BoardSpec { pos: &pos, flipped, s: sq, highlights, badge_at, arrows, input, coords: None, pieces: None }, cx)),
            )
            .child(div().pl(u(22.)).child(player_bar(!flipped)))
            .child(
                div()
                    .pl(u(22.))
                    .pt(u(4.))
                    .flex()
                    .gap(u(8.))
                    .child(nav("first", "«").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.goto(0, cx))))
                    .child(nav("prev", "‹").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.step(-1, cx))))
                    .child(nav("next", "›").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.step(1, cx))))
                    .child(nav("last", "»").on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.goto(usize::MAX, cx))))
                    .child(div().flex_1())
                    .child(button("play-on", "Play on from here", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.play_on_from_review(cx))))
                    .child(button("flip", "Flip board", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.flip(cx)))),
            );

        // The summary needs the room; the moves come with the first step.
        let summary = cur == 0 && !r.moments.is_empty();
        let side = div()
            .flex_1()
            .min_w(u(360.))
            .max_w(u(620.))
            .h(u(board_px + 44. * 2. + 38.))
            .flex()
            .flex_col()
            .gap(u(12.))
            .child(self.render_coach(cx))
            .child(self.render_graph(cx))
            .children((!summary).then(|| self.render_moves(cx)));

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

    fn render_summary(&self) -> gpui::Div {
        let r = self.review.as_ref().unwrap();
        let rv = &r.review;
        let col = |white: bool| {
            let acc = rv.accuracy[if white { 0 } else { 1 }];
            div()
                .w(u(96.))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .font_family(title_font())
                        .text_size(u(34.))
                        .line_height(u(38.))
                        .font_weight(FontWeight::BOLD)
                        .whitespace_nowrap()
                        .child(format!("{acc:.1}")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(6.))
                        .child(
                            div()
                                .size(u(10.))
                                .rounded(round_r())
                                .border(bw())
                                .border_color(rgb(th().muted))
                                .bg(rgb(if white { 0xf3eee2 } else { 0x232a3d })),
                        )
                        .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(if white {
                            "White"
                        } else {
                            "Black"
                        })),
                )
        };
        let mut grid = div().flex().flex_col().child(
            div()
                .flex()
                .items_center()
                .pb(u(10.))
                .child(col(true))
                .child(
                    div().flex_1().flex().justify_center().text_size(u(13.)).text_color(rgb(th().muted)).child("Accuracy"),
                )
                .child(col(false)),
        );
        for class in Class::ALL {
            let (w, b) = (rv.count(Color::White, class), rv.count(Color::Black, class));
            // Only what happened: the key moments need the room.
            if w + b == 0 {
                continue;
            }
            let num = |n: usize| {
                div()
                    .w(u(96.))
                    .flex()
                    .justify_center()
                    .text_size(u(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if n == 0 { rgb(th().faint) } else { rgb(th().text) })
                    .child(n.to_string())
            };
            grid = grid.child(
                div()
                    .flex()
                    .items_center()
                    .h(u(21.))
                    .border_t_1()
                    .border_color(rgb(th().line))
                    .child(num(w))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(u(8.))
                            .child(badge(class, 16.))
                            .child(
                                div()
                                    .w(u(92.))
                                    .whitespace_nowrap()
                                    .text_size(u(13.))
                                    .text_color(rgb(class.color()))
                                    .child(class.name()),
                            ),
                    )
                    .child(num(b)),
            );
        }
        grid
    }

    /// The moves that decided the game; a click shows one.
    fn render_moments(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let r = self.review.as_ref()?;
        if r.moments.is_empty() {
            return None;
        }
        let mut list = div()
            .flex()
            .flex_col()
            .pt(u(8.))
            .border_t_1()
            .border_color(rgb(th().line))
            .child(div().pb(u(2.)).text_size(u(13.)).text_color(rgb(th().muted)).child("Key moments"));
        for &ply in &r.moments {
            let m = &r.review.moves[ply];
            let no = format!("{}{} {}", ply / 2 + 1, if m.color == Color::White { "." } else { "..." }, m.san);
            list = list.child(
                div()
                    .id(("moment", ply))
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .h(u(28.))
                    .px(u(6.))
                    .rounded(rad(7.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(th().raised)))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.goto(ply + 1, cx)))
                    .child(badge(m.class, 18.))
                    .child(div().w(u(96.)).flex_shrink_0().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(no))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                        "{}: {}",
                        if m.color == Color::White { "White" } else { "Black" },
                        r.review.swing(ply)
                    )))
                    .child(div().text_size(u(14.)).text_color(rgb(th().brass)).child("›")),
            );
        }
        Some(list)
    }

    fn render_coach(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        if let Some(c) = self.render_retry(cx) {
            return c;
        }
        let r = self.review.as_ref().unwrap();
        if r.cur == 0 {
            let opening = r.review.opening.clone().unwrap_or_else(|| "Game summary".into());
            // The text scrolls when the window is low; the buttons stay.
            let text = div()
                .id("summary")
                .min_h_0()
                .overflow_y_scroll()
                .px(u(18.))
                .flex()
                .flex_col()
                .gap(u(10.))
                .child(
                    div()
                        .font_family(title_font())
                        .text_size(u(20.))
                        .line_height(u(26.))
                        .font_weight(FontWeight::BOLD)
                        .child(opening),
                )
                .child(self.render_summary())
                .children(self.render_moments(cx))
                .children(self.review_notes(cx));
            return card()
                .min_h_0()
                .py(u(18.))
                .flex()
                .flex_col()
                .gap(u(10.))
                .child(text)
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_wrap()
                        .gap(u(8.))
                        .px(u(18.))
                        .pt(u(4.))
                        .child(
                            button("start", "Start review", true)
                                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.step(1, cx))),
                        )
                        .child(
                            button("nextmistake0", if self.review_both() { "First mistake" } else { "My first mistake" }, false)
                                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.next_mistake(cx))),
                        )
                        // You were winning and did not win: play that position out.
                        .children(self.drills_won_in(&r.game.id).map(|w| {
                            let id = w.id.clone();
                            button("won-here", "Win it now", false)
                                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.won_start(&id, cx)))
                        })),
                );
        }
        let m = &r.review.moves[r.cur - 1];
        let in_line = r.line_step.is_some();
        let accent = if in_line { th().brass } else { m.class.color() };
        let move_no = format!(
            "{}{}",
            m.ply / 2 + 1,
            if m.color == Color::White { "." } else { "..." }
        );
        let eval_label = if in_line { r.review.evals[r.cur - 1].label() } else { m.eval_after.label() };
        let show_line_btn = !m.best_line.is_empty()
            && !matches!(m.class, Class::Best | Class::Book | Class::Brilliant | Class::Great);

        let head = div()
            .flex()
            .items_center()
            .gap(u(12.))
            .child(if in_line {
                div()
                    .size(u(38.))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded(round_r())
                    .bg(rgb(th().brass))
                    .text_color(rgb(th().accent_ink))
                    .text_size(u(18.))
                    .font_weight(FontWeight::BOLD)
                    .child("★")
            } else {
                badge(m.class, 38.)
            })
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_family(title_font())
                            .text_size(u(24.))
                            .line_height(u(28.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(accent))
                            .child(if in_line { "Better line".to_string() } else { m.class.name().to_string() }),
                    )
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(if in_line {
                        format!("instead of {move_no} {}", m.san)
                    } else if let Some(t) = m.think_ms {
                        format!("{move_no} {} · took {}", m.san, review::seconds(t))
                    } else {
                        format!("{move_no} {}", m.san)
                    })),
            )
            .child(div().flex_1())
            .when(crate::pixel_ui::has_mascot(), |d| {
                let mood = if in_line { pixel_ui::Mood::Thinking } else { pixel_ui::Mood::for_class(m.class) };
                d.child(img(pixel_ui::mascot(mood, 56.)).flex_shrink_0().size(u(56.)))
            })
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .px(u(10.))
                    .h(u(28.))
                    .flex()
                    .items_center()
                    .rounded(rad(8.))
                    .bg(rgb(th().raised))
                    .text_size(u(14.))
                    .font_weight(FontWeight::BOLD)
                    .child(eval_label),
            );

        let body = div()
            .font_family(prose_font())
            .text_size(u(16.))
            .line_height(u(24.))
            .child(if in_line {
                "Step through with the arrow keys to see how the game could have gone.".to_string()
            } else {
                m.comment.clone()
            });

        card()
            .flex_shrink_0()
            .border(u(2.))
            .border_color(rgb(accent))
            .flex()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .p(u(18.))
                    .flex()
                    .flex_col()
                    .gap(u(12.))
                    .child(head)
                    .children(in_line.then(|| {
                        // The engine line as readable moves, current one highlighted.
                        let k = r.line_step.unwrap_or(0);
                        let mut p = r.review.positions[r.cur - 1].clone();
                        let mut row = div().flex().flex_wrap().gap(u(4.));
                        for (j, lm) in m.best_line.iter().enumerate() {
                            let num = if p.turn() == Color::White {
                                format!("{}. ", p.fullmoves())
                            } else if j == 0 {
                                format!("{}... ", p.fullmoves())
                            } else {
                                String::new()
                            };
                            let san = shakmaty::san::SanPlus::from_move(p.clone(), *lm).to_string();
                            p.play_unchecked(*lm);
                            let active = j + 1 == k;
                            let chip = div()
                                .px(u(7.))
                                .h(u(26.))
                                .flex()
                                .items_center()
                                .rounded(rad(6.))
                                .text_size(u(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{num}{san}"));
                            row = row.child(if active {
                                chip.bg(rgb(th().brass)).text_color(rgb(th().accent_ink))
                            } else {
                                chip.bg(rgb(th().raised))
                            });
                        }
                        row
                    }))
                    .child(body)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(u(8.))
                            .children(show_line_btn.then(|| {
                                button(
                                    "bestline",
                                    if in_line { "Back to the game" } else { "Show the better line" },
                                    !in_line,
                                )
                                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.toggle_best_line(cx)))
                            }))
                            .children((!in_line && m.class.is_error() && show_line_btn).then(|| {
                                button("retry", "Try again", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.retry_start(cx)))
                            }))
                            .child(
                                button("nextmistake", "Next mistake", false)
                                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.next_mistake(cx))),
                            ),
                    ),
            )
    }

    fn render_graph(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let r = self.review.as_ref().unwrap();
        let wins: Vec<f32> =
            r.review.evals.iter().map(|e| (e.white_win_pct() / 100.0) as f32).collect();
        let marks: Vec<(usize, u32)> = r
            .review
            .moves
            .iter()
            .filter(|m| {
                matches!(m.class, Class::Blunder | Class::Mistake | Class::Miss | Class::Brilliant | Class::Great)
            })
            .map(|m| (m.ply + 1, m.class.color()))
            .collect();
        let cur = r.cur;
        let flipped = r.flipped;
        let current = cur.checked_sub(1).and_then(|i| r.review.moves.get(i)).map(|m| {
            let dots = if m.color == Color::White { "." } else { "..." };
            (format!("{}{dots} {} {}", m.ply / 2 + 1, m.san, m.class.name().to_lowercase()), m.class.color())
        });
        let bounds_cell = r.graph_bounds.clone();
        let bounds_for_click = r.graph_bounds.clone();
        let n = wins.len();
        // White's side of the graph is tan, Black's is dark; dark themes need deeper tones.
        let [r8, g8, b8] = [16, 8, 0].map(|s| (th().surface >> s) & 0xff);
        let light = r8 + g8 + b8 > 384;
        let (white_area, black_area) = if light { (0xe9d9b5, 0x2a3040) } else { (0xcdb98a, 0x070a12) };
        let label = |t: &'static str| div().absolute().left(u(10.)).text_size(u(10.)).text_color(rgb(th().muted)).child(t);
        let (top, bottom) = if flipped { ("Black better", "White better") } else { ("White better", "Black better") };
        let graph = div()
            .id("graph")
            .relative()
            .h(u(104.))
            .rounded(rad(14.))
            .bg(rgb(th().surface))
            .overflow_hidden()
            .border(bw())
            .border_color(rgb(th().line))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |t, ev: &MouseDownEvent, _, cx| {
                    if let Some(b) = bounds_for_click.get() {
                        let x: f32 = (ev.position.x - b.origin.x).into();
                        let w: f32 = b.size.width.into();
                        let idx = ((x / w) * (n.saturating_sub(1)) as f32).round().max(0.0) as usize;
                        t.goto(idx, cx);
                    }
                }),
            )
            .child(
                canvas(
                    move |bounds, _, _| bounds_cell.set(Some(bounds)),
                    move |bounds, _, window, _| {
                        let o = bounds.origin;
                        let w: f32 = bounds.size.width.into();
                        let h: f32 = bounds.size.height.into();
                        let mid = h / 2.0;
                        let step = if n > 1 { w / (n - 1) as f32 } else { w };
                        let y_of = |v: f32| if flipped { v * h } else { h - v * h };
                        let at = |x: f32, y: f32| point(o.x + px(x), o.y + px(y));
                        // The curve with a point added wherever it crosses the midline,
                        // so each half can be filled on its own.
                        let mut curve: Vec<(f32, f32)> = Vec::new();
                        for (i, v) in wins.iter().enumerate() {
                            let (x, y) = (i as f32 * step, y_of(*v));
                            if let Some(&(px0, py0)) = curve.last() {
                                if (py0 - mid) * (y - mid) < 0.0 {
                                    curve.push((px0 + (x - px0) * (mid - py0) / (y - py0), mid));
                                }
                            }
                            curve.push((x, y));
                        }
                        let (top_col, bottom_col) =
                            if flipped { (black_area, white_area) } else { (white_area, black_area) };
                        for (above, col) in [(true, top_col), (false, bottom_col)] {
                            let mut b = PathBuilder::fill();
                            b.move_to(at(0.0, mid));
                            for &(x, y) in &curve {
                                b.line_to(at(x, if above { y.min(mid) } else { y.max(mid) }));
                            }
                            b.line_to(at(w, mid));
                            b.close();
                            if let Ok(p) = b.build() {
                                window.paint_path(p, rgb(col));
                            }
                        }
                        // Dashed midline.
                        let mut x = 0.0;
                        while x < w {
                            window.paint_quad(fill(Bounds::new(at(x, mid), size(px(3.), px(1.))), rgb(th().faint)));
                            x += 7.0;
                        }
                        let mut line = PathBuilder::stroke(px(2.5));
                        for (i, &(x, y)) in curve.iter().enumerate() {
                            let p = at(x, y.clamp(2.0, h - 2.0));
                            if i == 0 { line.move_to(p) } else { line.line_to(p) }
                        }
                        if let Ok(p) = line.build() {
                            window.paint_path(p, rgb(th().brass));
                        }
                        // A dot kept fully inside the graph, with a ring around it.
                        let mut dot = |x: f32, y: f32, radius: f32, ring: u32, core: u32| {
                            let (x, y) = (x.clamp(9.0, w - 9.0), y.clamp(9.0, h - 9.0));
                            for (rad, col) in [(radius, ring), (radius - 2.5, core)] {
                                window.paint_quad(
                                    fill(Bounds::new(at(x - rad, y - rad), size(px(2.0 * rad), px(2.0 * rad))), rgb(col))
                                        .corner_radii(px(rad)),
                                );
                            }
                        };
                        for (i, c) in &marks {
                            dot(*i as f32 * step, y_of(wins[*i]), 6.5, 0xffffff, *c);
                        }
                        // Current move: a line with a hollow dot on the curve.
                        let cx_ = (cur as f32 * step).clamp(3.0, w - 3.0);
                        window.paint_quad(fill(Bounds::new(at(cx_ - 1.0, 0.0), size(px(2.), px(h))), rgb(th().brass)));
                        if let Some(v) = wins.get(cur) {
                            let (x, y) = (cx_.clamp(9.0, w - 9.0), y_of(*v).clamp(9.0, h - 9.0));
                            for (rad, col) in [(6.5, th().brass), (3.5, th().surface)] {
                                window.paint_quad(
                                    fill(Bounds::new(at(x - rad, y - rad), size(px(2.0 * rad), px(2.0 * rad))), rgb(col))
                                        .corner_radii(px(rad)),
                                );
                            }
                        }
                    },
                )
                .size_full(),
            )
            // Labels sit on the filled side, so give them a chip to stay readable.
            .child(label(top).top(u(6.)).px(u(4.)).rounded(rad(4.)).bg(hex_alpha(th().surface, 0.85)))
            .child(label(bottom).bottom(u(6.)).px(u(4.)).rounded(rad(4.)).bg(hex_alpha(th().surface, 0.85)));
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(u(4.))
            .child(graph)
            .children(self.render_time_strip(cx))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .px(u(4.))
                    .text_size(u(11.))
                    .text_color(rgb(th().muted))
                    .child("1")
                    .child(match current {
                        Some((t, c)) => div().font_weight(FontWeight::SEMIBOLD).text_color(rgb(c)).child(t),
                        None => div().child(format!("{}", n.saturating_sub(1).div_ceil(2))),
                    }),
            )
    }

    fn render_moves(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let r = self.review.as_mut().unwrap();
        let cur = r.cur;
        let row_now = cur.saturating_sub(1) / 2;
        if r.scrolled_to != Some(cur) {
            r.moves_scroll.scroll_to_item(row_now);
            r.scrolled_to = Some(cur);
        }
        let mut list = div()
            .id("moves")
            .track_scroll(&r.moves_scroll)
            .flex_1()
            .min_h(u(60.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(u(6.));
        for (row, pair) in r.review.moves.chunks(2).enumerate() {
            let mut line = div().flex().flex_shrink_0().items_center().h(u(32.)).gap(u(4.)).child(
                div()
                    .w(u(38.))
                    .pl(u(8.))
                    .text_color(rgb(th().faint))
                    .text_size(u(13.))
                    .child(format!("{}", row + 1)),
            );
            for m in pair {
                let target = m.ply + 1;
                let active = target == cur;
                let cell = div()
                    .id(("mv", m.ply))
                    .flex_1()
                    .h(u(28.))
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .px(u(8.))
                    .rounded(rad(7.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.goto(target, cx)))
                    .child(mark(m.class, 18.))
                    .child(
                        div()
                            .text_size(u(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if m.class.is_error() || m.class.is_notable() {
                                rgb(m.class.color())
                            } else {
                                rgb(th().text)
                            })
                            .child(m.san.clone()),
                    );
                line = line.child(if active {
                    cell.bg(rgb(th().raised)).border(bw()).border_color(rgb(th().brass))
                } else {
                    cell.border(bw()).border_color(rgb(th().surface)).hover(|s| s.bg(rgb(th().raised)))
                });
            }
            if pair.len() == 1 {
                line = line.child(div().flex_1());
            }
            list = list.child(line);
        }
        card().flex_1().min_h(u(60.)).flex().flex_col().overflow_hidden().child(list)
    }

    /// The strip under the traffic lights: drags the window and holds navigation.
    fn render_titlebar(&mut self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let drag = || {
            window_handle(div().flex_1().h_full())
        };
        // Real pixels: the macOS window buttons it sits beside never scale.
        let bar = div().h(px(TITLEBAR_H)).flex_shrink_0().flex().items_center().gap(u(14.)).pl(u(24.)).pr(u(20.));
        let style = self.has_board().then(|| self.style_button(cx));
        let bar = match (&self.screen, self.review.as_ref()) {
            (Screen::Review, Some(r)) => {
                let title = format!("{} vs {}", r.game.white.username, r.game.black.username);
                let opening = r.review.opening.clone().unwrap_or_default();
                bar.child(button("back", "‹  Games", false).h(u(30.)).on_click(cx.listener(
                    |t, _: &ClickEvent, _, cx| {
                        t.screen = Screen::Games;
                        cx.notify()
                    },
                )))
                .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().min_w_0().truncate().text_color(rgb(th().muted)).text_size(u(13.)).child(opening))
                .child(drag())
                .child(button("to-analysis", "Analysis board", false).h(u(30.)).on_click(cx.listener(
                    |t, _: &ClickEvent, _, cx| t.explore_from_review(cx),
                )))
                .child(button("to-found", "In your games", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    if let Some(r) = t.review.as_ref() {
                        let (pos, flipped) = (r.review.positions[r.cur].clone(), r.flipped);
                        t.found_open(pos, flipped, cx)
                    }
                })))
                .child(
                    // One row high: hints that don't fit wrap out of sight.
                    div()
                        .flex()
                        .flex_wrap()
                        .min_w_0()
                        .h(u(22.))
                        .overflow_hidden()
                        .gap(u(14.))
                        .child(div().flex().items_center().gap(u(4.)).child(keycap("←")).child(hint("→", "Step")))
                        .child(hint("N", "Next mistake"))
                        .child(hint("T", "Try again"))
                        .child(hint("B", "Better line"))
                        .child(hint("F", "Flip")),
                )
            }
            (Screen::Play, _) => {
                let in_game = self.play.in_running_game();
                let bar = if in_game {
                    bar
                } else {
                    bar.child(button("back", "‹  Games", false).h(u(30.)).on_click(cx.listener(
                        |t, _: &ClickEvent, _, cx| t.leave_play(cx),
                    )))
                };
                bar.child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(if in_game {
                    format!("Live game on Lichess as {}", self.cfg.lichess_username)
                } else {
                    format!("Play on Lichess as {}", self.cfg.lichess_username)
                }))
                .child(drag())
            }
            (Screen::Analysis, _) => bar.child(drag()).child(button("to-found", "In your games", false).h(u(30.)).on_click(cx.listener(
                |t, _: &ClickEvent, _, cx| {
                    let (pos, flipped) = t.explore_here();
                    t.found_open(pos, flipped, cx)
                },
            ))),
            _ => bar.child(drag()),
        };
        bar.children(style).children(window_buttons(window))
    }
}

impl Render for ChessApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let (real_w, real_h): (f32, f32) = (vp.width.into(), vp.height.into());
        // Scale the whole interface with the window, keeping the design's proportions.
        let k = (real_w / DESIGN_W).min(real_h / DESIGN_H).clamp(0.7, 2.5);
        UI_SCALE.store(k.to_bits(), Ordering::Relaxed);
        badges::set_scale(window.scale_factor() * k);
        // The window size in design pixels: the layout below works in these.
        // The title bar keeps its real height, so only the rest of the window scales.
        let (vw, vh) = (real_w / k, (real_h - TITLEBAR_H) / k + TITLEBAR_H - self.setup.bar_h() - self.update_bar_h() - self.today_bar_h());
        // Board square size that fits the window.
        let by_h = (vh - TITLEBAR_H - 44.0 * 2.0 - 38.0 - 28.0) / 8.0;
        let by_w = (vw - shell::SIDEBAR_W - 48.0 - 22.0 - 28.0 - 380.0) / 8.0;
        let sq = by_h.min(by_w).clamp(40.0, 104.0).floor();

        let titlebar = self.render_titlebar(window, cx);
        let setup = self.render_setup(cx);
        let update = self.render_update_bar(cx);
        let today = self.render_today_bar(cx);
        let body = match &self.screen {
            Screen::Login => self.render_login(cx),
            Screen::Home => self.render_home(cx),
            Screen::Puzzles => self.render_puzzles(sq, cx),
            Screen::Appearance => self.render_appearance(cx),
            Screen::Games => self.render_games(cx),
            Screen::Analyzing { title } => {
                let done = self.progress.load(Ordering::Relaxed);
                let total = self.progress_total.max(1);
                self.render_loading(
                    format!("Reviewing {title}"),
                    Some(format!(
                        "Stockfish has checked {} of {} positions. Press Esc to cancel.",
                        done.min(total),
                        total
                    )),
                    Some(done as f32 / total as f32),
                )
            }
            Screen::Review => self.render_review(sq, cx),
            Screen::Play => self.render_play(sq, cx),
            Screen::Analysis => self.render_explore(sq, cx),
            Screen::Watch => self.render_watch(sq, cx),
            Screen::Community => self.render_social(sq, cx),
            Screen::Events => self.render_events(sq, cx),
            Screen::Learn => self.render_learn(sq, cx),
            Screen::Training => self.render_training(sq, cx),
            Screen::Offline => self.render_offline(sq, cx),
            Screen::Found => self.render_found(cx),
        };
        let sidebar = self.render_sidebar(cx);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|t, _: &crate::CheckForUpdates, _, cx| t.update_open(cx)))
            // Dragged pieces follow the pointer anywhere in the window.
            .on_mouse_move(cx.listener(|t, ev: &gpui::MouseMoveEvent, _, cx| t.board_mouse_move(ev, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|t, ev: &gpui::MouseUpEvent, _, cx| t.board_mouse_up(ev, cx)))
            .on_drop(cx.listener(|t, paths: &gpui::ExternalPaths, _, cx| t.open_pgn(paths.paths().to_vec(), cx)))
            .on_mouse_up(MouseButton::Right, cx.listener(|t, ev: &gpui::MouseUpEvent, _, cx| t.board_right_up(ev, cx)))
            .size_full()
            .flex()
            .bg(rgb(th().bg))
            .text_color(rgb(th().text))
            .font_family(body_font())
            .text_size(u(14.))
            .child(sidebar)
            .relative()
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().child(titlebar).children(setup).children(update).children(today).child(body))
            .children(resize_edges(window))
            .children((self.board.picker && self.has_board()).then(|| self.render_style_picker(cx)))
            .children(self.render_update_panel(cx))
    }
}

/// Makes `strip` move the window. On Windows it acts as a real title bar: double click, snapping, menu.
fn window_handle(strip: gpui::Div) -> gpui::Div {
    if cfg!(windows) {
        strip.window_control_area(gpui::WindowControlArea::Drag)
    } else {
        strip.on_mouse_down(MouseButton::Left, |ev, window, _| {
            if cfg!(target_os = "linux") && ev.click_count == 2 {
                window.zoom_window()
            } else {
                window.start_window_move()
            }
        })
    }
}

/// The app draws the window frame itself: on Linux, unless the desktop insists on its own.
fn own_frame(window: &Window) -> bool {
    cfg!(target_os = "linux") && matches!(window.window_decorations(), gpui::Decorations::Client { .. })
}

/// Thin strips along the edges of the window that resize it. Only where the app draws the frame.
fn resize_edges(window: &Window) -> Vec<gpui::Div> {
    use gpui::ResizeEdge as E;
    if !own_frame(window) || window.is_maximized() || window.is_fullscreen() {
        return Vec::new();
    }
    let (thin, corner) = (px(5.), px(12.));
    let strip = || div().absolute();
    let edges = [
        (strip().top_0().left_0().right_0().h(thin).cursor_ns_resize(), E::Top),
        (strip().bottom_0().left_0().right_0().h(thin).cursor_ns_resize(), E::Bottom),
        (strip().left_0().top_0().bottom_0().w(thin).cursor_ew_resize(), E::Left),
        (strip().right_0().top_0().bottom_0().w(thin).cursor_ew_resize(), E::Right),
        // Last, so the corners win over the sides.
        (strip().top_0().left_0().size(corner).cursor_nwse_resize(), E::TopLeft),
        (strip().top_0().right_0().size(corner).cursor_nesw_resize(), E::TopRight),
        (strip().bottom_0().left_0().size(corner).cursor_nesw_resize(), E::BottomLeft),
        (strip().bottom_0().right_0().size(corner).cursor_nwse_resize(), E::BottomRight),
    ];
    edges
        .into_iter()
        .map(|(d, edge)| {
            d.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge)
            })
        })
        .collect()
}

/// Minimise, maximise and close. macOS draws its own window buttons.
fn window_buttons(window: &Window) -> Option<gpui::Div> {
    use gpui::WindowControlArea as Area;
    if !cfg!(windows) && !own_frame(window) {
        return None;
    }
    // Windows has a font for these. Elsewhere, plain characters that every font has.
    let [min, max, close] = if cfg!(windows) { ["\u{e921}", "\u{e922}", "\u{e8bb}"] } else { ["\u{2013}", "+", "\u{d7}"] };
    let key = |id: &'static str, glyph: &'static str, area: Area| {
        let close = area == Area::Close;
        div()
            .id(id)
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .map(|d| if cfg!(windows) { d.font_family("Segoe MDL2 Assets").text_size(px(10.)) } else { d.text_size(px(18.)) })
            .hover(move |s| if close { s.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff)) } else { s.bg(rgb(th().line)) })
            // Windows handles the clicks itself.
            .window_control_area(area)
            .when(!cfg!(windows), |d| {
                d.on_click(move |_, window, _| match area {
                    Area::Min => window.minimize_window(),
                    Area::Max => window.zoom_window(),
                    _ => window.remove_window(),
                })
            })
            .child(glyph)
    };
    Some(
        div()
            .h_full()
            .flex()
            .flex_shrink_0()
            // The buttons reach the window's edge.
            .mr(-u(20.))
            .child(key("win-min", min, Area::Min))
            .child(key("win-max", max, Area::Max))
            .child(key("win-close", close, Area::Close)),
    )
}

/// The window to open: the size it was last left at, else one in proportion to the screen.
/// Neither is ever larger than the screen.
fn window_size(saved: Option<(f32, f32)>, screen: Option<(f32, f32)>) -> (f32, f32) {
    let (sw, sh) = screen.unwrap_or((DESIGN_W, DESIGN_H));
    let (w, h) = saved.unwrap_or_else(|| {
        let h = (sh * 0.78).min(sw * 0.92 * DESIGN_H / DESIGN_W);
        (h * DESIGN_W / DESIGN_H, h)
    });
    (w.min(sw).round(), h.min(sh).round())
}

pub fn open_main_window(cx: &mut App) {
    load_fonts(cx);
    crate::skins::set_svg_renderer(cx.svg_renderer());
    let screen = cx.primary_display().map(|d| d.bounds().size).map(|s| (f32::from(s.width), f32::from(s.height)));
    let (w, h) = window_size(storage::load_config().window, screen);
    let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
    cx.open_window(
        gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(980.), px(640.))),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Patzer".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(20.), px(18.))),
            }),
            // Linux: the title bar is the app's own, and the id connects the window to its icon.
            window_decorations: Some(gpui::WindowDecorations::Client),
            app_id: Some("patzer".into()),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| ChessApp::new(window, cx)),
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn the_window_scales_with_the_screen_and_remembers_its_size() {
        // Ultrawide: a good three quarters of the height, in the design's shape.
        assert_eq!(window_size(None, Some((3440.0, 1440.0))), (1697.0, 1123.0));
        // Laptop.
        assert_eq!(window_size(None, Some((1440.0, 900.0))), (1061.0, 702.0));
        // Narrow screen: the width is the limit.
        let (w, h) = window_size(None, Some((1000.0, 1600.0)));
        assert!(w <= 920.0 && h < 1600.0 * 0.78);
        // A saved size wins, but shrinks to a smaller screen.
        assert_eq!(window_size(Some((2000.0, 1200.0)), Some((3440.0, 1440.0))), (2000.0, 1200.0));
        assert_eq!(window_size(Some((2000.0, 1200.0)), Some((1440.0, 900.0))), (1440.0, 900.0));
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn every_theme_has_its_board_and_unknown_ids_fall_back() {
        let skins: Vec<String> = crate::skins::all().iter().map(|s| s.id.clone()).collect();
        for t in THEMES.iter() {
            assert!(skins.contains(&t.skin.to_string()), "{} needs board {}", t.id, t.skin);
            assert_ne!(t.dark.bg, t.light.bg, "{} needs distinct night and day colours", t.id);
        }
        set_theme("nope");
        assert_eq!(theme().id, "classic");
        set_theme("swiss");
        assert_eq!(theme().id, "swiss");
        set_theme("classic");
    }
}
