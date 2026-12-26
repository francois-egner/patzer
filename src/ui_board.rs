//! The chess board: drawn with the chosen skin, moved by clicking or dragging.
//!
//! One component serves the review board (look only), the live Lichess board and
//! the puzzle board. `BoardKind` says which game a move on the board belongs to.

use super::*;
use crate::play::Sound;
use crate::skins;
use gpui::{Modifiers, MouseMoveEvent, MouseUpEvent, Point};
use shakmaty::{Board, Move, Piece};
use std::cell::RefCell;
use std::time::Instant;

/// How long a piece takes to slide to its new square.
const SLIDE: Duration = Duration::from_millis(190);

/// Colours of drawn arrows and marked squares, picked with modifier keys:
/// none, Shift, Option, Command. (arrow, square)
const MARK_COLORS: [((u32, f32), (u32, f32)); 4] = [
    ((0xffaa00, 0.8), (0xeb6150, 0.8)),
    ((0x9fcf3f, 0.85), (0x9fcf3f, 0.75)),
    ((0x48c1f9, 0.85), (0x48c1f9, 0.7)),
    ((0xf2c037, 0.85), (0xf2c037, 0.75)),
];

fn mark_color(c: (u32, f32)) -> Hsla {
    hex_alpha(c.0, c.1)
}

fn mark_index(m: &Modifiers) -> u8 {
    if m.shift {
        1
    } else if m.alt {
        2
    } else if m.platform {
        3
    } else {
        0
    }
}

/// An arrow being drawn with the right button.
pub(super) struct RightDrag {
    from: Square,
    to: Option<Square>,
    flipped: bool,
    color: u8,
}

/// A piece sliding from one square to another.
#[derive(Clone, Copy)]
struct Slide {
    piece: Piece,
    from: Square,
    to: Square,
}

/// What the board last showed, and the slide running from it.
#[derive(Default)]
struct Anim {
    shown: Option<(Board, bool)>,
    slides: Vec<Slide>,
    /// Pieces taken by the move: they fade out under the arriving piece.
    fading: Vec<(Square, Piece)>,
    start: Option<Instant>,
    /// A piece dropped by dragging is already on its square: that move doesn't slide.
    dropped: Option<(Square, Square)>,
    /// When the last move was heard.
    heard: Option<Instant>,
}

/// Moves shown faster than this (a held arrow key) stay silent.
const QUIET: Duration = Duration::from_millis(120);

/// What a move that led to `pos` sounds like.
fn move_sound(old: &Board, new: &Board, check: bool) -> Sound {
    if check {
        Sound::Check
    } else if new.occupied().count() < old.occupied().count() {
        Sound::Capture
    } else {
        Sound::Move
    }
}

/// Works out which pieces moved between two boards. None when it does not look
/// like moves (a different game was opened), so nothing slides.
fn find_slides(old: &Board, new: &Board) -> Option<(Vec<Slide>, Vec<(Square, Piece)>)> {
    let mut gone: Vec<(Square, Piece)> = Vec::new();
    let mut came: Vec<(Square, Piece)> = Vec::new();
    for sq in Square::ALL {
        let (a, b) = (old.piece_at(sq), new.piece_at(sq));
        if a == b {
            continue;
        }
        if let Some(p) = a {
            gone.push((sq, p));
        }
        if let Some(p) = b {
            came.push((sq, p));
        }
    }
    if came.is_empty() || came.len() > 6 {
        return None;
    }
    let dist = |a: Square, b: Square| a.distance(b);
    let mut slides = Vec::new();
    for &(to, p) in &came {
        let pick = |gone: &Vec<(Square, Piece)>, want: Piece| {
            gone.iter().enumerate().filter(|(_, (_, g))| *g == want).min_by_key(|(_, (sq, _))| dist(*sq, to)).map(|(i, _)| i)
        };
        // A promoted piece starts as the pawn that walked there.
        let i = pick(&gone, p).or_else(|| pick(&gone, Piece { color: p.color, role: Role::Pawn }))?;
        let (from, _) = gone.remove(i);
        slides.push(Slide { piece: p, from, to });
    }
    let mut fading = gone;
    for &(to, _) in &came {
        if let Some(p) = old.piece_at(to) {
            if !fading.iter().any(|(sq, _)| *sq == to) {
                fading.push((to, p));
            }
        }
    }
    // Only a few moves slide; a jump far away or another game appears at once.
    if slides.len() > 6 || fading.len() > 4 {
        return None;
    }
    Some((slides, fading))
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum BoardKind {
    Play,
    Puzzle,
    /// The free analysis board: either side may move.
    Analysis,
    /// Learn drills: lessons against Stockfish, or squares clicked in a drill.
    Learn,
    /// Training: your own mistakes and your openings.
    Training,
    /// Games against Stockfish on this Mac.
    Offline,
    /// Trying another move in a review.
    Review,
}

/// How pieces are moved, from the Appearance settings.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum MoveInput {
    Both,
    Drag,
    Click,
}

