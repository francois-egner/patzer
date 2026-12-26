//! Board and piece skins: eight built-in sets, plus sets imported from image files.
//!
//! Boards and pieces are drawn as SVG and rasterised by GPUI at the exact on-screen
//! pixel size, so vector skins stay sharp and pixel skins keep hard edges.

use crate::art;
use gpui::{Hsla, Image, ImageFormat, ImageSource, RenderImage, SvgRenderer, rgba};
use shakmaty::{Color, Role};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// Gradients and patterns shared by the vector skins.
const DEFS: &str = include_str!("../assets/skins/defs.svg");
/// 32 x 32 pixel sprites, keyed "wk", "bq", ...: o outline, h highlight, f base, s shade, a accent.
const SPRITES: &str = include_str!("../assets/skins/pixel-sprites.json");
/// Pixel Arcade's own 32 x 32 set, cut from mockups/pixel-sheets/pieces.jpg (same letters).
const ARCADE_SPRITES: &str = include_str!("../assets/skins/arcade-sprites.json");
const ARCADE_LIGHT: &[u8] = include_bytes!("../assets/skins/arcade-light.png");
const ARCADE_DARK: &[u8] = include_bytes!("../assets/skins/arcade-dark.png");

// ---------------------------------------------------------------------------
// Piece shapes, drawn in a 100 x 100 box. `{d}` is the detail colour.
// ---------------------------------------------------------------------------

