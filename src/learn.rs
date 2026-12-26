//! The Learn section's content and rules: coordinate and board-vision drills, basic
//! checkmates, essential endgames and tactic motifs. No UI here, so it can be tested.
//!
//! The order follows what chess teachers recommend to newer players: board coordinates
//! first (to read notation and see the board), then the basic mates, the tactic motifs
//! (fork, pin, skewer, discovered attack, back rank) and king-and-pawn endgames, then
//! the two rook endgames every player meets (Lucena and Philidor).

use crate::engine::Eval;
use shakmaty::fen::Fen;
use shakmaty::{Board, CastlingMode, Chess, Color, File, FromSetup, Piece, Position, Rank, Role, Setup, Square, attacks};

// ---------------------------------------------------------------------------
// Random numbers (small and good enough for drills).
// ---------------------------------------------------------------------------

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1) ^ 0x9e37_79b9_7f4a_7c15)
    }

    pub fn from_time() -> Rng {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(7);
        Rng::new(t)
    }

    pub fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number in 0..n.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    pub fn coin(&mut self) -> bool {
        self.next() & 1 == 1
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

// ---------------------------------------------------------------------------
// Coordinates
// ---------------------------------------------------------------------------

/// Which part of the board the questions come from. Lichess's coordinate trainer
/// suggests starting with a few ranks; halves and the centre do the same here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    All,
    WhiteHalf,
    BlackHalf,
    Centre,
}

impl Area {
    pub const ALL: [Area; 4] = [Area::All, Area::WhiteHalf, Area::BlackHalf, Area::Centre];

    pub fn label(self) -> &'static str {
        match self {
            Area::All => "Whole board",
            Area::WhiteHalf => "Ranks 1–4",
            Area::BlackHalf => "Ranks 5–8",
            Area::Centre => "Centre",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Area::All => "all",
            Area::WhiteHalf => "white",
            Area::BlackHalf => "black",
            Area::Centre => "centre",
        }
    }

    pub fn from_key(k: &str) -> Area {
        Area::ALL.into_iter().find(|a| a.key() == k).unwrap_or(Area::All)
    }

    pub fn contains(self, sq: Square) -> bool {
        let (f, r) = (sq.file().to_u32(), sq.rank().to_u32());
        match self {
            Area::All => true,
            Area::WhiteHalf => r <= 3,
            Area::BlackHalf => r >= 4,
            Area::Centre => (2..=5).contains(&f) && (2..=5).contains(&r),
        }
    }

    pub fn squares(self) -> Vec<Square> {
        Square::ALL.into_iter().filter(|s| self.contains(*s)).collect()
    }
}

/// A random square in the area, never the previous one.
pub fn pick_square(rng: &mut Rng, area: Area, prev: Option<Square>) -> Square {
    let squares: Vec<Square> = area.squares().into_iter().filter(|s| Some(*s) != prev).collect();
    squares[rng.below(squares.len())]
}

/// Four squares, the answer among them once, shuffled. The wrong ones share the
/// answer's file or rank or sit next to it, so guessing by region does not work.
pub fn choices(rng: &mut Rng, answer: Square) -> [Square; 4] {
    let mut near: Vec<Square> = Square::ALL
        .into_iter()
        .filter(|s| *s != answer)
        .filter(|s| s.file() == answer.file() || s.rank() == answer.rank() || s.distance(answer) == 1)
        .collect();
    rng.shuffle(&mut near);
    let mut out = [answer, near[0], near[1], near[2]];
    rng.shuffle(&mut out);
    out
}

/// "e4", "E4", " e4 " → e4.
pub fn parse_square(text: &str) -> Option<Square> {
    let t = text.trim().to_ascii_lowercase();
    let b = t.as_bytes();
    if b.len() != 2 || !(b'a'..=b'h').contains(&b[0]) || !(b'1'..=b'8').contains(&b[1]) {
        return None;
    }
    Some(Square::from_coords(File::new((b[0] - b'a') as u32), Rank::new((b[1] - b'1') as u32)))
}

/// a1 is dark, h1 is light ("light on the right").
pub fn is_light(sq: Square) -> bool {
    (sq.file().to_u32() + sq.rank().to_u32()) % 2 == 1
}

// ---------------------------------------------------------------------------
// Knight routes
// ---------------------------------------------------------------------------

