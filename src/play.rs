//! State of a live Lichess game, without any UI: the position, legal moves, clocks and result.

use crate::games::{self, Source};
use crate::li_play::GameExtra;
use crate::lichess::{self, GameFull, GameState, Side};
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, FromSetup, Move, Position, PositionError, Role, Square};
use std::time::Instant;

/// What a sound in the game means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Move,
    Capture,
    Check,
    Start,
    End,
    LowTime,
}

pub struct LiveGame {
    pub id: String,
    pub me: Color,
    pub white: Side,
    pub black: Side,
    pub rated: bool,
    pub speed: String,
    /// Starting time and increment in milliseconds.
    pub clock: Option<(u64, u64)>,
    /// positions[0] is the start, positions[i+1] is after moves[i].
    pub positions: Vec<Chess>,
    pub moves: Vec<Move>,
    pub sans: Vec<String>,
    /// Time left after each move, for the review. None when a move arrived together with another.
    clocks: Vec<Option<u64>>,
    pub wtime_ms: u64,
    pub btime_ms: u64,
    /// When the clock times above were received.
    pub clock_at: Instant,
    pub status: String,
    pub winner: Option<Color>,
    /// Which side is offering a draw right now.
    pub draw_offer: Option<Color>,
    /// Seconds until a win can be claimed, while the opponent is away.
    pub opponent_gone: Option<(u64, Instant)>,
    /// Set when the game's variant cannot be played on this board.
    pub unsupported: bool,
    /// "standard", "chess960" or "fromPosition".
    pub variant: String,
    /// The start position and how castling is written.
    pub start: Chess,
    pub mode: CastlingMode,
    /// The start position as FEN, when it is not the normal one.
    pub initial_fen: Option<String>,
    /// Set for arena tournament games.
    pub tournament_id: Option<String>,
    /// Days per move, for correspondence games.
    pub days: Option<u32>,
    /// Which side is proposing a takeback right now.
    pub takeback: Option<Color>,
}

impl LiveGame {
    pub fn new(full: GameFull, extra: &GameExtra, me_name: &str) -> LiveGame {
        let me = if full.white.name.eq_ignore_ascii_case(me_name) { Color::White } else { Color::Black };
        let mode = if extra.variant == "chess960" { CastlingMode::Chess960 } else { CastlingMode::Standard };
        let variant_ok = crate::li_play::variant_supported(&extra.variant);
        let start = match &extra.initial_fen {
            None => Some(Chess::default()),
            Some(f) => f
                .parse::<Fen>()
                .ok()
                .and_then(|fen| fen.into_position(mode).or_else(PositionError::ignore_invalid_castling_rights).ok()),
        };
        // A custom start that we could not read is not played here either.
        let unsupported = !variant_ok || start.is_none() || (!full.standard_start && extra.initial_fen.is_none());
        let start = start.unwrap_or_default();
        let mut g = LiveGame {
            id: full.id,
            me,
            white: full.white,
            black: full.black,
            rated: full.rated,
            speed: full.speed,
            clock: full.clock,
            positions: vec![start.clone()],
            moves: Vec::new(),
            sans: Vec::new(),
            clocks: Vec::new(),
            wtime_ms: 0,
            btime_ms: 0,
            clock_at: Instant::now(),
            status: String::new(),
            winner: None,
            draw_offer: None,
            opponent_gone: None,
            unsupported,
            variant: if extra.variant.is_empty() { "standard".into() } else { extra.variant.clone() },
            start,
            mode,
            initial_fen: extra.initial_fen.clone(),
            tournament_id: extra.tournament_id.clone(),
            days: extra.days,
            takeback: None,
        };
        g.apply(full.state);
        g
    }

    /// Take a new state from Lichess. Replays the move list from the start, which is cheap
    /// and always matches the server.
    pub fn apply(&mut self, st: GameState) {
        let mut pos = self.start.clone();
        let mut positions = vec![pos.clone()];
        let mut moves = Vec::new();
        let mut sans = Vec::new();
        for uci in st.moves.split_whitespace() {
            let Ok(u) = uci.parse::<UciMove>() else { break };
            let Ok(m) = u.to_move(&pos) else { break };
            sans.push(SanPlus::from_move(pos.clone(), m).to_string());
            pos.play_unchecked(m);
            moves.push(m);
            positions.push(pos.clone());
        }
        // A takeback shortens the list; a newly arrived move belongs to the side that just moved.
        let known = moves.iter().zip(&self.moves).take_while(|(a, b)| a == b).count();
        self.clocks.truncate(known);
        self.clocks.resize(moves.len(), None);
        if let Some(last) = self.clocks.last_mut().filter(|c| c.is_none() && self.clock.is_some()) {
            *last = Some(if pos.turn() == Color::White { st.btime_ms } else { st.wtime_ms });
        }
        self.positions = positions;
        self.moves = moves;
        self.sans = sans;
        self.wtime_ms = st.wtime_ms;
        self.btime_ms = st.btime_ms;
        self.clock_at = Instant::now();
        self.status = st.status;
        self.winner = st.winner;
        self.draw_offer = if st.wdraw {
            Some(Color::White)
        } else if st.bdraw {
            Some(Color::Black)
        } else {
            None
        };
    }