impl MoveInput {
    pub(super) fn from_str(s: &str) -> MoveInput {
        match s {
            "drag" => MoveInput::Drag,
            "click" => MoveInput::Click,
            _ => MoveInput::Both,
        }
    }
    pub(super) fn as_str(self) -> &'static str {
        match self {
            MoveInput::Both => "both",
            MoveInput::Drag => "drag",
            MoveInput::Click => "click",
        }
    }
}

pub(super) struct Drag {
    kind: BoardKind,
    from: Square,
    pos: Point<Pixels>,
    start: Point<Pixels>,
    moved: bool,
    /// The piece was already selected when pressed: a plain click on it deselects.
    was_selected: bool,
}

/// Board interaction state, shared by every interactive board (only one shows at a time).
pub(super) struct BoardUi {
    pub(super) selected: Option<Square>,
    pub(super) drag: Option<Drag>,
    /// A pawn move waiting for the promotion piece.
    pub(super) promo: Option<(BoardKind, Square, Square)>,
    /// Screen bounds of the squares (set while painting).
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) input: MoveInput,
    pub(super) dots: bool,
    pub(super) coords: bool,
    pub(super) animate: bool,
    /// The board-and-pieces picker is open.
    pub(super) picker: bool,
    /// Arrows and squares drawn with the right button, and the position they belong to.
    arrows: Vec<(Square, Square, u8)>,
    marks: Vec<(Square, u8)>,
    marks_for: Option<Board>,
    pub(super) rdrag: Option<RightDrag>,
    anim: RefCell<Anim>,
}

impl BoardUi {
    pub(super) fn new(look: &storage::Look) -> BoardUi {
        BoardUi {
            selected: None,
            drag: None,
            promo: None,
            bounds: Rc::new(Cell::new(None)),
            input: MoveInput::from_str(&look.move_input),
            dots: look.legal_dots,
            coords: look.coords,
            animate: look.animate,
            picker: false,
            arrows: Vec::new(),
            marks: Vec::new(),
            marks_for: None,
            rdrag: None,
            anim: RefCell::new(Anim::default()),
        }
    }

    /// Board shown last, when the drawn arrows belong to it.
    fn shown_board(&self) -> Option<Board> {
        self.anim.borrow().shown.as_ref().map(|(b, _)| b.clone())
    }

    fn clear_marks(&mut self) -> bool {
        let had = !self.arrows.is_empty() || !self.marks.is_empty();
        self.arrows.clear();
        self.marks.clear();
        had
    }

    /// Adds an arrow (from != to) or a square mark; the same one again removes it.
    fn toggle_mark(&mut self, from: Square, to: Square, color: u8) {
        let shown = self.shown_board();
        if self.marks_for != shown {
            self.clear_marks();
            self.marks_for = shown;
        }
        if from == to {
            match self.marks.iter().position(|(s, _)| *s == from) {
                Some(i) if self.marks[i].1 == color => {
                    self.marks.remove(i);
                }
                Some(i) => self.marks[i].1 = color,
                None => self.marks.push((from, color)),
            }
        } else {
            match self.arrows.iter().position(|(a, b, _)| *a == from && *b == to) {
                Some(i) if self.arrows[i].2 == color => {
                    self.arrows.remove(i);
                }
                Some(i) => self.arrows[i].2 = color,
                None => self.arrows.push((from, to, color)),
            }
        }
    }

    pub(super) fn reset(&mut self) {
        self.selected = None;
        self.drag = None;
        self.promo = None;
        self.rdrag = None;
        self.clear_marks();
    }
}

/// The square a move is shown going to. Castling counts as the king's two-square step.
fn shown_targets(m: &Move) -> Vec<Square> {
    match m {
        Move::Castle { king, rook } => {
            let file = if rook.file() > king.file() { File::G } else { File::C };
            vec![Square::from_coords(file, king.rank()), *rook]
        }
        _ => vec![m.to()],
    }
}