/// Fewest knight jumps from a to b.
pub fn knight_distance(a: Square, b: Square) -> u32 {
    let mut dist = [u32::MAX; 64];
    dist[a as usize] = 0;
    let mut queue = std::collections::VecDeque::from([a]);
    while let Some(s) = queue.pop_front() {
        if s == b {
            return dist[s as usize];
        }
        for t in attacks::knight_attacks(s) {
            if dist[t as usize] == u32::MAX {
                dist[t as usize] = dist[s as usize] + 1;
                queue.push_back(t);
            }
        }
    }
    u32::MAX
}

pub fn is_knight_jump(a: Square, b: Square) -> bool {
    attacks::knight_attacks(a).contains(b)
}

/// A start and a target 2 to 5 jumps apart.
pub fn knight_pair(rng: &mut Rng) -> (Square, Square) {
    loop {
        let a = Square::ALL[rng.below(64)];
        let b = Square::ALL[rng.below(64)];
        if (2..=5).contains(&knight_distance(a, b)) {
            return (a, b);
        }
    }
}

// ---------------------------------------------------------------------------
// Lessons played against Stockfish: basic checkmates and endgames
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Module {
    Checkmates,
    Endgames,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goal {
    /// Checkmate the lone king.
    Mate,
    /// Promote a pawn and keep the new queen (or checkmate).
    Promote,
    /// Hold the draw for this many of your moves, or reach a dead draw.
    Hold { moves: u32 },
    /// Capture the pawn before it promotes.
    Catch,
}

#[derive(Clone, Copy, Debug)]
pub enum Start {
    /// Random position: your king plus these pieces against a lone king.
    Random(&'static [Role]),
    /// One of these positions, possibly mirrored left to right. Your side moves first.
    Fens(&'static [&'static str]),
}

pub struct Lesson {
    pub id: &'static str,
    pub module: Module,
    pub title: &'static str,
    /// One line for the list.
    pub summary: &'static str,
    /// The technique, a few short steps.
    pub how: &'static [&'static str],
    pub goal: Goal,
    pub start: Start,
    /// Your moves for three stars and for two stars (Mate and Promote goals).
    pub stars: (u32, u32),
    /// Fewer pieces may be mirrored left-right without changing the lesson.
    pub mirror: bool,
}

/// After this many of your moves a winning lesson counts as failed (50-move rule).
pub const MOVE_LIMIT: u32 = 50;