struct Shapes {
    base: &'static str,
    /// Pawn, knight, bishop, rook, queen, king.
    roles: [&'static str; 6],
}

const CLASSIC: Shapes = Shapes {
    base: r#"<rect x="22" y="79" width="56" height="11" rx="4"/>"#,
    roles: [
        r#"<path d="M41 50 Q45 66 30 79 H70 Q55 66 59 50 Z"/><ellipse cx="50" cy="49" rx="17" ry="5"/><circle cx="50" cy="31" r="14"/>"#,
        r#"<path d="M33 79 C33 63 47 57 44 45 L33 52 L23 45 L34 27 L37 11 L48 20 C68 22 76 46 71 79 Z"/><circle cx="41" cy="31" r="3" fill="{d}" stroke="none"/><path d="M55 28 C62 36 65 48 64 60" fill="none" stroke="{d}" stroke-width="3"/>"#,
        r#"<path d="M42 56 Q45 68 30 79 H70 Q55 68 58 56 Z"/><ellipse cx="50" cy="54" rx="16" ry="5"/><path d="M50 14 C66 28 68 42 59 52 H41 C32 42 34 28 50 14 Z"/><circle cx="50" cy="11" r="4.5"/><path d="M55 25 L46 38" fill="none" stroke="{d}" stroke-width="3.5"/>"#,
        r#"<path d="M35 38 H65 L69 79 H31 Z"/><path d="M27 16 H38 V24 H45 V16 H55 V24 H62 V16 H73 V38 H27 Z"/>"#,
        r#"<path d="M35 62 H65 L70 79 H30 Z"/><path d="M22 30 L34 61 H66 L78 30 L63 47 L50 22 L37 47 Z"/><circle cx="22" cy="27" r="5"/><circle cx="50" cy="18" r="5"/><circle cx="78" cy="27" r="5"/>"#,
        r#"<path d="M36 62 H64 L70 79 H30 Z"/><path d="M47 7 H53 V13 H59 V19 H53 V28 H47 V19 H41 V13 H47 Z"/><path d="M28 36 Q50 22 72 36 L65 61 H35 Z"/><path d="M50 34 V55" fill="none" stroke="{d}" stroke-width="3"/>"#,
    ],
};

const TURNED: Shapes = Shapes {
    base: r#"<rect x="30" y="73" width="40" height="7" rx="3.5"/><path d="M23 91 Q23 80 34 80 H66 Q77 80 77 91 Z"/>"#,
    roles: [
        r#"<path d="M41 46 Q44 63 34 73 H66 Q56 63 59 46 Z"/><ellipse cx="50" cy="45" rx="13" ry="4"/><circle cx="50" cy="29" r="12"/>"#,
        r#"<path d="M36 73 C34 62 44 56 43 48 C37 51 31 55 27 51 C23 47 26 41 32 37 C38 31 40 21 46 13 L51 20 C65 20 75 36 72 56 L68 73 Z"/><circle cx="41" cy="31" r="2.6" fill="{d}" stroke="none"/><path d="M53 24 C63 30 67 42 66 56" fill="none" stroke="{d}" stroke-width="2.5"/>"#,
        r#"<path d="M43 54 Q45 65 35 73 H65 Q55 65 57 54 Z"/><ellipse cx="50" cy="53" rx="14" ry="4"/><path d="M50 15 C63 25 66 38 58 50 H42 C34 38 37 25 50 15 Z"/><circle cx="50" cy="11" r="4"/><path d="M54 26 L47 37" fill="none" stroke="{d}" stroke-width="3"/>"#,
        r#"<path d="M36 34 H64 L61 73 H39 Z"/><path d="M31 14 H40 V20 H46 V14 H54 V20 H60 V14 H69 V30 Q69 34 64 34 H36 Q31 34 31 30 Z"/><path d="M41 52 H59" fill="none" stroke="{d}" stroke-width="2.5"/>"#,
        r#"<path d="M39 50 Q44 63 34 73 H66 Q56 63 61 50 Z"/><ellipse cx="50" cy="49" rx="15" ry="4"/><path d="M29 24 L37 48 H63 L71 24 L60 36 L50 18 L40 36 Z"/><circle cx="29" cy="22" r="4"/><circle cx="50" cy="15" r="4"/><circle cx="71" cy="22" r="4"/>"#,
        r#"<path d="M39 52 Q44 63 34 73 H66 Q56 63 61 52 Z"/><ellipse cx="50" cy="51" rx="15" ry="4"/><path d="M33 30 Q50 21 67 30 L61 49 H39 Z"/><path d="M47 5 H53 V10 H58 V16 H53 V24 H47 V16 H42 V10 H47 Z"/>"#,
    ],
};

// Flat shapes; a red, yellow or blue mark tells the types apart.
const BAUHAUS: Shapes = Shapes {
    base: r#"<rect x="22" y="80" width="56" height="8"/>"#,
    roles: [
        r#"<circle cx="50" cy="48" r="17"/>"#,
        r##"<path d="M27 76 V24 A52 52 0 0 1 79 76 Z"/><circle cx="42" cy="44" r="7" fill="#2d5fa8" stroke="none"/>"##,
        r##"<path d="M50 14 L76 76 H24 Z"/><circle cx="50" cy="56" r="7" fill="#d8432c" stroke="none"/>"##,
        r##"<rect x="30" y="24" width="40" height="52"/><rect x="30" y="38" width="40" height="9" fill="#e8b628"/>"##,
        r##"<path d="M29 76 L50 36 L71 76 Z"/><circle cx="50" cy="25" r="13"/><circle cx="50" cy="25" r="5.5" fill="#d8432c" stroke="none"/>"##,
        r##"<rect x="32" y="36" width="36" height="40"/><path d="M44 6 H56 V14 H64 V26 H56 V34 H44 V26 H36 V14 H44 Z"/><rect x="44" y="50" width="12" height="12" fill="#e8b628" stroke="none"/>"##,
    ],
};

fn role_index(role: Role) -> usize {
    match role {
        Role::Pawn => 0,
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::King => 5,
    }
}

fn role_char(role: Role) -> char {
    role.char()
}

pub const ROLES: [Role; 6] = [Role::King, Role::Queen, Role::Rook, Role::Bishop, Role::Knight, Role::Pawn];

// ---------------------------------------------------------------------------
// Skins
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum Fill {
    Color(&'static str),
    Pattern(&'static str),
    /// An image as a data URL, drawn on every square of that colour.
    Image { url: String, sharp: bool },
    /// A painted square texture from `art`.
    Art(String),
}

/// How legal-move targets are marked.
#[derive(Clone, Copy, PartialEq)]
pub enum Dot {
    Fill(u32, f32),
    /// Pen circles (Ink and Paper).
    Ring(u32),
    /// Square pixels (pixel skins).
    Square(u32),
}

/// Palette slots of a pixel piece: outline, highlight, base, shade, accent.
type Pal = [&'static str; 5];

#[derive(Clone)]
enum Art {
    Vector {
        set: &'static Shapes,
        /// Fill, stroke and detail colour.
        white: [&'static str; 3],
        black: [&'static str; 3],
        width: f32,
    },
    Ink,
    /// `arcade` picks Pixel Arcade's own sprites instead of the shared pixel set.
    Pixel { white: Pal, black: Pal, arcade: bool },
    /// Imported pictures as data URLs, keyed like "wk". Missing ones use Night Hall pieces.
    Images { files: HashMap<String, String>, sharp: bool },
    /// Painted pieces of the skin with this id, from `art`.
    Painted(String),
}

#[derive(Clone)]
pub struct Skin {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub desc: String,
    light: Fill,
    dark: Fill,
    /// One picture for the whole board, as a data URL.
    board_image: Option<(String, bool)>,
    pub coord_light: u32,
    pub coord_dark: u32,
    pub frame: Option<u32>,
    pub last: (u32, f32),
    pub sel: (u32, f32),
    pub dot: Dot,
    pub pixel: bool,
    art: Art,
    /// Folder of an imported skin.
    pub folder: Option<PathBuf>,
}

fn hsla(c: (u32, f32)) -> Hsla {
    let a8 = (c.1.clamp(0.0, 1.0) * 255.0) as u32;
    rgba((c.0 << 8) | a8).into()
}

impl Skin {
    pub fn last_color(&self) -> Hsla {
        hsla(self.last)
    }
    pub fn last_from_color(&self) -> Hsla {
        hsla((self.last.0, self.last.1 * 0.75))
    }
    pub fn sel_color(&self) -> Hsla {
        hsla(self.sel)
    }
    pub fn coord_font(&self) -> &'static str {
        crate::os::font(match (self.pixel, crate::ui::pixel_fonts_loaded()) {
            (true, true) => "Departure Mono",
            (true, false) => crate::os::MONO,
            _ => crate::os::SANS,
        })
    }
    /// Frame width as a share of the board width (0 when there is no frame).
    pub fn frame_share(&self) -> f32 {
        if self.frame.is_some() { 14.0 / 800.0 } else { 0.0 }
    }
    pub fn custom(&self) -> bool {
        self.folder.is_some()
    }
}

#[allow(clippy::too_many_arguments)]
fn builtin(
    id: &str,
    name: &str,
    tag: &str,
    desc: &str,
    light: Fill,
    dark: Fill,
    coords: (u32, u32),
    frame: Option<u32>,
    last: (u32, f32),
    sel: (u32, f32),
    dot: Dot,
    pixel: bool,
    art: Art,
) -> Skin {
    Skin {
        id: id.into(),
        name: name.into(),
        tag: tag.into(),
        desc: desc.into(),
        light,
        dark,
        board_image: None,
        coord_light: coords.0,
        coord_dark: coords.1,
        frame,
        last,
        sel,
        dot,
        pixel,
        art,
        folder: None,
    }
}

/// Swaps in painted squares and pieces wherever assets/gfx has a complete set.
fn paint(mut k: Skin) -> Skin {
    let key = |name: &str| format!("skins/{}/{name}", k.id);
    if art::raw(&key("light")).is_some() && art::raw(&key("dark")).is_some() {
        k.light = Fill::Art(key("light"));
        k.dark = Fill::Art(key("dark"));
    }
    let all = ROLES.iter().all(|&r| ['w', 'b'].iter().all(|c| art::raw(&key(&format!("{c}{}", role_char(r)))).is_some()));
    if all {
        k.art = Art::Painted(k.id.clone());
    }
    k
}

fn builtins() -> Vec<Skin> {
    drawn().into_iter().map(paint).collect()
}

fn drawn() -> Vec<Skin> {
    use Fill::{Color as C, Pattern as P};
    let arcade = |bytes: &[u8]| Fill::Image { url: data_url("image/png", bytes), sharp: true };
    vec![
        builtin(
            "night", "Night Hall", "Classic",
            "Ivory and steel-blue squares, clean ivory and navy pieces.",
            C("#ece5d3"), C("#6584a8"), (0x6584a8, 0xece5d3), None,
            (0xe6b450, 0.45), (0x4fb36a, 0.55), Dot::Fill(0x13202f, 0.38), false,
            Art::Vector { set: &CLASSIC, white: ["#fbf7ec", "#1b2233", "#1b2233"], black: ["#232a3d", "#0b101c", "#c9d3e6"], width: 3.5 },
        ),
        builtin(
            "walnut", "Walnut Club", "Wood",
            "Maple and walnut squares with grain. Turned boxwood and ebony pieces.",
            P("grainLight"), P("grainDark"), (0x8c5b36, 0xf0d6a6), Some(0x3b2414),
            (0xffd678, 0.5), (0xfff0b4, 0.45), Dot::Fill(0x281405, 0.35), false,
            Art::Vector { set: &TURNED, white: ["url(#ww)", "#4a2f19", "#4a2f19"], black: ["url(#wb)", "#080503", "#c9a27a"], width: 3.0 },
        ),
        builtin(
            "pixel", "Pixel Arcade", "Pixel art",
            "Cream and plum pixel pieces with gold trim, on bevelled sand and lavender tiles.",
            arcade(ARCADE_LIGHT), arcade(ARCADE_DARK), (0x6b5888, 0xf2e6c4), Some(0x2b1d3a),
            (0xf2c14e, 0.6), (0x78d6a0, 0.6), Dot::Square(0x2b1d3a), true,
            Art::Pixel {
                white: ["#2b1d3a", "#ffffff", "#f4e7c6", "#c9a978", "#e8a33c"],
                black: ["#110a1a", "#8a6fb8", "#4b3870", "#2c1f45", "#e8a33c"],
                arcade: true,
            },
        ),
        builtin(
            "handheld", "Handheld", "Pixel art",
            "Four greens and nothing else, like an old pocket console screen.",
            C("#c5d69a"), C("#7d9858"), (0x4d6a35, 0xdfe9bd), Some(0x1d2b14),
            (0x2d461e, 0.35), (0xf0fad2, 0.55), Dot::Square(0x1d2b14), true,
            Art::Pixel {
                white: ["#1d2b14", "#f2f8dc", "#dfe9bd", "#9db570", "#f2f8dc"],
                black: ["#0f170a", "#5f7d40", "#3a5226", "#25371a", "#9db570"],
                arcade: false,
            },
        ),
        builtin(
            "dungeon", "Dungeon", "Pixel art",
            "Steel pieces with blue gems against iron pieces with ember red, on worn stone.",
            P("stoneLight"), P("stoneDark"), (0x6d6356, 0xc9bfae), Some(0x1a1612),
            (0xf0a03c, 0.45), (0x6ec8ff, 0.4), Dot::Square(0x1a1612), true,
            Art::Pixel {
                white: ["#1c2230", "#ffffff", "#c9d3e0", "#7f8ea6", "#3aa0ff"],
                black: ["#0b0a0c", "#6b5f66", "#3b3338", "#211c20", "#ff4b2b"],
                arcade: false,
            },
        ),
        builtin(
            "swiss", "Swiss", "Minimal",
            "Light and mid-grey squares with flat white and black pieces, and a red last-move mark.",
            C("#f2f2f2"), C("#c8c8c8"), (0x888888, 0xffffff), None,
            (0xe63322, 0.22), (0x111111, 0.14), Dot::Fill(0x111111, 0.35), false,
            Art::Vector { set: &CLASSIC, white: ["#ffffff", "#111111", "#111111"], black: ["#111111", "#111111", "#ffffff"], width: 3.0 },
        ),
        builtin(
            "bauhaus", "Bauhaus", "Flat",
            "Each piece is a basic shape, with a red, yellow or blue mark.",
            C("#ece5d4"), C("#a7b3c3"), (0x5d6b7e, 0xf5efe2), None,
            (0xe8b628, 0.5), (0xd8432c, 0.35), Dot::Fill(0x1d1d1f, 0.55), false,
            Art::Vector { set: &BAUHAUS, white: ["#f7f2e7", "#1d1d1f", "#1d1d1f"], black: ["#1d1d1f", "#1d1d1f", "#f7f2e7"], width: 4.0 },
        ),
        builtin(
            "marble", "Marble Atelier", "Stone",
            "White marble and green serpentine with veins, carved pieces lit from the top left.",
            P("marbleLight"), P("marbleDark"), (0x5d6f69, 0xe2ddd3), Some(0x2a3532),
            (0xd6be82, 0.5), (0xa0d2be, 0.45), Dot::Fill(0x141e1c, 0.35), false,
            Art::Vector { set: &CLASSIC, white: ["url(#mw)", "#5f5a50", "#5f5a50"], black: ["url(#mb)", "#0b110f", "#b5c6bf"], width: 2.6 },
        ),
        builtin(
            "ink", "Ink and Paper", "Hand-drawn",
            "Paper squares and pen-hatched dark squares, pieces drawn with a doubled pen line.",
            C("#f6eedc"), P("hatchSquare"), (0x7a5c3e, 0x3d2e20), Some(0x2a2118),
            (0xc85032, 0.25), (0x2d5fa8, 0.22), Dot::Ring(0x2a2118), false,
            Art::Ink,
        ),
    ]
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

struct State {
    all: Vec<Arc<Skin>>,
    /// The skin whose board is drawn.
    board: Arc<Skin>,
    /// The skin whose pieces are drawn, when not the board's own.
    pieces: Option<Arc<Skin>>,
    /// `board` with `pieces`' art: what `current` returns.
    current: Arc<Skin>,
}

impl State {
    fn compose(&mut self) {
        self.current = match &self.pieces {
            Some(p) if p.id != self.board.id => {
                let mut k = (*self.board).clone();
                k.id = format!("{}+{}", self.board.id, p.id);
                k.art = p.art.clone();
                Arc::new(k)
            }
            _ => self.board.clone(),
        };
    }
}

fn state() -> &'static RwLock<State> {
    static S: OnceLock<RwLock<State>> = OnceLock::new();
    S.get_or_init(|| {
        let all: Vec<Arc<Skin>> = builtins().into_iter().map(Arc::new).collect();
        let board = all[0].clone();
        RwLock::new(State { all, current: board.clone(), board, pieces: None })
    })
}

/// Every skin: built-in ones first, then imported ones.
pub fn all() -> Vec<Arc<Skin>> {
    state().read().unwrap().all.clone()
}

/// The board and pieces to draw (the pieces may come from another skin).
pub fn current() -> Arc<Skin> {
    state().read().unwrap().current.clone()
}

/// Id of the skin whose board is drawn.
pub fn board_id() -> String {
    state().read().unwrap().board.id.clone()
}

/// Id of the skin whose pieces are drawn.
pub fn pieces_id() -> String {
    let s = state().read().unwrap();
    s.pieces.as_ref().unwrap_or(&s.board).id.clone()
}

/// Selects a skin by id. Returns false (and keeps Night Hall) if it no longer exists.
pub fn set_current(id: &str) -> bool {
    let mut s = state().write().unwrap();
    let found = s.all.iter().find(|k| k.id == id).cloned();
    s.board = found.clone().unwrap_or_else(|| s.all[0].clone());
    s.compose();
    found.is_some()
}

/// Draws the pieces of another skin on the current board. "" (or an unknown id)
/// goes back to the board's own pieces.
pub fn set_pieces(id: &str) {
    let mut s = state().write().unwrap();
    s.pieces = s.all.iter().find(|k| k.id == id).cloned();
    s.compose();
}

/// Reads the imported skins from disk again (after an import or a delete).
pub fn reload(skins_dir: &Path) {
    let mut list: Vec<Arc<Skin>> = builtins().into_iter().map(Arc::new).collect();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(skins_dir)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    dirs.sort();
    for d in dirs {
        if let Some(k) = load_custom(&d) {
            list.push(Arc::new(k));
        }
    }
    let mut s = state().write().unwrap();
    let cur = s.board.id.clone();
    s.board = list.iter().find(|k| k.id == cur).cloned().unwrap_or_else(|| list[0].clone());
    let pid = s.pieces.as_ref().map(|p| p.id.clone());
    s.pieces = pid.and_then(|id| list.iter().find(|k| k.id == id).cloned());
    s.all = list;
    s.compose();
    clear_cache();
}

// ---------------------------------------------------------------------------
// Imported skins
// ---------------------------------------------------------------------------

const IMAGE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "svg", "webp", "gif"];

fn mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    })
}

pub fn is_image(path: &Path) -> bool {
    mime(path).is_some()
}

fn file_url(path: &Path) -> Option<String> {
    let m = mime(path)?;
    let bytes = std::fs::read(path).ok()?;
    Some(data_url(m, &bytes))
}

/// Small pictures (pixel art) are drawn without smoothing.
fn looks_like_pixel_art(path: &Path) -> bool {
    let Ok(b) = std::fs::read(path) else { return false };
    // PNG: width is stored big-endian at byte 16.
    if b.len() > 24 && &b[1..4] == b"PNG" {
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        return w <= 128;
    }
    false
}

fn find_named(dir: &Path, stem: &str) -> Option<PathBuf> {
    IMAGE_EXTS.iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.exists())
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SkinFile {
    name: String,
}

fn load_custom(dir: &Path) -> Option<Skin> {
    let meta: SkinFile = std::fs::read_to_string(dir.join("skin.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())?;
    let folder = dir.file_name()?.to_str()?.to_string();
    Some(skin_from_files(
        format!("custom:{folder}"),
        meta.name,
        find_named(dir, "board"),
        find_named(dir, "light").zip(find_named(dir, "dark")),
        ROLES
            .iter()
            .flat_map(|r| [(true, *r), (false, *r)])
            .filter_map(|(w, r)| find_named(dir, &piece_code(w, r)).map(|p| ((w, r), p)))
            .collect(),
        Some(dir.to_path_buf()),
    ))
}

/// File stem used for a piece in an imported skin's folder: "wK", "bN", ...
pub fn piece_code(white: bool, role: Role) -> String {
    format!("{}{}", if white { 'w' } else { 'b' }, role_char(role).to_ascii_uppercase())
}

/// Builds a skin from picture files. Anything left out comes from Night Hall.
pub fn skin_from_files(
    id: String,
    name: String,
    board: Option<PathBuf>,
    tiles: Option<(PathBuf, PathBuf)>,
    pieces: Vec<((bool, Role), PathBuf)>,
    folder: Option<PathBuf>,
) -> Skin {
    let mut k = builtins().remove(0);
    k.id = id;
    k.name = if name.trim().is_empty() { "My skin".into() } else { name };
    k.tag = "Imported".into();
    k.desc = String::new();
    if let Some(b) = board.as_ref().and_then(|b| file_url(b).map(|u| (u, looks_like_pixel_art(b)))) {
        k.board_image = Some(b);
    } else if let Some((l, d)) = tiles {
        if let (Some(lu), Some(du)) = (file_url(&l), file_url(&d)) {
            k.light = Fill::Image { url: lu, sharp: looks_like_pixel_art(&l) };
            k.dark = Fill::Image { url: du, sharp: looks_like_pixel_art(&d) };
        }
    }
    let sharp = pieces.iter().any(|(_, p)| looks_like_pixel_art(p));
    let files: HashMap<String, String> = pieces
        .iter()
        .filter_map(|((w, r), p)| {
            file_url(p).map(|u| (format!("{}{}", if *w { 'w' } else { 'b' }, role_char(*r)), u))
        })
        .collect();
    if !files.is_empty() {
        k.art = Art::Images { files, sharp };
    }
    k.folder = folder;
    k
}

/// Which piece a file name stands for: "wK.png", "white-king.svg", "black_knight.PNG", "K.png" (white), "n.png" (black)...
pub fn piece_from_name(file_name: &str) -> Option<(bool, Role)> {
    let raw = match file_name.rfind('.') {
        Some(i) if i > 0 => &file_name[..i],
        _ => file_name,
    };
    let n = raw.to_lowercase();
    let words = [
        ("king", Role::King),
        ("queen", Role::Queen),
        ("rook", Role::Rook),
        ("castle", Role::Rook),
        ("bishop", Role::Bishop),
        ("knight", Role::Knight),
        ("horse", Role::Knight),
        ("pawn", Role::Pawn),
    ];
    let toks: Vec<&str> = n.split(|c: char| !c.is_ascii_lowercase()).filter(|t| !t.is_empty()).collect();
    let mut white = if n.contains("white") || toks.contains(&"w") {
        Some(true)
    } else if n.contains("black") || toks.contains(&"b") {
        Some(false)
    } else {
        None
    };
    let role_of = |c: char| Role::from_char(c);
    let mut role = words.iter().find(|(w, _)| n.contains(w)).map(|(_, r)| *r).or_else(|| {
        toks.iter()
            .find(|t| t.len() == 1 && "kqrnp".contains(**t))
            .and_then(|t| role_of(t.chars().next()?))
    });
    if let Some(code) = toks.iter().find(|t| {
        let c: Vec<char> = t.chars().collect();
        c.len() == 2 && "wb".contains(c[0]) && "kqrbnp".contains(c[1])
    }) {
        let c: Vec<char> = code.chars().collect();
        white = Some(c[0] == 'w');
        role = role_of(c[1]);
    }
    let rc: Vec<char> = raw.chars().collect();
    if rc.len() == 1 && "kqrbnp".contains(rc[0].to_ascii_lowercase()) {
        role = role_of(rc[0].to_ascii_lowercase());
        white = Some(rc[0].is_ascii_uppercase());
    }
    Some((white?, role?))
}

/// Board pictures: one file is the whole board; two are the light and dark squares.
pub fn board_from_files(files: &[PathBuf]) -> (Option<PathBuf>, Option<(PathBuf, PathBuf)>) {
    let imgs: Vec<&PathBuf> = files.iter().filter(|p| is_image(p)).collect();
    let name = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    match imgs.len() {
        0 => (None, None),
        1 => (Some(imgs[0].clone()), None),
        _ => {
            let light = imgs
                .iter()
                .find(|p| name(p).contains("light") || name(p).contains("white"))
                .copied()
                .unwrap_or(imgs[0]);
            let dark = imgs
                .iter()
                .find(|p| **p != light && (name(p).contains("dark") || name(p).contains("black")))
                .or_else(|| imgs.iter().find(|p| **p != light))
                .copied()
                .unwrap_or(imgs[1]);
            (None, Some((light.clone(), dark.clone())))
        }
    }
}

/// Copies an imported skin's files into its own folder under `skins_dir`. Returns its id.
pub fn save_custom(
    skins_dir: &Path,
    name: &str,
    board: Option<&Path>,
    tiles: Option<(&Path, &Path)>,
    pieces: &[((bool, Role), PathBuf)],
) -> Result<String, String> {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let base = if slug.is_empty() { "my-skin".to_string() } else { slug };
    let mut folder = base.clone();
    let mut i = 2;
    while skins_dir.join(&folder).exists() {
        folder = format!("{base}-{i}");
        i += 1;
    }
    let dir = skins_dir.join(&folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the skin folder: {e}"))?;
    let copy = |src: &Path, stem: &str| -> Result<(), String> {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
        std::fs::copy(src, dir.join(format!("{stem}.{ext}")))
            .map(|_| ())
            .map_err(|e| format!("Could not copy {}: {e}", src.display()))
    };
    if let Some(b) = board {
        copy(b, "board")?;
    } else if let Some((l, d)) = tiles {
        copy(l, "light")?;
        copy(d, "dark")?;
    }
    for ((w, r), p) in pieces {
        copy(p, &piece_code(*w, *r))?;
    }
    let meta = SkinFile { name: name.trim().to_string() };
    std::fs::write(dir.join("skin.json"), serde_json::to_string(&meta).unwrap_or_default())
        .map_err(|e| format!("Could not save the skin: {e}"))?;
    Ok(format!("custom:{folder}"))
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 32);
    out.push_str("data:");
    out.push_str(mime);
    out.push_str(";base64,");
    for c in bytes.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn rendering(sharp: bool) -> &'static str {
    if sharp { r#" image-rendering="optimizeSpeed""# } else { "" }
}

/// The squares, 800 x 800 units (no pieces, highlights or coordinates).
pub fn board_svg(skin: &Skin, px: u32) -> String {
    let mut h = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 800 800" width="{px}" height="{px}"><defs>{DEFS}"#
    );
    for (id, f) in [("tl", &skin.light), ("td", &skin.dark)] {
        if let Fill::Art(key) = f {
            if let Some(png) = art::png_at(key, px.div_ceil(8)) {
                let url = data_url("image/png", &png);
                h += &format!(r#"<image id="{id}" href="{url}" width="100" height="100" preserveAspectRatio="none"/>"#);
            }
        }
        if let Fill::Image { url, sharp } = f {
            h += &format!(
                r#"<image id="{id}" href="{url}" width="100" height="100" preserveAspectRatio="xMidYMid slice"{}/>"#,
                rendering(*sharp)
            );
        }
    }
    h += "</defs>";
    if let Some((url, sharp)) = &skin.board_image {
        h += &format!(
            r#"<image href="{url}" x="0" y="0" width="800" height="800" preserveAspectRatio="none"{}/>"#,
            rendering(*sharp)
        );
    } else {
        for r in 0..8 {
            for f in 0..8 {
                let light = (r + f) % 2 == 0;
                let (x, y) = (f * 100, r * 100);
                h += &match if light { &skin.light } else { &skin.dark } {
                    Fill::Color(c) => format!(r#"<rect x="{x}" y="{y}" width="100" height="100" fill="{c}"/>"#),
                    Fill::Pattern(p) => format!(r#"<rect x="{x}" y="{y}" width="100" height="100" fill="url(#{p})"/>"#),
                    Fill::Image { .. } | Fill::Art(_) => {
                        format!(r##"<use href="#{}" x="{x}" y="{y}"/>"##, if light { "tl" } else { "td" })
                    }
                };
            }
        }
    }
    h + "</svg>"
}

fn sprites(arcade: bool) -> &'static HashMap<String, Vec<String>> {
    static S: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    static A: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    if arcade {
        A.get_or_init(|| serde_json::from_str(ARCADE_SPRITES).expect("arcade sprites"))
    } else {
        S.get_or_init(|| serde_json::from_str(SPRITES).expect("pixel sprites"))
    }
}

fn pixel_body(pal: &Pal, white: bool, role: Role, arcade: bool) -> String {
    let key = format!("{}{}", if white { 'w' } else { 'b' }, role_char(role));
    let Some(rows) = sprites(arcade).get(&key) else { return String::new() };
    let u = 100.0 / 32.0;
    let mut h = String::from(r#"<g shape-rendering="crispEdges">"#);
    for (y, row) in rows.iter().enumerate() {
        let cells: Vec<char> = row.chars().collect();
        let mut x = 0;
        while x < cells.len() {
            let c = cells[x];
            let mut e = x + 1;
            while e < cells.len() && cells[e] == c {
                e += 1;
            }
            if c != '.' {
                let fill = match c {
                    'o' => pal[0],
                    'h' => pal[1],
                    's' => pal[3],
                    'a' => pal[4],
                    _ => pal[2],
                };
                h += &format!(
                    r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{fill}"/>"#,
                    x as f32 * u,
                    y as f32 * u,
                    (e - x) as f32 * u + 0.05,
                    u + 0.05
                );
            }
            x = e;
        }
    }
    h + "</g>"
}

fn vector_body(set: &Shapes, c: &[&str; 3], width: f32, role: Role) -> String {
    format!(
        r#"<g fill="{}" stroke="{}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round">{}{}</g>"#,
        c[0],
        c[1],
        set.roles[role_index(role)].replace("{d}", c[2]),
        set.base
    )
}

fn night_body(white: bool, role: Role) -> String {
    let c = if white { ["#fbf7ec", "#1b2233", "#1b2233"] } else { ["#232a3d", "#0b101c", "#c9d3e6"] };
    vector_body(&CLASSIC, &c, 3.5, role)
}

fn piece_body(skin: &Skin, white: bool, role: Role) -> String {
    match &skin.art {
        Art::Vector { set, white: w, black: b, width } => {
            vector_body(set, if white { w } else { b }, *width, role)
        }
        Art::Ink => {
            let (fill, detail) = if white { ("#fdf8ec", "#2a2118") } else { ("url(#hatchPiece)", "#f6eedc") };
            let body = format!("{}{}", CLASSIC.roles[role_index(role)].replace("{d}", detail), CLASSIC.base);
            format!(
                r##"<g fill="none" stroke="#2a2118" stroke-width="2" opacity=".4" transform="translate(1.3 1)" stroke-linejoin="round">{body}</g><g fill="{fill}" stroke="#2a2118" stroke-width="2.6" stroke-linejoin="round" stroke-linecap="round">{body}</g>"##
            )
        }
        Art::Pixel { white: w, black: b, arcade } => pixel_body(if white { w } else { b }, white, role, *arcade),
        Art::Painted(id) => {
            let key = format!("skins/{id}/{}{}", if white { 'w' } else { 'b' }, role_char(role));
            match art::raw(&key) {
                Some(png) => format!(r#"<image href="{}" width="100" height="100"/>"#, data_url("image/png", png)),
                None => night_body(white, role),
            }
        }
        Art::Images { files, sharp } => {
            let key = format!("{}{}", if white { 'w' } else { 'b' }, role_char(role));
            match files.get(&key) {
                Some(url) => format!(
                    r#"<image href="{url}" x="2" y="2" width="96" height="96" preserveAspectRatio="xMidYMid meet"{}/>"#,
                    rendering(*sharp)
                ),
                None => night_body(white, role),
            }
        }
    }
}

pub fn piece_svg(skin: &Skin, role: Role, color: Color, px: u32) -> String {
    let body = piece_body(skin, color == Color::White, role);
    let defs = if body.contains("url(#") { DEFS } else { "" };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 100" width="{px}" height="{px}"><defs>{defs}</defs>{body}</svg>"#
    )
}

// ---------------------------------------------------------------------------
// Image cache
// ---------------------------------------------------------------------------

type Key = (String, u8, u32);

fn cache() -> &'static Mutex<HashMap<Key, Arc<Image>>> {
    static C: OnceLock<Mutex<HashMap<Key, Arc<Image>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn clear_cache() {
    cache().lock().unwrap().clear();
}

fn cached(key: Key, make: impl FnOnce() -> String) -> Arc<Image> {
    let mut map = cache().lock().unwrap();
    if let Some(i) = map.get(&key) {
        return i.clone();
    }
    // Resizing the window makes new sizes; drop old ones now and then.
    if map.len() > 600 {
        map.clear();
    }
    let img = Arc::new(Image::from_bytes(ImageFormat::Svg, make().into_bytes()));
    map.insert(key, img.clone());
    img
}

/// Set once at start. With it, boards and pieces are decoded before they are drawn.
static SVG: OnceLock<SvgRenderer> = OnceLock::new();

pub fn set_svg_renderer(renderer: SvgRenderer) {
    let _ = SVG.set(renderer);
}

/// GPUI decodes an `Image` in the background and draws nothing until it is done, which shows as
/// a flat board after a switch. A decoded picture is drawn in the same frame.
fn ready(image: Arc<Image>) -> ImageSource {
    static DECODED: OnceLock<Mutex<HashMap<u64, Arc<RenderImage>>>> = OnceLock::new();
    let Some(renderer) = SVG.get() else { return image.into() };
    let mut map = DECODED.get_or_init(Default::default).lock().unwrap();
    if let Some(i) = map.get(&image.id()) {
        return i.clone().into();
    }
    let Ok(decoded) = image.to_image_data(renderer.clone()) else { return image.into() };
    if map.len() > 600 {
        map.clear();
    }
    map.insert(image.id(), decoded.clone());
    decoded.into()
}

/// The board squares for a board `size` layout pixels wide.
pub fn board_image(skin: &Skin, size: f32) -> ImageSource {
    let px = crate::badges::device_px(size);
    ready(cached((skin.id.clone(), 0, px), || board_svg(skin, px)))
}

/// One piece for a `size`-pixel slot.
pub fn piece_image(skin: &Skin, role: Role, color: Color, size: f32) -> ImageSource {
    if let Art::Painted(id) = &skin.art {
        let c = if color == Color::White { 'w' } else { 'b' };
        if let Some(i) = art::sized(&format!("skins/{id}/{c}{}", role_char(role)), size) {
            return ready(i);
        }
    }
    let px = crate::badges::device_px(size);
    let k = 1 + role_index(role) as u8 + if color == Color::White { 0 } else { 6 };
    ready(cached((skin.id.clone(), k, px), || piece_svg(skin, role, color, px)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Height of the drawn part, as a share of the square.
    fn height(rows: impl Iterator<Item = bool>) -> f32 {
        let rows: Vec<bool> = rows.collect();
        let first = rows.iter().position(|r| *r).unwrap();
        let last = rows.iter().rposition(|r| *r).unwrap();
        (last + 1 - first) as f32 / rows.len() as f32
    }

    /// Heights as in the standard Lichess sets: a pawn is clearly the shortest, a king the tallest.
    #[test]
    fn pieces_have_the_usual_proportions() {
        let want = [('k', 0.85), ('q', 0.81), ('b', 0.80), ('n', 0.79), ('r', 0.74), ('p', 0.68)];
        let check = |set: &str, key: &str, h: f32, w: f32| assert!((h - w).abs() < 0.03, "{set} {key}: {h:.2}, not {w:.2}");
        for (piece, w) in want {
            for c in ['w', 'b'] {
                let key = format!("{c}{piece}");
                for set in ["night", "walnut", "swiss", "bauhaus", "marble", "ink"] {
                    let png = art::raw(&format!("skins/{set}/{key}")).unwrap();
                    let png = image::load_from_memory(png).unwrap().to_rgba8();
                    check(set, &key, height(png.rows().map(|mut r| r.any(|p| p[3] > 60))), w);
                }
                for arcade in [false, true] {
                    let rows = &sprites(arcade)[&key];
                    check("pixel", &key, height(rows.iter().map(|r| r.contains(|c| c != '.'))), w);
                }
            }
        }
    }

    #[test]
    fn pieces_from_another_skin() {
        set_current("walnut");
        set_pieces("pixel");
        let k = current();
        assert_eq!(board_id(), "walnut");
        assert_eq!(pieces_id(), "pixel");
        assert_eq!(k.id, "walnut+pixel");
        assert!(matches!(k.art, Art::Pixel { .. }));
        // Picking the whole skin again drops the mix.
        set_current("night");
        set_pieces("");
        assert_eq!(current().id, "night");
        assert_eq!(pieces_id(), "night");
    }

    #[test]
    fn piece_names() {
        let cases = [
            ("wK.png", Some((true, Role::King))),
            ("bN.svg", Some((false, Role::Knight))),
            ("white-king.png", Some((true, Role::King))),
            ("black_knight.PNG", Some((false, Role::Knight))),
            ("K.png", Some((true, Role::King))),
            ("n.png", Some((false, Role::Knight))),
            ("Black Queen.png", Some((false, Role::Queen))),
            ("w_pawn.png", Some((true, Role::Pawn))),
            ("bp.png", Some((false, Role::Pawn))),
            ("pieces-wR.png", Some((true, Role::Rook))),
            ("light.png", None),
            ("random.png", None),
        ];
        for (name, want) in cases {
            assert_eq!(piece_from_name(name), want, "{name}");
        }
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(data_url("x", b"Man"), "data:x;base64,TWFu");
        assert_eq!(data_url("x", b"Ma"), "data:x;base64,TWE=");
        assert_eq!(data_url("x", b"M"), "data:x;base64,TQ==");
    }

    #[test]
    fn every_skin_draws_every_piece() {
        for k in builtins() {
            assert!(board_svg(&k, 64).ends_with("</svg>"));
            for r in ROLES {
                for c in [Color::White, Color::Black] {
                    let s = piece_svg(&k, r, c, 64);
                    assert!(s.contains("<rect") || s.contains("<path") || s.contains("<circle") || s.contains("<image"), "{} {r:?}", k.id);
                }
            }
        }
    }

    /// Renders each built-in skin's board with a few pieces to PNG, with the same
    /// renderer the app uses: SKIN_DIR=dir cargo test render_skins -- --ignored
    #[test]
    #[ignore]
    fn render_skins() {
        let dir = std::env::var("SKIN_DIR").expect("SKIN_DIR");
        let opt = resvg::usvg::Options::default();
        for k in builtins() {
            let mut pm = resvg::tiny_skia::Pixmap::new(400, 400).unwrap();
            let board = resvg::usvg::Tree::from_data(board_svg(&k, 400).as_bytes(), &opt).unwrap();
            resvg::render(&board, Default::default(), &mut pm.as_mut());
            for (i, r) in ROLES.iter().enumerate() {
                for (row, c) in [(6, Color::White), (7, Color::Black)] {
                    let t = resvg::usvg::Tree::from_data(piece_svg(&k, *r, c, 50).as_bytes(), &opt).unwrap();
                    let tf = resvg::tiny_skia::Transform::from_translate(i as f32 * 50.0, (row - if c == Color::Black { 7 } else { 6 }) as f32 * 50.0 + if c == Color::White { 300.0 } else { 350.0 });
                    resvg::render(&t, tf, &mut pm.as_mut());
                }
            }
            pm.save_png(format!("{dir}/{}.png", k.id)).unwrap();
        }
    }

    /// Makes example picture files, imports them like the app does and saves the skin:
    /// SKINS_OUT=<data dir>/skins cargo test import_example -- --ignored
    #[test]
    #[ignore]
    fn import_example() {
        let out = PathBuf::from(std::env::var("SKINS_OUT").expect("SKINS_OUT"));
        let src = std::env::temp_dir().join(format!("skin-example-{}", std::process::id()));
        std::fs::create_dir_all(&src).unwrap();
        let mut files = Vec::new();
        for (w, fill, line) in [(true, "#ffd9c2", "#7a2e1a"), (false, "#1f5a5a", "#071f1f")] {
            for r in ROLES {
                let name = format!("{}-{}.svg", if w { "white" } else { "black" }, format!("{r:?}").to_lowercase());
                let body = vector_body(&CLASSIC, &[fill, line, line], 4.0, r);
                let path = src.join(name);
                std::fs::write(&path, format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{body}</svg>"#)).unwrap();
                files.push(path);
            }
        }
        let tile = |a: &str, b: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs><rect width="100" height="100" fill="url(#g)"/></svg>"#);
        std::fs::write(src.join("light.svg"), tile("#f3efe6", "#d9d2c3")).unwrap();
        std::fs::write(src.join("dark.svg"), tile("#4f8a83", "#2f6660")).unwrap();
        let pieces: Vec<_> = files
            .iter()
            .filter_map(|f| piece_from_name(f.file_name().unwrap().to_str().unwrap()).map(|k| (k, f.clone())))
            .collect();
        assert_eq!(pieces.len(), 12);
        let (board, tiles) = board_from_files(&[src.join("light.svg"), src.join("dark.svg")]);
        assert!(board.is_none() && tiles.is_some());
        std::fs::create_dir_all(&out).unwrap();
        let id = save_custom(&out, "Teal tournament", None, tiles.as_ref().map(|(l, d)| (l.as_path(), d.as_path())), &pieces).unwrap();
        reload(&out);
        let k = all().into_iter().find(|k| k.id == id).expect("saved skin loads");
        assert_eq!(k.name, "Teal tournament");
        assert!(piece_svg(&k, Role::King, Color::White, 50).contains("<image"));
        assert!(board_svg(&k, 100).contains("<use"));
        std::fs::remove_dir_all(&src).unwrap();
    }

    /// Writes every built-in board and piece as SVG: SKIN_DIR=dir cargo test dump_skins -- --ignored
    #[test]
    #[ignore]
    fn dump_skins() {
        let dir = std::env::var("SKIN_DIR").expect("SKIN_DIR");
        for k in builtins() {
            std::fs::write(format!("{dir}/{}-board.svg", k.id), board_svg(&k, 400)).unwrap();
            for r in ROLES {
                for c in [Color::White, Color::Black] {
                    let name = format!("{dir}/{}-{}.svg", k.id, piece_code(c == Color::White, r));
                    std::fs::write(name, piece_svg(&k, r, c, 100)).unwrap();
                }
            }
        }
    }
}