    pub fn position(&self) -> &Chess {
        self.positions.last().expect("start position")
    }

    pub fn turn(&self) -> Color {
        self.position().turn()
    }

    pub fn is_over(&self) -> bool {
        !matches!(self.status.as_str(), "" | "created" | "started")
    }

    pub fn my_turn(&self) -> bool {
        !self.is_over() && self.turn() == self.me
    }

    /// Lichess lets either side abort until both have moved.
    pub fn can_abort(&self) -> bool {
        !self.is_over() && self.moves.len() < 2
    }

    pub fn opponent_side(&self) -> &Side {
        if self.me == Color::White { &self.black } else { &self.white }
    }

    pub fn against_computer(&self) -> bool {
        self.opponent_side().ai_level.is_some()
    }

    /// Legal moves of the piece on `from`, when it is the user's turn.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn moves_from(&self, from: Square) -> Vec<Move> {
        if !self.my_turn() {
            return Vec::new();
        }
        self.position().legal_moves().into_iter().filter(|m| m.from() == Some(from)).collect()
    }

    /// The legal move from `from` to `to` (several when it is a promotion).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn find_move(&self, from: Square, to: Square, promotion: Option<Role>) -> Option<Move> {
        self.moves_from(from)
            .into_iter()
            .find(|m| m.to() == to && m.promotion() == promotion)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_promotion(&self, from: Square, to: Square) -> bool {
        self.moves_from(from).iter().any(|m| m.to() == to && m.promotion().is_some())
    }

    /// The move in the form Lichess expects, e.g. "e1g1" for short castling
    /// (king takes rook in Chess960).
    pub fn uci(&self, m: Move) -> String {
        m.to_uci(self.mode).to_string()
    }

    /// Correspondence (or unlimited) game: no clock ticking.
    pub fn is_correspondence(&self) -> bool {
        self.clock.is_none()
    }

    /// The current position has been on the board three times: a draw can be claimed.
    pub fn threefold(&self) -> bool {
        let key = |p: &Chess| (p.board().clone(), p.turn(), p.castles().castling_rights(), p.ep_square(EnPassantMode::Legal));
        let now = key(self.position());
        self.positions.iter().filter(|p| key(p) == now).count() >= 3
    }

    /// The position to pick a premove in: as if it were the user's turn now.
    /// Pieces giving check can't be premoved (such a position can't exist with the user to move).
    pub fn premove_position(&self) -> Option<Chess> {
        if self.is_over() || self.unsupported || self.turn() == self.me {
            return None;
        }
        let pos = self.position();
        let mut setup = pos.to_setup(EnPassantMode::Legal);
        setup.turn = self.me;
        setup.ep_square = None;
        for sq in pos.checkers() {
            setup.board.discard_piece_at(sq);
        }
        Chess::from_setup(setup, self.mode).or_else(PositionError::ignore_impossible_check).ok()
    }

    /// The legal move now that matches a premove, if it is the user's turn and the move works.
    pub fn premove_now(&self, pm: Move) -> Option<Move> {
        if !self.my_turn() {
            return None;
        }
        self.position()
            .legal_moves()
            .into_iter()
            .find(|m| m.from() == pm.from() && m.to() == pm.to() && m.promotion() == pm.promotion())
    }

    /// The sound for the last move on the board.
    pub fn last_move_sound(&self) -> Sound {
        if self.position().is_check() {
            Sound::Check
        } else if self.moves.last().is_some_and(|m| m.is_capture()) {
            Sound::Capture
        } else {
            Sound::Move
        }
    }

    /// Little time left on `color`'s clock: under a tenth of the start time, between 10 and 30 s.
    pub fn low_time(&self, color: Color, now: Instant) -> bool {
        let Some((initial, _)) = self.clock else { return false };
        let limit = (initial / 10).clamp(10_000, 30_000);
        !self.is_over() && self.time_left(color, now) < limit
    }

    /// Show a move right away, before Lichess confirms it.
    pub fn play_local(&mut self, m: Move) {
        let pos = self.position().clone();
        // Charge the mover's thinking time now, so the clocks don't jump until the server answers.
        let now = Instant::now();
        let left = self.time_left(pos.turn(), now);
        match pos.turn() {
            Color::White => self.wtime_ms = left,
            Color::Black => self.btime_ms = left,
        }
        self.clock_at = now;
        self.sans.push(SanPlus::from_move(pos.clone(), m).to_string());
        let mut next = pos;
        next.play_unchecked(m);
        self.moves.push(m);
        self.positions.push(next);
    }

    /// Lichess starts the clocks after both players have made their first move.
    fn clock_running(&self) -> bool {
        self.clock.is_some() && !self.is_over() && self.moves.len() >= 2
    }

    /// Time left for `color` in milliseconds, counting down live for the side to move.
    pub fn time_left(&self, color: Color, now: Instant) -> u64 {
        let base = if color == Color::White { self.wtime_ms } else { self.btime_ms };
        if self.clock_running() && self.turn() == color {
            base.saturating_sub(now.saturating_duration_since(self.clock_at).as_millis() as u64)
        } else {
            base
        }
    }

    /// The result in a few words, from the user's point of view.
    pub fn result_text(&self) -> String {
        let reason = lichess::status_words(&self.status);
        match (self.status.as_str(), self.winner) {
            ("aborted", _) => "Game aborted".into(),
            ("noStart", _) => "Game cancelled: nobody moved".into(),
            (_, Some(w)) if w == self.me => format!("You won by {reason}"),
            (_, Some(_)) => format!("You lost by {reason}"),
            ("stalemate", None) => "Draw by stalemate".into(),
            ("draw", None) => "Draw".into(),
            (_, None) => format!("Draw by {reason}"),
        }
    }

    /// Whether the finished game has moves worth reviewing.
    pub fn reviewable(&self) -> bool {
        // The review screen reads games from the normal start only.
        self.is_over()
            && !self.moves.is_empty()
            && self.initial_fen.is_none()
            && !matches!(self.status.as_str(), "aborted" | "noStart")
    }

    /// The finished game as a record for the review screen.
    pub fn to_game(&self) -> games::Game {
        let result = match self.winner {
            Some(Color::White) => "1-0",
            Some(Color::Black) => "0-1",
            None => "1/2-1/2",
        };
        let mut movetext = String::new();
        for (i, san) in self.sans.iter().enumerate() {
            if i % 2 == 0 {
                movetext.push_str(&format!("{}. ", i / 2 + 1));
            }
            movetext.push_str(san);
            if let Some(Some(ms)) = self.clocks.get(i) {
                let s = ms / 1000;
                movetext.push_str(&format!(" {{ [%clk {}:{:02}:{:02}.{}] }}", s / 3600, s / 60 % 60, s % 60, ms % 1000 / 100));
            }
            movetext.push(' ');
        }
        let pgn = format!(
            "[Event \"Lichess game\"]\n[Site \"https://lichess.org/{}\"]\n[White \"{}\"]\n[Black \"{}\"]\n[Result \"{result}\"]\n{}{}\n{movetext}{result}\n",
            self.id,
            self.white.name,
            self.black.name,
            match self.clock {
                Some((base, inc)) => format!("[TimeControl \"{}+{}\"]\n", base / 1000, inc / 1000),
                None => String::new(),
            },
            match &self.initial_fen {
                Some(f) => format!(
                    "[Variant \"{}\"]\n[SetUp \"1\"]\n[FEN \"{f}\"]\n",
                    if self.variant == "chess960" { "Chess960" } else { "From Position" }
                ),
                None => String::new(),
            }
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        games::Game {
            source: Source::Lichess,
            id: format!("lichess{}", self.id),
            pgn,
            end_time: now,
            time_class: self.speed.clone(),
            white: games::Player { username: self.white.name.clone(), rating: self.white.rating },
            black: games::Player { username: self.black.name.clone(), rating: self.black.rating },
            winner: self.winner,
            end_reason: lichess::status_words(&self.status).to_string(),
        }
    }
}