pub static LESSONS: &[Lesson] = &[
    Lesson {
        id: "mate-kq",
        module: Module::Checkmates,
        title: "Queen and king",
        summary: "The first mate everyone learns.",
        how: &[
            "Use the queen like a fence: put it a knight's jump away from the king to shrink its box.",
            "Keep shrinking until the king is on the edge. Stop: don't take its last square away (stalemate).",
            "Walk your king up, then mate with the queen next to the enemy king, protected by yours.",
        ],
        goal: Goal::Mate,
        start: Start::Random(&[Role::Queen]),
        stars: (10, 16),
        mirror: false,
    },
    Lesson {
        id: "mate-2r",
        module: Module::Checkmates,
        title: "Two rooks: the ladder",
        summary: "Two rooks walk the king to the edge.",
        how: &[
            "One rook cuts off a rank, the other gives check on the next rank: the king must step back.",
            "Swap roles each move, like climbing a ladder, until the king is on the edge.",
            "If the king comes close to a rook, move that rook far away along its rank.",
        ],
        goal: Goal::Mate,
        start: Start::Random(&[Role::Rook, Role::Rook]),
        stars: (8, 13),
        mirror: false,
    },
    Lesson {
        id: "mate-kr",
        module: Module::Checkmates,
        title: "Rook and king",
        summary: "Needs the king's help: the box method.",
        how: &[
            "Use the rook to cut the king into a box, then make the box smaller.",
            "Bring your king up. When the kings face each other (opposition), check with the rook.",
            "If there's no useful rook move, make a waiting move with the rook along its line.",
        ],
        goal: Goal::Mate,
        start: Start::Random(&[Role::Rook]),
        stars: (16, 24),
        mirror: false,
    },
    Lesson {
        id: "mate-2b",
        module: Module::Checkmates,
        title: "Two bishops",
        summary: "Side by side, the bishops build a wall.",
        how: &[
            "Put the bishops next to each other: together they block a diagonal wall the king can't cross.",
            "Push the wall forward with your king's help, always keeping the bishops guarded or far away.",
            "Mate happens in a corner: one bishop checks while the other and your king take the escape squares.",
        ],
        goal: Goal::Mate,
        start: Start::Random(&[Role::Bishop, Role::Bishop]),
        stars: (19, 28),
        mirror: false,
    },
    Lesson {
        id: "eg-keysquares",
        module: Module::Endgames,
        title: "King and pawn: key squares",
        summary: "Get your king in front of the pawn.",
        how: &[
            "Lead with the king, not the pawn. The pawn follows later.",
            "Key squares: two ranks in front of the pawn (and beside). A king that reaches one wins.",
            "From the 6th rank, your king in front of the pawn wins whoever moves first.",
        ],
        goal: Goal::Promote,
        start: Start::Fens(&["4k3/8/3K4/4P3/8/8/8/8 w - - 0 1", "3k4/8/8/2KP4/8/8/8/8 w - - 0 1"]),
        stars: (6, 10),
        mirror: true,
    },
    Lesson {
        id: "eg-opposition",
        module: Module::Endgames,
        title: "The opposition",
        summary: "Kings face to face: whoever must move gives way.",
        how: &[
            "Kings on the same file with one square between them: the side NOT to move has the opposition.",
            "Take the opposition so the enemy king has to step aside, then walk past it.",
            "A pawn move can be a spare tempo to hand the move back to your opponent.",
        ],
        goal: Goal::Promote,
        start: Start::Fens(&["8/8/4k3/8/8/4K3/4P3/8 w - - 0 1", "8/8/3k4/8/8/3K4/3P4/8 w - - 0 1"]),
        stars: (12, 18),
        mirror: true,
    },
    Lesson {
        id: "eg-square",
        module: Module::Endgames,
        title: "The rule of the square",
        summary: "Can your king catch the pawn?",
        how: &[
            "Draw a square from the pawn to its promotion rank. If your king can step into it, it catches the pawn.",
            "Move straight toward the promotion square, diagonally if that keeps you inside the square.",
            "Capture the pawn to make it a draw.",
        ],
        goal: Goal::Catch,
        start: Start::Fens(&["8/8/8/4k2P/8/8/8/K7 b - - 0 1", "8/8/8/8/2k3P1/8/8/K7 b - - 0 1"]),
        stars: (4, 6),
        mirror: true,
    },
    Lesson {
        id: "eg-defend",
        module: Module::Endgames,
        title: "Defend: king against king and pawn",
        summary: "Stay in front of the pawn and keep the opposition.",
        how: &[
            "Put your king straight in front of the pawn, as far forward as you can.",
            "When the enemy king comes, face it (take the opposition).",
            "On the back rank, step straight back, never to the side: that leaves a stalemate draw.",
        ],
        goal: Goal::Hold { moves: 20 },
        start: Start::Fens(&["4k3/8/8/8/4P3/4K3/8/8 b - - 0 1", "3k4/8/8/8/3P4/3K4/8/8 b - - 0 1"]),
        stars: (0, 0),
        mirror: true,
    },
    Lesson {
        id: "eg-lucena",
        module: Module::Endgames,
        title: "Lucena: building a bridge",
        summary: "The winning method with rook and pawn against rook.",
        how: &[
            "First cut the enemy king off with a rook check along the file (Rd1+).",
            "Bring your rook to the 4th rank (Rd4): this is the bridge.",
            "Walk your king out; when the rook checks, block with your own rook on the 4th rank.",
        ],
        goal: Goal::Promote,
        start: Start::Fens(&["1K1k4/1P6/8/8/8/8/r7/2R5 w - - 0 1"]),
        stars: (10, 16),
        mirror: true,
    },
    Lesson {
        id: "eg-philidor",
        module: Module::Endgames,
        title: "Philidor: the safe draw",
        summary: "Defend rook against rook and pawn.",
        how: &[
            "Keep your rook on your 3rd rank (the 6th for Black) so the enemy king can't come forward.",
            "Wait with the rook along that rank. Keep your king in front of the pawn.",
            "Once the pawn moves forward, swing the rook behind and check from far away.",
        ],
        goal: Goal::Hold { moves: 25 },
        start: Start::Fens(&["4k3/7R/r7/4PK2/8/8/8/8 b - - 0 1"]),
        stars: (0, 0),
        mirror: true,
    },
];

pub fn lessons(module: Module) -> impl Iterator<Item = &'static Lesson> {
    LESSONS.iter().filter(move |l| l.module == module)
}