/// Legal moves from `from`, each with the squares that complete it.
fn moves_from(pos: &Chess, from: Square) -> Vec<(Move, Vec<Square>)> {
    pos.legal_moves()
        .into_iter()
        .filter(|m| m.from() == Some(from))
        .map(|m| {
            let t = shown_targets(&m);
            (m, t)
        })
        .collect()
}

/// What to draw: the caller fills this in, `board_el` adds the skin and interaction.
pub(super) struct BoardSpec<'a> {
    pub(super) pos: &'a Chess,
    pub(super) flipped: bool,
    pub(super) s: f32,
    pub(super) highlights: Vec<(Square, Hsla)>,
    pub(super) badge_at: Option<(Square, Class)>,
    pub(super) arrows: Vec<Arrow>,
    /// Interactive boards say which game they belong to.
    pub(super) input: Option<BoardKind>,
    /// Overrides the coordinates setting (the coordinate trainer hides them).
    pub(super) coords: Option<bool>,
    /// Pieces drawn instead of the position's (drills on an empty board).
    pub(super) pieces: Option<Board>,
}

impl ChessApp {
    /// The position on an interactive board, and the side the user may move.
    fn board_source(&self, kind: BoardKind) -> Option<(Chess, Color)> {
        match kind {
            BoardKind::Play => self.play_board_source(),
            BoardKind::Puzzle => self.puzzle_board_source(),
            BoardKind::Analysis => self.explore_board_source(),
            BoardKind::Learn => self.learn_board_source(),
            BoardKind::Training => self.training_board_source(),
            BoardKind::Offline => self.offline_board_source(),
            BoardKind::Review => self.retry_board_source(),
        }
    }

    fn board_targets(&self, kind: BoardKind, from: Square) -> Vec<(Square, bool)> {
        let Some((pos, _)) = self.board_source(kind) else { return Vec::new() };
        let mut out = Vec::new();
        for (m, ts) in moves_from(&pos, from) {
            for t in ts {
                if !out.iter().any(|(s, _)| *s == t) {
                    out.push((t, m.is_capture()));
                }
            }
        }
        out
    }

    fn can_pick(&self, kind: BoardKind, sq: Square) -> bool {
        self.board_source(kind)
            .is_some_and(|(pos, me)| pos.turn() == me && pos.board().piece_at(sq).is_some_and(|p| p.color == me))
    }

    fn square_at(&self, p: Point<Pixels>, flipped: bool) -> Option<Square> {
        let b = self.board.bounds.get()?;
        let (x, y): (f32, f32) = ((p.x - b.origin.x).into(), (p.y - b.origin.y).into());
        let w: f32 = b.size.width.into();
        if x < 0.0 || y < 0.0 || x >= w || y >= w {
            return None;
        }
        let (col, row) = ((x / (w / 8.0)) as u32, (y / (w / 8.0)) as u32);
        let (f, r) = if flipped { (7 - col, row) } else { (col, 7 - row) };
        Some(Square::from_coords(File::new(f), Rank::new(r)))
    }

    fn board_flipped(&self, kind: BoardKind) -> bool {
        if kind == BoardKind::Analysis {
            return self.explore_flipped();
        }
        if kind == BoardKind::Learn {
            return self.learn_flipped();
        }
        if kind == BoardKind::Training {
            return self.training_flipped();
        }
        if kind == BoardKind::Offline {
            return self.offline_flipped();
        }
        if kind == BoardKind::Review {
            return self.review.as_ref().is_some_and(|r| r.flipped);
        }
        self.board_source(kind).is_some_and(|(_, me)| me == Color::Black)
    }

    pub(super) fn board_down(&mut self, kind: BoardKind, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.board.promo.is_some() {
            return;
        }
        let Some(sq) = self.square_at(pos, self.board_flipped(kind)) else { return };
        if kind == BoardKind::Learn && self.learn_takes_squares() {
            self.learn_square_click(sq, cx);
            cx.notify();
            return;
        }
        let input = self.board.input;
        if let Some(from) = self.board.selected {
            if input != MoveInput::Drag && self.board_targets(kind, from).iter().any(|(t, _)| *t == sq) {
                self.board_try(kind, from, sq, cx);
                cx.notify();
                return;
            }
        }
        if self.can_pick(kind, sq) {
            let was_selected = self.board.selected == Some(sq);
            self.board.selected = Some(sq);
            if input == MoveInput::Click {
                if was_selected {
                    self.board.selected = None;
                }
            } else {
                self.board.drag = Some(Drag { kind, from: sq, pos, start: pos, moved: false, was_selected });
            }
        } else {
            self.board.selected = None;
        }
        cx.notify();
    }