/// Which position the board shows after an arrow key, as the number of moves played in it.
/// None is the live position, which new moves keep up to date.
pub fn browse(view: Option<usize>, key: &str, moves: usize) -> Option<usize> {
    let at = view.map_or(moves, |i| i.min(moves));
    let next = match key {
        "left" => at.saturating_sub(1),
        "right" => at + 1,
        "up" | "home" => 0,
        "down" | "end" => moves,
        _ => return view,
    };
    Some(next).filter(|&i| i < moves)
}

/// "4:05", or "0:09.3" in the last ten seconds.
pub fn format_clock(ms: u64) -> String {
    let secs = ms / 1000;
    if ms < 10_000 {
        format!("0:{:02}.{}", secs, (ms % 1000) / 100)
    } else if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lichess::{GameFull, GameState, Side};

    impl LiveGame {
        fn new_test(full: GameFull, me: &str) -> LiveGame {
            LiveGame::new(full, &GameExtra::default(), me)
        }
    }

    fn full(moves: &str) -> GameFull {
        GameFull {
            id: "abcd1234".into(),
            white: Side { name: "Me".into(), rating: 1500, ai_level: None },
            black: Side { name: "Lichess AI level 1".into(), rating: 0, ai_level: Some(1) },
            rated: false,
            speed: "blitz".into(),
            clock: Some((300_000, 3_000)),
            standard_start: true,
            state: GameState {
                moves: moves.into(),
                wtime_ms: 300_000,
                btime_ms: 300_000,
                status: "started".into(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn arrow_keys_step_back_through_the_game_and_return_to_it() {
        assert_eq!(browse(None, "left", 4), Some(3));
        assert_eq!(browse(Some(3), "left", 4), Some(2));
        assert_eq!(browse(Some(0), "left", 4), Some(0));
        assert_eq!(browse(Some(2), "right", 4), Some(3));
        assert_eq!(browse(Some(3), "right", 4), None);
        assert_eq!(browse(None, "right", 4), None);
        assert_eq!(browse(None, "up", 4), Some(0));
        assert_eq!(browse(Some(1), "down", 4), None);
        // No moves yet: there is nothing to look back at.
        assert_eq!(browse(None, "left", 0), None);
        // A new move from the opponent does not move the view.
        assert_eq!(browse(Some(2), "x", 5), Some(2));
    }

    #[test]
    fn replays_castling_en_passant_and_promotion() {
        // Short castling, en passant, then a pawn promotes on a8 with a capture.
        let g = LiveGame::new_test(
            full("e2e4 g8f6 g1f3 f6e4 f1c4 d7d5 e1g1 h7h6 b2b4 a7a5 b4b5 c7c5 b5c6 a8a7 c6b7 a7a6 b7c8q"),
            "me",
        );
        assert_eq!(g.me, Color::White);
        assert_eq!(g.moves.len(), 17);
        assert_eq!(g.sans[6], "O-O");
        assert_eq!(g.sans[12], "bxc6");
        assert!(g.sans[16].starts_with("bxc8=Q"));
        assert_eq!(g.uci(g.moves[6]), "e1g1");
        assert!(g.against_computer());
    }

    #[test]
    fn legal_targets_only_on_my_turn() {
        let g = LiveGame::new_test(full(""), "me");
        let targets: Vec<Square> = g.moves_from(Square::G1).iter().map(|m| m.to()).collect();
        assert_eq!(targets.len(), 2);
        assert!(targets.contains(&Square::F3) && targets.contains(&Square::H3));
        assert!(g.can_abort());
        let g2 = LiveGame::new_test(full("e2e4"), "me");
        assert!(g2.moves_from(Square::D2).is_empty(), "black to move");
    }

    #[test]
    fn promotion_needs_a_piece_choice() {
        let mut g = LiveGame::new_test(full("a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2"), "me");
        assert!(g.is_promotion(Square::B7, Square::A8));
        let m = g.find_move(Square::B7, Square::A8, Some(Role::Knight)).unwrap();
        assert_eq!(g.uci(m), "b7a8n");
        g.play_local(m);
        assert_eq!(g.sans.last().unwrap(), "bxa8=N");
        assert_eq!(g.turn(), Color::Black);
    }

    #[test]
    fn clock_counts_down_for_side_to_move_only() {
        let mut g = LiveGame::new_test(full("e2e4"), "me");
        let later = g.clock_at + std::time::Duration::from_millis(1500);
        assert_eq!(g.time_left(Color::Black, later), 300_000, "clocks start after both first moves");
        g.apply(GameState {
            moves: "e2e4 e7e5".into(),
            wtime_ms: 300_000,
            btime_ms: 299_000,
            status: "started".into(),
            ..Default::default()
        });
        let later = g.clock_at + std::time::Duration::from_millis(1500);
        assert_eq!(g.time_left(Color::White, later), 298_500);
        assert_eq!(g.time_left(Color::Black, later), 299_000);
        assert_eq!(format_clock(298_500), "4:58");
        assert_eq!(format_clock(9_340), "0:09.3");
    }

    #[test]
    fn finished_game_becomes_reviewable_record() {
        let mut g = LiveGame::new_test(full("f2f3 e7e5 g2g4"), "me");
        g.apply(GameState {
            moves: "f2f3 e7e5 g2g4 d8h4".into(),
            status: "mate".into(),
            winner: Some(Color::Black),
            ..Default::default()
        });
        assert!(g.is_over() && g.reviewable());
        assert_eq!(g.result_text(), "You lost by checkmate");
        let rec = g.to_game();
        assert_eq!(rec.id, "lichessabcd1234");
        assert_eq!(rec.outcome_for("me"), "loss");
        let parsed = crate::review::parse_pgn(&rec.pgn).unwrap();
        assert_eq!(parsed.moves.len(), 4);
    }

    #[test]
    fn chess960_start_and_castling() {
        let extra = GameExtra {
            variant: "chess960".into(),
            initial_fen: Some("bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w KQkq - 0 1".into()),
            ..Default::default()
        };
        let mut f = full("f1g1 e7e5");
        f.standard_start = false;
        let g = LiveGame::new(f, &extra, "me");
        assert!(!g.unsupported);
        assert_eq!(g.moves.len(), 2);
        assert_eq!(g.sans[0], "O-O");
        assert_eq!(g.uci(g.moves[0]), "f1g1", "king takes rook, as Lichess writes it");
        assert_eq!(g.position().board().role_at(Square::G1), Some(Role::King));
        assert_eq!(g.position().board().role_at(Square::F1), Some(Role::Rook));
        assert!(!g.reviewable());
        assert!(g.to_game().pgn.contains("[Variant \"Chess960\"]"));

        let other = GameExtra { variant: "atomic".into(), ..Default::default() };
        assert!(LiveGame::new(full(""), &other, "me").unsupported);
    }

    #[test]
    fn threefold_repetition_is_seen() {
        let g = LiveGame::new_test(full("g1f3 g8f6 f3g1 f6g8"), "me");
        assert!(!g.threefold());
        let g = LiveGame::new_test(full("g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8"), "me");
        assert!(g.threefold());
    }

    #[test]
    fn premoves_wait_for_my_turn() {
        let mut g = LiveGame::new_test(full("e2e4"), "me");
        assert!(!g.my_turn());
        let pre = g.premove_position().expect("premove board");
        assert_eq!(pre.turn(), Color::White);
        let pm = pre.legal_moves().into_iter().find(|m| m.from() == Some(Square::G1) && m.to() == Square::F3).unwrap();
        assert!(g.premove_now(pm).is_none(), "still Black's turn");
        g.apply(GameState { moves: "e2e4 e7e5".into(), status: "started".into(), ..Default::default() });
        assert!(g.premove_position().is_none());
        let m = g.premove_now(pm).expect("legal now");
        assert_eq!(g.uci(m), "g1f3");
        // A premove that became illegal is dropped.
        let pawn = pre.legal_moves().into_iter().find(|m| m.from() == Some(Square::E4) && m.to() == Square::E5).unwrap();
        assert!(g.premove_now(pawn).is_none());

        // The opponent in check: the checking piece sits out, the rest can premove.
        let g = LiveGame::new_test(full("e2e4 f7f6 d1h5"), "me");
        let pre = g.premove_position().expect("premove board while giving check");
        assert!(pre.legal_moves().iter().all(|m| m.from() != Some(Square::H5)));
        assert!(pre.legal_moves().iter().any(|m| m.from() == Some(Square::G1)));
    }

    #[test]
    fn sounds_and_low_time() {
        assert_eq!(LiveGame::new_test(full("e2e4"), "me").last_move_sound(), Sound::Move);
        assert_eq!(LiveGame::new_test(full("e2e4 d7d5 e4d5"), "me").last_move_sound(), Sound::Capture);
        assert_eq!(LiveGame::new_test(full("e2e4 f7f6 d1h5"), "me").last_move_sound(), Sound::Check);

        let mut g = LiveGame::new_test(full(""), "me");
        g.apply(GameState {
            moves: "e2e4 e7e5".into(),
            wtime_ms: 25_000,
            btime_ms: 200_000,
            status: "started".into(),
            ..Default::default()
        });
        let now = g.clock_at;
        assert!(g.low_time(Color::White, now), "under 30 s of a 5 minute game");
        assert!(!g.low_time(Color::Black, now));
        assert!(!g.is_correspondence());
    }
}