#[cfg(test)]
pub fn lesson(id: &str) -> Option<&'static Lesson> {
    LESSONS.iter().find(|l| l.id == id)
}

pub fn parse_fen(fen: &str) -> Option<Chess> {
    fen.parse::<Fen>().ok()?.into_position(CastlingMode::Standard).ok()
}

fn mirrored(pos: &Chess) -> Option<Chess> {
    let mut setup: Setup = pos.to_setup(shakmaty::EnPassantMode::Legal);
    setup.board.flip_horizontal();
    setup.castling_rights = shakmaty::Bitboard::EMPTY;
    setup.ep_square = None;
    Chess::from_setup(setup, CastlingMode::Standard).ok()
}

/// The lesson's start position and the side you play.
pub fn start_position(lesson: &Lesson, rng: &mut Rng) -> (Chess, Color) {
    let pos = match lesson.start {
        Start::Random(pieces) => random_mate_position(rng, pieces),
        Start::Fens(fens) => {
            let p = parse_fen(fens[rng.below(fens.len())]).expect("lesson FEN");
            if lesson.mirror && rng.coin() { mirrored(&p).unwrap_or(p) } else { p }
        }
    };
    let me = pos.turn();
    (pos, me)
}

/// White king plus `pieces` against the black king, White to move. The black king starts
/// away from the edge so there's something to do; bishops stand on different colours.
pub fn random_mate_position(rng: &mut Rng, pieces: &[Role]) -> Chess {
    loop {
        let mut board = Board::empty();
        let mut used: Vec<Square> = Vec::new();
        let place = |rng: &mut Rng, board: &mut Board, used: &mut Vec<Square>, piece: Piece| -> Square {
            loop {
                let s = Square::ALL[rng.below(64)];
                if !used.contains(&s) {
                    used.push(s);
                    board.set_piece_at(s, piece);
                    return s;
                }
            }
        };
        let bk = place(rng, &mut board, &mut used, Piece { color: Color::Black, role: Role::King });
        let wk = place(rng, &mut board, &mut used, Piece { color: Color::White, role: Role::King });
        let mut placed = Vec::new();
        for &r in pieces {
            placed.push((r, place(rng, &mut board, &mut used, Piece { color: Color::White, role: r })));
        }
        let (f, r) = (bk.file().to_u32(), bk.rank().to_u32());
        if !(2..=5).contains(&f) || !(2..=5).contains(&r) || bk.distance(wk) < 3 {
            continue;
        }
        let bishops: Vec<Square> = placed.iter().filter(|(r, _)| *r == Role::Bishop).map(|(_, s)| *s).collect();
        if bishops.len() == 2 && is_light(bishops[0]) == is_light(bishops[1]) {
            continue;
        }
        let mut setup = Setup::empty();
        setup.board = board;
        setup.turn = Color::White;
        let Ok(pos) = Chess::from_setup(setup, CastlingMode::Standard) else { continue };
        // Not already attacking a piece the black king could take next move after a bad move:
        // only require that no white piece stands next to the black king.
        if placed.iter().any(|(_, s)| s.distance(bk) <= 1) {
            continue;
        }
        if pos.is_game_over() {
            continue;
        }
        return pos;
    }
}

fn count(pos: &Chess, color: Color, role: Role) -> usize {
    (pos.board().by_color(color) & pos.board().by_role(role)).count()
}

/// How a lesson ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Success,
    Fail(String),
}