    pub(super) fn board_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some(flipped) = self.board.rdrag.as_ref().map(|r| r.flipped) {
            let to = self.square_at(ev.position, flipped);
            if let Some(r) = self.board.rdrag.as_mut().filter(|r| r.to != to) {
                r.to = to;
                cx.notify();
            }
        }
        let Some(d) = self.board.drag.as_mut() else { return };
        d.pos = ev.position;
        let (dx, dy): (f32, f32) = ((d.pos.x - d.start.x).into(), (d.pos.y - d.start.y).into());
        if dx.abs() + dy.abs() > 4.0 {
            d.moved = true;
        }
        cx.notify();
    }

    pub(super) fn board_mouse_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(d) = self.board.drag.take() else { return };
        if d.moved {
            let to = self.square_at(ev.position, self.board_flipped(d.kind));
            match to {
                Some(to) if to != d.from && self.board_targets(d.kind, d.from).iter().any(|(t, _)| *t == to) => {
                    // The dropped piece is already on its square: don't slide it there.
                    self.board.anim.borrow_mut().dropped = Some((d.from, to));
                    self.board_try(d.kind, d.from, to, cx);
                }
                // Dropped back or off the board: the piece goes home and stays selected.
                _ => {
                    if self.board.input == MoveInput::Drag {
                        self.board.selected = None;
                    }
                }
            }
        } else if d.was_selected {
            self.board.selected = None;
        }
        cx.notify();
    }

    fn board_right_down(&mut self, ev: &MouseDownEvent, flipped: bool, cx: &mut Context<Self>) {
        let Some(from) = self.square_at(ev.position, flipped) else { return };
        self.board.rdrag = Some(RightDrag { from, to: Some(from), flipped, color: mark_index(&ev.modifiers) });
        cx.notify();
    }

    pub(super) fn board_right_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(r) = self.board.rdrag.take() else { return };
        // Released off the board: nothing is drawn.
        if let Some(to) = self.square_at(ev.position, r.flipped) {
            self.board.toggle_mark(r.from, to, r.color);
        }
        cx.notify();
    }

    /// Plays from -> to, asking for the piece first when it promotes.
    fn board_try(&mut self, kind: BoardKind, from: Square, to: Square, cx: &mut Context<Self>) {
        let Some((pos, _)) = self.board_source(kind) else { return };
        let ms: Vec<Move> =
            moves_from(&pos, from).into_iter().filter(|(_, ts)| ts.contains(&to)).map(|(m, _)| m).collect();
        self.board.selected = None;
        if ms.iter().any(|m| m.promotion().is_some()) {
            self.board.promo = Some((kind, from, to));
            return;
        }
        if let Some(m) = ms.into_iter().next() {
            self.board_play(kind, m, cx);
        }
    }

    pub(super) fn board_promote(&mut self, role: Role, cx: &mut Context<Self>) {
        let Some((kind, from, to)) = self.board.promo.take() else { return };
        let Some((pos, _)) = self.board_source(kind) else { return };
        let m = moves_from(&pos, from)
            .into_iter()
            .map(|(m, _)| m)
            .find(|m| m.to() == to && m.promotion() == Some(role));
        if let Some(m) = m {
            self.board_play(kind, m, cx);
        }
        cx.notify();
    }

    fn board_play(&mut self, kind: BoardKind, m: Move, cx: &mut Context<Self>) {
        match kind {
            BoardKind::Play => self.make_move(m),
            BoardKind::Puzzle => self.puzzle_move(m, cx),
            BoardKind::Analysis => self.explore_move(m, cx),
            BoardKind::Learn => self.learn_move(m, cx),
            BoardKind::Training => self.training_move(m, cx),
            BoardKind::Offline => self.offline_move(m, cx),
            BoardKind::Review => self.retry_move(m, cx),
        }
    }

    pub(super) fn board_el(&self, spec: BoardSpec, cx: &mut Context<Self>) -> gpui::Div {
        let skin = skins::current();
        let BoardSpec { pos, flipped, s: outer_s, highlights, badge_at, arrows, input, coords, pieces } = spec;
        let shown: &Board = pieces.as_ref().unwrap_or(pos.board());
        // A frame takes a sliver of the space, so the board keeps its outer size.
        let fp = 8.0 * outer_s * skin.frame_share();
        let s = (8.0 * outer_s - 2.0 * fp) / 8.0;
        let size = 8.0 * s;

        let mut board = div()
            .relative()
            .size(u(size))
            .overflow_hidden()
            .child(img(skins::board_image(&skin, size)).absolute().top_0().left_0().size(u(size)));
        if skin.frame.is_none() {
            board = board.rounded(rad(10.));
        }
        let at = |sq: Square| {
            let (x, y) = square_xy(sq, flipped, s);
            div().absolute().left(u(x)).top(u(y)).size(u(s))
        };
        for (sq, c) in &highlights {
            board = board.child(at(*sq).bg(*c));
        }

        // Arrows and marks drawn by hand belong to the position they were drawn on.
        let own_marks = self.board.marks_for.as_ref() == Some(shown);
        if own_marks {
            for (sq, c) in &self.board.marks {
                board = board.child(at(*sq).bg(mark_color(MARK_COLORS[*c as usize].1)));
            }
        }

        // Slide pieces that moved since the last frame.
        let now = Instant::now();
        let (slides, fading, t) = {
            let mut a = self.board.anim.borrow_mut();
            let cur = shown;
            let changed = a.shown.as_ref().map(|(b, f)| (b != cur, *f != flipped));
            match changed {
                Some((true, false)) => {
                    let slide = self.board.animate && !cx.reduce_motion();
                    // Live games have sounds of their own, and a TV wall would never be quiet.
                    let loud = !matches!(self.screen, Screen::Play | Screen::Watch) && self.pref("board.sound") != Some("off");
                    let found = a.shown.as_ref().filter(|_| slide || loud).and_then(|(old, _)| find_slides(old, cur));
                    if loud && found.is_some() {
                        if a.heard.is_none_or(|h| now - h > QUIET) {
                            let check = pieces.is_none() && pos.is_check();
                            if let Some((old, _)) = &a.shown {
                                play_view::play_file(move_sound(old, cur, check));
                            }
                        }
                        a.heard = Some(now);
                    }
                    match found.filter(|_| slide) {
                        Some((mut sl, fa)) => {
                            let dropped = a.dropped;
                            sl.retain(|s| dropped != Some((s.from, s.to)));
                            a.slides = sl;
                            a.fading = fa;
                            a.start = Some(now);
                        }
                        None => {
                            a.slides.clear();
                            a.fading.clear();
                            a.start = None;
                        }
                    }
                    a.dropped = None;
                    a.shown = Some((cur.clone(), flipped));
                }
                Some((_, true)) | None => {
                    a.slides.clear();
                    a.fading.clear();
                    a.start = None;
                    a.shown = Some((cur.clone(), flipped));
                }
                Some((false, false)) => {}
            }
            let t = a.start.map(|st| (now - st).as_secs_f32() / SLIDE.as_secs_f32()).unwrap_or(1.0);
            if t >= 1.0 {
                a.slides.clear();
                a.fading.clear();
                a.start = None;
            }
            (a.slides.clone(), a.fading.clone(), ease_out(t.min(1.0)))
        };
        let active = input.filter(|k| self.board_source(*k).is_some());
        let selected = active.and(self.board.selected);
        if let Some(sel) = selected {
            board = board.child(at(sel).bg(skin.sel_color()));
        }

        if coords.unwrap_or(self.board.coords) {
            for i in 0..8u32 {
                let rank = if flipped { i + 1 } else { 8 - i };
                let file = (b'a' + if flipped { 7 - i } else { i } as u8) as char;
                let color = |light: bool| rgb(if light { skin.coord_light } else { skin.coord_dark });
                let text = |t: String, light: bool| {
                    div()
                        .absolute()
                        .text_size(u((s * 0.15).max(9.0)))
                        .font_family(skin.coord_font())
                        .font_weight(if skin.pixel { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                        .text_color(color(light))
                        .child(t)
                };
                // Square colours: (row + col) even is light; the text uses the other square's colour.
                board = board.child(text(rank.to_string(), i % 2 == 0).top(u(i as f32 * s + 3.0)).left(u(5.)));
                board = board.child(text(file.to_string(), (7 + i) % 2 == 0).bottom(u(2.)).left(u(i as f32 * s + s - 14.0)));
            }
        }

        let dragging = self.board.drag.as_ref().filter(|d| d.moved && Some(d.kind) == active);
        let pad = s * 0.02;
        let piece_at = |p: Piece, x: f32, y: f32| {
            img(skins::piece_image(&skin, p.role, p.color, s - 2.0 * pad))
                .absolute()
                .left(u(x + pad))
                .top(u(y + pad))
                .size(u(s - 2.0 * pad))
        };
        for (sq, p) in &fading {
            let (x, y) = square_xy(*sq, flipped, s);
            board = board.child(piece_at(*p, x, y).opacity(1.0 - t));
        }
        for sq in Square::ALL {
            let Some(p) = shown.piece_at(sq) else { continue };
            if slides.iter().any(|m| m.to == sq) {
                continue;
            }
            let ghost = dragging.is_some_and(|d| d.from == sq);
            board = board.child(
                at(sq).child(
                    img(skins::piece_image(&skin, p.role, p.color, s - 2.0 * pad))
                        .absolute()
                        .top(u(pad))
                        .left(u(pad))
                        .size(u(s - 2.0 * pad))
                        .when(ghost, |i| i.opacity(0.3)),
                ),
            );
        }

        for m in &slides {
            let (x1, y1) = square_xy(m.from, flipped, s);
            let (x2, y2) = square_xy(m.to, flipped, s);
            board = board.child(piece_at(m.piece, x1 + (x2 - x1) * t, y1 + (y2 - y1) * t));
        }
        if !slides.is_empty() {
            // Keeps frames coming until the slide ends.
            board = board.child(canvas(|_, _, _| {}, |_, _, window, _| window.request_animation_frame()).size_0());
        }

        // Legal targets of the selected piece.
        if let (Some(kind), Some(from), true) = (active, selected, self.board.dots) {
            for (t, capture) in self.board_targets(kind, from) {
                let mark = match skin.dot {
                    skins::Dot::Square(c) => div().size(u(s * 0.25)).bg(rgb(c)),
                    skins::Dot::Ring(c) => {
                        if capture {
                            div().size(u(s * 0.88)).rounded_full().border(u(2.)).border_color(rgb(c))
                        } else {
                            div().size(u(s * 0.22)).rounded_full().border(u(2.)).border_color(rgb(c))
                        }
                    }
                    skins::Dot::Fill(c, a) => {
                        if capture {
                            div().size(u(s * 0.86)).rounded_full().border(u(s * 0.08)).border_color(hex_alpha(c, a))
                        } else {
                            div().size(u(s * 0.3)).rounded_full().bg(hex_alpha(c, a))
                        }
                    }
                };
                board = board.child(at(t).flex().items_center().justify_center().child(mark));
            }
        }

        // Arrows on a canvas above the pieces.
        let mut all_arrows: Vec<(Square, Square, Hsla)> = arrows.iter().map(|a| (a.from, a.to, a.color)).collect();
        if own_marks {
            for (a, b, c) in &self.board.arrows {
                all_arrows.push((*a, *b, mark_color(MARK_COLORS[*c as usize].0)));
            }
        }
        if let Some(r) = &self.board.rdrag {
            if let Some(to) = r.to.filter(|t| *t != r.from) {
                all_arrows.push((r.from, to, mark_color(MARK_COLORS[r.color as usize].0)));
            }
        }
        let arrow_data: Vec<(f32, f32, f32, f32, Hsla)> = all_arrows
            .iter()
            .map(|&(from, to, color)| {
                let (x1, y1) = square_xy(from, flipped, s);
                let (x2, y2) = square_xy(to, flipped, s);
                (x1 + s / 2.0, y1 + s / 2.0, x2 + s / 2.0, y2 + s / 2.0, color)
            })
            .collect();
        board = board.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let o = bounds.origin;
                    for &(x1, y1, x2, y2, color) in &arrow_data {
                        paint_arrow(window, color, o, s, x1, y1, x2, y2);
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size(u(size)),
        );

        // Input layer: remembers where the squares are and takes presses.
        // The right button draws arrows on every board; the left one clears them.
        {
            let cell = self.board.bounds.clone();
            let can_move = active.is_some();
            board = board.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(u(size))
                    .when(can_move, |d| d.cursor_pointer())
                    .child(
                        canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size(u(size)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |t, ev: &MouseDownEvent, _, cx| {
                            if t.board.clear_marks() {
                                cx.notify();
                            }
                            if let Some(kind) = input {
                                t.board_down(kind, ev.position, cx);
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, ev: &MouseDownEvent, _, cx| t.board_right_down(ev, flipped, cx)),
                    ),
            );
        }

        // Promotion choice.
        if let (Some((kind, _, _)), Some(k)) = (self.board.promo, active) {
            if kind == k {
                let me = self.board_source(kind).map(|(_, c)| c).unwrap_or(Color::White);
                let mut pick = div()
                    .flex()
                    .gap(u(8.))
                    .p(u(12.))
                    .rounded(rad(14.))
                    .bg(rgb(th().surface))
                    .border(bw())
                    .border_color(rgb(th().brass))
                    .shadow(soft_shadow(10., 30., 0.6));
                for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight] {
                    pick = pick.child(
                        div()
                            .id(SharedString::from(format!("promo-{role:?}")))
                            .size(u(s))
                            .rounded(rad(10.))
                            .cursor_pointer()
                            .hover(|st| st.bg(rgb(th().raised)))
                            .child(img(skins::piece_image(&skin, role, me, s)).size(u(s)))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.board_promote(role, cx))),
                    );
                }
                board = board.child(
                    div()
                        .id("promo-backdrop")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size(u(size))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hex_alpha(th().bg, 0.45))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                            t.board.promo = None;
                            cx.notify()
                        }))
                        .child(pick),
                );
            }
        }

        // The frame, badge and dragged piece sit on a wrapper so nothing clips them.
        let mut wrap = div()
            .relative()
            .size(u(8.0 * outer_s))
            .flex_shrink_0()
            .rounded(rad(if skin.frame.is_some() { 6. } else { 10. }))
            .shadow(soft_shadow(14., 40., 0.55))
            .when_some(skin.frame, |w, f| w.bg(rgb(f)).p(u(fp)))
            .child(board);
        if let Some((sq, class)) = badge_at {
            let (x, y) = square_xy(sq, flipped, s);
            let bs = (s * 0.4).max(22.0);
            wrap = wrap.child(
                div()
                    .absolute()
                    .left(u(fp + (x + s - bs * 0.72).min(8.0 * s - bs * 0.8) - 2.0))
                    .top(u(fp + (y - bs * 0.28).max(-bs * 0.2) - 2.0))
                    .p(u(2.))
                    .rounded_full()
                    .bg(rgb(th().bg))
                    .shadow(soft_shadow(2., 6., 0.5))
                    .child(badge(class, bs)),
            );
        }
        if let (Some(d), Some(b)) = (dragging, self.board.bounds.get()) {
            if let Some(p) = pos.board().piece_at(d.from) {
                let k = ui_scale();
                let big = s * 1.08;
                let (rx, ry): (f32, f32) = ((d.pos.x - b.origin.x).into(), (d.pos.y - b.origin.y).into());
                wrap = wrap.child(
                    img(skins::piece_image(&skin, p.role, p.color, big))
                        .absolute()
                        .left(px(rx + fp * k - big * k / 2.0))
                        .top(px(ry + fp * k - big * k / 2.0))
                        .size(u(big)),
                );
            }
        }
        wrap
    }
}