/// Checks a lesson after each move (yours or the engine's). `my_moves` counts your moves,
/// `start` is the start position, `eval` the engine's latest evaluation from White's view.
pub fn judge(goal: Goal, start: &Chess, pos: &Chess, me: Color, my_moves: u32, eval: Option<Eval>) -> Option<Outcome> {
    let them = !me;
    let fail = |s: &str| Some(Outcome::Fail(s.to_string()));
    if pos.is_checkmate() {
        return if pos.turn() == them {
            match goal {
                Goal::Mate | Goal::Promote => Some(Outcome::Success),
                // Mating the attacker while defending is even better.
                Goal::Hold { .. } | Goal::Catch => Some(Outcome::Success),
            }
        } else {
            fail("You were checkmated.")
        };
    }
    let my_eval = eval.map(|e| if me == Color::White { e } else { e.negate() });
    match goal {
        Goal::Mate => {
            if pos.is_stalemate() {
                return fail("Stalemate: the king had no move but wasn't in check. That's a draw.");
            }
            if pos.has_insufficient_material(me) {
                return fail("You lost the piece you needed to mate.");
            }
            if my_moves >= MOVE_LIMIT {
                return fail("50 moves without mate: that's a draw by the 50-move rule.");
            }
            None
        }
        Goal::Promote => {
            if pos.is_stalemate() {
                return fail("Stalemate: the defending king had no move. That's a draw.");
            }
            if pos.has_insufficient_material(me) {
                return fail("The pawn is gone: it's a draw now.");
            }
            if count(pos, me, Role::Pawn) < count(start, me, Role::Pawn) && pos.turn() == me {
                // The pawn promoted and the queen survived the reply, or the defender had to give
                // everything up for it.
                let bare_king = pos.board().by_color(them).count() == 1;
                let kept = [Role::Queen, Role::Rook].iter().any(|r| count(pos, me, *r) > count(start, me, *r));
                // The new piece can be traded for a rook and still leave a won ending: play on.
                let winning = matches!(my_eval, Some(Eval::Cp(c)) if c >= 150) || matches!(my_eval, Some(Eval::Mate(n)) if n > 0);
                return if kept || bare_king {
                    Some(Outcome::Success)
                } else if winning {
                    None
                } else {
                    fail("The pawn is gone: it's a draw now.")
                };
            }
            if let Some(Eval::Cp(cp)) = my_eval {
                if cp < 150 && pos.turn() == me {
                    return fail("That lets the win slip: Stockfish now sees a draw.");
                }
            }
            if my_moves >= MOVE_LIMIT {
                return fail("Too slow: 50 moves without promoting.");
            }
            None
        }
        Goal::Catch => {
            if count(pos, them, Role::Pawn) == 0 && count(pos, them, Role::Queen) == count(start, them, Role::Queen) {
                return Some(Outcome::Success);
            }
            // A new queen only counts once it has survived the reply.
            if pos.turn() == them && count(pos, them, Role::Queen) > count(start, them, Role::Queen) {
                return fail("The pawn promoted.");
            }
            None
        }
        Goal::Hold { moves } => {
            if pos.is_stalemate() || pos.is_insufficient_material() {
                return Some(Outcome::Success);
            }
            if pos.turn() == them && count(pos, them, Role::Queen) > count(start, them, Role::Queen) {
                return fail("The pawn promoted.");
            }
            if let Some(e) = my_eval {
                let lost = match e {
                    Eval::Mate(n) => n < 0,
                    Eval::Cp(cp) => cp < -400,
                    Eval::Over(_) => false,
                };
                if lost && pos.turn() == me {
                    return fail("Stockfish now sees a win for your opponent.");
                }
            }
            if my_moves >= moves && pos.turn() == me {
                return Some(Outcome::Success);
            }
            None
        }
    }
}

/// Stars for a finished lesson: by moves for winning goals, 3 for holding; each hint costs one.
pub fn stars(lesson: &Lesson, my_moves: u32, hints: u32) -> u32 {
    let base: u32 = match lesson.goal {
        Goal::Mate | Goal::Promote | Goal::Catch => {
            if my_moves <= lesson.stars.0 {
                3
            } else if my_moves <= lesson.stars.1 {
                2
            } else {
                1
            }
        }
        Goal::Hold { .. } => 3,
    };
    base.saturating_sub(hints).max(1)
}

// ---------------------------------------------------------------------------
// Tactic motifs
// ---------------------------------------------------------------------------

pub struct Motif {
    pub name: &'static str,
    pub idea: &'static str,
    /// Example position, White to move, and the move that shows the idea.
    pub fen: &'static str,
    pub from: Square,
    pub to: Square,
    /// Lichess puzzle theme to practise it.
    pub angle: &'static str,
}

pub static MOTIFS: &[Motif] = &[
    Motif {
        name: "Fork",
        idea: "One piece attacks two at once. Knights are the classic forkers: Nc7+ hits king and rook.",
        fen: "r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1",
        from: Square::D5,
        to: Square::C7,
        angle: "fork",
    },
    Motif {
        name: "Pin",
        idea: "A piece can't move without exposing something bigger behind it. Ba4 pins the knight to the king.",
        fen: "4k3/8/2n5/8/8/8/8/3BK3 w - - 0 1",
        from: Square::D1,
        to: Square::A4,
        angle: "pin",
    },
    Motif {
        name: "Skewer",
        idea: "A pin in reverse: attack the big piece, it moves, and you take the one behind. Bf3+ wins the queen.",
        fen: "q7/8/8/3k4/8/8/4B3/4K3 w - - 0 1",
        from: Square::E2,
        to: Square::F3,
        angle: "skewer",
    },
    Motif {
        name: "Discovered attack",
        idea: "Moving one piece uncovers an attack by another. Bxb7 takes the queen and the rook gives check.",
        fen: "4k3/1q6/8/8/4B3/8/8/4RK2 w - - 0 1",
        from: Square::E4,
        to: Square::B7,
        angle: "discoveredAttack",
    },
    Motif {
        name: "Back-rank mate",
        idea: "A king behind its own pawns has no air. Rd8 is mate: always check your back rank.",
        fen: "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
        from: Square::D1,
        to: Square::D8,
        angle: "backRankMate",
    },
    Motif {
        name: "Hanging piece",
        idea: "A piece nobody defends is free. Before every move ask: what's undefended, mine and theirs?",
        fen: "4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1",
        from: Square::D1,
        to: Square::D5,
        angle: "hangingPiece",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;

    #[test]
    fn areas_only_hold_their_squares() {
        let mut rng = Rng::new(3);
        for area in Area::ALL {
            for _ in 0..200 {
                assert!(area.contains(pick_square(&mut rng, area, None)));
            }
        }
        assert_eq!(Area::All.squares().len(), 64);
        assert_eq!(Area::WhiteHalf.squares().len(), 32);
        assert_eq!(Area::Centre.squares().len(), 16);
        assert!(Area::Centre.contains(Square::E4) && !Area::Centre.contains(Square::B4));
        assert_eq!(Area::from_key("black"), Area::BlackHalf);
        assert_eq!(Area::from_key("?"), Area::All);
    }

    #[test]
    fn a_square_never_repeats() {
        let mut rng = Rng::new(9);
        let mut prev = None;
        for _ in 0..500 {
            let s = pick_square(&mut rng, Area::Centre, prev);
            assert_ne!(Some(s), prev);
            prev = Some(s);
        }
    }

    #[test]
    fn choices_hold_the_answer_once() {
        let mut rng = Rng::new(5);
        for sq in Square::ALL {
            let c = choices(&mut rng, sq);
            assert_eq!(c.iter().filter(|s| **s == sq).count(), 1);
            for i in 0..4 {
                for j in i + 1..4 {
                    assert_ne!(c[i], c[j]);
                }
            }
        }
    }

    #[test]
    fn parses_square_names() {
        assert_eq!(parse_square("e4"), Some(Square::E4));
        assert_eq!(parse_square(" H8 "), Some(Square::H8));
        assert_eq!(parse_square("i1"), None);
        assert_eq!(parse_square("e9"), None);
        assert_eq!(parse_square("e"), None);
    }

    #[test]
    fn square_colours() {
        assert!(!is_light(Square::A1));
        assert!(is_light(Square::H1));
        assert!(is_light(Square::E4));
        assert!(!is_light(Square::D4));
        assert!(!is_light(Square::H8));
    }

    #[test]
    fn knight_distances() {
        assert_eq!(knight_distance(Square::A1, Square::A1), 0);
        assert_eq!(knight_distance(Square::G1, Square::F3), 1);
        assert_eq!(knight_distance(Square::A1, Square::H8), 6);
        assert_eq!(knight_distance(Square::A1, Square::B2), 4);
        let mut rng = Rng::new(11);
        for _ in 0..50 {
            let (a, b) = knight_pair(&mut rng);
            assert!((2..=5).contains(&knight_distance(a, b)));
        }
    }

    #[test]
    fn random_mates_are_playable() {
        let mut rng = Rng::new(21);
        for l in lessons(Module::Checkmates) {
            for _ in 0..40 {
                let (pos, me) = start_position(l, &mut rng);
                assert_eq!(me, Color::White);
                assert!(!pos.is_check() && !pos.is_game_over(), "{}", l.id);
                if let Start::Random(p) = l.start {
                    assert_eq!(pos.board().occupied().count(), p.len() + 2);
                }
            }
        }
    }

    #[test]
    fn lesson_positions_are_legal_both_ways() {
        for l in LESSONS {
            if let Start::Fens(fens) = l.start {
                for f in fens {
                    let p = parse_fen(f).unwrap_or_else(|| panic!("{}: {f}", l.id));
                    assert!(!p.is_game_over(), "{}", l.id);
                    if l.mirror {
                        let m = mirrored(&p).expect("mirror");
                        assert_eq!(m.turn(), p.turn());
                    }
                }
            }
        }
        assert!(lesson("mate-kq").is_some());
    }

    #[test]
    fn motifs_show_a_legal_move() {
        for m in MOTIFS {
            let p = parse_fen(m.fen).unwrap_or_else(|| panic!("{}", m.name));
            let uci: UciMove = format!("{}{}", m.from, m.to).parse().unwrap();
            assert!(uci.to_move(&p).is_ok(), "{}", m.name);
        }
    }

    fn play(pos: &Chess, uci: &str) -> Chess {
        let m = uci.parse::<UciMove>().unwrap().to_move(pos).unwrap();
        pos.clone().play(m).unwrap()
    }

    #[test]
    fn judges_mates_and_stalemates() {
        let start = parse_fen("7k/8/5K2/8/8/8/8/6Q1 w - - 0 1").unwrap();
        let mate = play(&start, "g1g7");
        assert_eq!(judge(Goal::Mate, &start, &mate, Color::White, 1, None), Some(Outcome::Success));
        let stale = play(&start, "g1g6");
        assert!(matches!(judge(Goal::Mate, &start, &stale, Color::White, 1, None), Some(Outcome::Fail(_))));
        let quiet = play(&start, "g1g2");
        assert_eq!(judge(Goal::Mate, &start, &quiet, Color::White, 1, None), None);
    }

    #[test]
    fn judges_promotion_and_catching() {
        let start = parse_fen("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let promoted = play(&start, "b7b8q");
        // Not yet: the opponent still replies.
        assert_eq!(judge(Goal::Promote, &start, &promoted, Color::White, 1, None), None);
        let reply = play(&promoted, "e8e7");
        assert_eq!(judge(Goal::Promote, &start, &reply, Color::White, 1, Some(Eval::Cp(900))), Some(Outcome::Success));

        let race = parse_fen("8/8/8/4k2P/8/8/8/K7 b - - 0 1").unwrap();
        let mut p = race.clone();
        for m in ["e5f6", "h5h6", "f6g6", "h6h7", "g6h7"] {
            p = play(&p, m);
        }
        assert_eq!(judge(Goal::Catch, &race, &p, Color::Black, 3, None), Some(Outcome::Success));
    }

    /// Stockfish plays both sides of every lesson: each must end in success.
    #[test]
    #[ignore = "needs Stockfish"]
    fn stockfish_completes_every_lesson() {
        let mut engine = crate::engine::Engine::start(1, 16).unwrap();
        let mut rng = Rng::new(77);
        for l in LESSONS {
            for _ in 0..2 {
                let (start, me) = start_position(l, &mut rng);
                let mut pos = start.clone();
                let mut my_moves = 0;
                let mut eval = None;
                let out = loop {
                    let fen = shakmaty::fen::Fen::from_position(&pos, shakmaty::EnPassantMode::Legal).to_string();
                    let lines = engine.analyse(&fen, pos.turn() == Color::White, 18, 300).unwrap();
                    eval = Some(lines[0].eval).filter(|_| pos.turn() != me).or(eval);
                    let m = lines[0].pv[0].parse::<UciMove>().unwrap().to_move(&pos).unwrap();
                    if pos.turn() == me {
                        my_moves += 1;
                    }
                    pos = pos.play(m).unwrap();
                    let e = if pos.turn() == me { eval } else { None };
                    if let Some(o) = judge(l.goal, &start, &pos, me, my_moves, e) {
                        break o;
                    }
                    assert!(my_moves < 80, "{} never ended", l.id);
                };
                assert_eq!(out, Outcome::Success, "{} from {}", l.id, shakmaty::fen::Fen::from_position(&start, shakmaty::EnPassantMode::Legal));
                eprintln!("{}: {} moves", l.id, my_moves);
            }
        }
    }

    #[test]
    fn stars_follow_moves_and_hints() {
        let l = lesson("mate-kq").unwrap();
        assert_eq!(stars(l, 8, 0), 3);
        assert_eq!(stars(l, 12, 0), 2);
        assert_eq!(stars(l, 30, 0), 1);
        assert_eq!(stars(l, 8, 1), 2);
        assert_eq!(stars(l, 8, 5), 1);
    }
}