/// An arrow from one square centre to another, as a filled shape. Knight jumps
/// bend once, like the knight walks: the long leg first.
#[allow(clippy::too_many_arguments)]
fn paint_arrow(window: &mut Window, color: Hsla, o: Point<Pixels>, s: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> Option<()> {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let (fx, fy) = ((dx / s).round().abs(), (dy / s).round().abs());
    let knight = (fx == 1.0 && fy == 2.0) || (fx == 2.0 && fy == 1.0);
    let corner = knight.then(|| if fy > fx { (x1, y2) } else { (x2, y1) });
    let shaft = s * 0.085;
    let head_w = s * 0.26;
    let head_l = s * 0.36;
    let unit = |ax: f32, ay: f32, bx: f32, by: f32| {
        let l = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
        (l >= 1.0).then(|| ((bx - ax) / l, (by - ay) / l))
    };
    let p = |x: f32, y: f32| point(o.x + u(x), o.y + u(y));
    let mut b = PathBuilder::fill();
    // The last leg, and where the shaft starts.
    let (lx, ly) = corner.unwrap_or((x1, y1));
    let (ux, uy) = unit(lx, ly, x2, y2)?;
    let (nx, ny) = (-uy, ux);
    let tx = x2 + ux * s * 0.08;
    let ty = y2 + uy * s * 0.08;
    let bx = tx - ux * head_l;
    let by = ty - uy * head_l;
    match corner {
        None => {
            let sx = x1 + ux * s * 0.22;
            let sy = y1 + uy * s * 0.22;
            b.move_to(p(sx + nx * shaft, sy + ny * shaft));
        }
        Some((cx_, cy_)) => {
            let (vx, vy) = unit(x1, y1, cx_, cy_)?;
            let (mx, my) = (-vy, vx);
            let (sx, sy) = (x1 + vx * s * 0.22, y1 + vy * s * 0.22);
            b.move_to(p(sx + mx * shaft, sy + my * shaft));
            b.line_to(p(cx_ + (mx + nx) * shaft, cy_ + (my + ny) * shaft));
        }
    }
    b.line_to(p(bx + nx * shaft, by + ny * shaft));
    b.line_to(p(bx + nx * head_w, by + ny * head_w));
    b.line_to(p(tx, ty));
    b.line_to(p(bx - nx * head_w, by - ny * head_w));
    b.line_to(p(bx - nx * shaft, by - ny * shaft));
    match corner {
        None => {
            let sx = x1 + ux * s * 0.22;
            let sy = y1 + uy * s * 0.22;
            b.line_to(p(sx - nx * shaft, sy - ny * shaft));
        }
        Some((cx_, cy_)) => {
            let (vx, vy) = unit(x1, y1, cx_, cy_)?;
            let (mx, my) = (-vy, vx);
            let (sx, sy) = (x1 + vx * s * 0.22, y1 + vy * s * 0.22);
            b.line_to(p(cx_ - (mx + nx) * shaft, cy_ - (my + ny) * shaft));
            b.line_to(p(sx - mx * shaft, sy - my * shaft));
        }
    }
    b.close();
    window.paint_path(b.build().ok()?, color);
    Some(())
}

/// A small, non-interactive board for previews (skin cards, the daily puzzle).
pub(super) fn mini_board(skin: &skins::Skin, pos: &Chess, flipped: bool, size: f32) -> gpui::Div {
    let s = size / 8.0;
    let mut b = div()
        .relative()
        .size(u(size))
        .flex_shrink_0()
        .rounded(rad(6.))
        .overflow_hidden()
        .child(img(skins::board_image(skin, size)).absolute().top_0().left_0().size(u(size)));
    for sq in Square::ALL {
        if let Some(p) = pos.board().piece_at(sq) {
            let (x, y) = square_xy(sq, flipped, s);
            b = b.child(
                img(skins::piece_image(skin, p.role, p.color, s))
                    .absolute()
                    .left(u(x))
                    .top(u(y))
                    .size(u(s)),
            );
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::{Chess, Position, san::San};

    fn after(sans: &[&str]) -> Chess {
        let mut p = Chess::default();
        for s in sans {
            let m = s.parse::<San>().unwrap().to_move(&p).unwrap();
            p = p.play(m).unwrap();
        }
        p
    }

    #[test]
    fn one_move_slides_one_piece() {
        let (a, b) = (after(&[]), after(&["e4"]));
        let (sl, fa) = find_slides(a.board(), b.board()).unwrap();
        assert_eq!(sl.len(), 1);
        assert_eq!((sl[0].from, sl[0].to), (Square::E2, Square::E4));
        assert!(fa.is_empty());
    }

    #[test]
    fn capture_fades_the_taken_piece() {
        let (a, b) = (after(&["e4", "d5"]), after(&["e4", "d5", "exd5"]));
        let (sl, fa) = find_slides(a.board(), b.board()).unwrap();
        assert_eq!((sl[0].from, sl[0].to), (Square::E4, Square::D5));
        assert_eq!(fa.len(), 1);
        assert_eq!(fa[0].0, Square::D5);
    }

    #[test]
    fn castling_slides_king_and_rook() {
        let pre = ["e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5"];
        let a = after(&pre);
        let mut all = pre.to_vec();
        all.push("O-O");
        let (sl, _) = find_slides(a.board(), after(&all).board()).unwrap();
        assert_eq!(sl.len(), 2);
    }

    #[test]
    fn en_passant_fades_the_pawn_beside() {
        let a = after(&["e4", "a6", "e5", "d5"]);
        let b = after(&["e4", "a6", "e5", "d5", "exd6"]);
        let (sl, fa) = find_slides(a.board(), b.board()).unwrap();
        assert_eq!((sl[0].from, sl[0].to), (Square::E5, Square::D6));
        assert_eq!(fa, vec![(Square::D5, Piece { color: Color::Black, role: Role::Pawn })]);
    }

    #[test]
    fn unrelated_position_does_not_slide() {
        let a = Chess::default();
        let b: Chess = "8/8/8/4k3/8/8/8/4K2Q w - - 0 1"
            .parse::<shakmaty::fen::Fen>()
            .unwrap()
            .into_position(shakmaty::CastlingMode::Standard)
            .unwrap();
        assert!(find_slides(a.board(), b.board()).is_none());
    }
}
