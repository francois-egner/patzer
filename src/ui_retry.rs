//! "Try again" on the review screen: find a better move than the one from the game, then play a
//! few moves on against Stockfish without throwing the position away.

use super::training_view::verdict_box;
use super::*;
use crate::mistakes::{self, CLOSE, win_for};
use crate::review::MoveReview;
use shakmaty::Move;
use shakmaty::san::SanPlus;
use std::sync::atomic::AtomicU64;

/// Moves of yours when playing on.
const PLAY_ON: u32 = 8;
/// A move that loses this much winning chance is taken back when playing on.
const SLIP: f64 = 10.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Asking,
    /// Stockfish is judging your move, or looking for its answer.
    Thinking,
    /// The better move is on the board.
    Found,
    /// Playing on, your move; how many are left.
    Playing(u32),
    Over,
}

pub(super) struct Retry {
    me: Color,
    /// Where your next try starts from.
    start: Chess,
    pos: Chess,
    last: Option<Move>,
    stage: Stage,
    misses: u32,
    /// Moves still to play when playing on.
    left: u32,
    hint: bool,
    note: Option<(bool, String)>,
    /// Your winning chance before your move, and the evaluation shown beside the board.
    win: f64,
    eval: Eval,
    /// Answers for another question are dropped.
    id: u64,
}

fn next_id() -> u64 {
    static ID: AtomicU64 = AtomicU64::new(1);
    ID.fetch_add(1, Ordering::Relaxed)
}

/// What a try is worth without asking Stockfish. None when it has to look.
fn known(m: Move, start: &Chess, game: &MoveReview) -> Option<bool> {
    let mut after = start.clone();
    after.play_unchecked(m);
    if after.is_checkmate() || game.best_line.first() == Some(&m) || game.second == Some(m) {
        return Some(true);
    }
    (m == game.mv).then_some(false)
}

fn standing(win: f64) -> &'static str {
    match win {
        80.0.. => "You are winning.",
        60.0..80.0 => "You are better.",
        40.0..60.0 => "The position is even.",
        20.0..40.0 => "You are worse, but still in the game.",
        _ => "You are losing.",
    }
}

impl ChessApp {
    fn retry(&mut self) -> Option<&mut Retry> {
        self.review.as_mut()?.retry.as_mut()
    }

    /// Whether the move on the board can be tried again.
    pub(super) fn can_retry(&self) -> bool {
        self.review.as_ref().is_some_and(|r| {
            r.cur > 0 && r.review.moves[r.cur - 1].class.is_error() && !r.review.moves[r.cur - 1].best_line.is_empty()
        }) && !self.play.in_running_game()
    }

    pub(super) fn retry_start(&mut self, cx: &mut Context<Self>) {
        if !self.can_retry() {
            return;
        }
        self.board.reset();
        let Some(r) = self.review.as_mut() else { return };
        let i = r.cur - 1;
        let (start, eval, me) = (r.review.positions[i].clone(), r.review.evals[i], r.review.moves[i].color);
        r.line_step = None;
        r.retry = Some(Retry {
            me,
            pos: start.clone(),
            start,
            last: i.checked_sub(1).map(|p| r.review.moves[p].mv),
            stage: Stage::Asking,
            misses: 0,
            left: PLAY_ON,
            hint: false,
            note: None,
            win: win_for(eval, me),
            eval,
            id: next_id(),
        });
        cx.notify();
    }

    /// Back to the game. Returns whether something was being tried.
    pub(super) fn retry_leave(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(r) = self.review.as_mut() else { return false };
        if r.retry.take().is_none() {
            return false;
        }
        self.board.reset();
        cx.notify();
        true
    }

    pub(super) fn retry_board_source(&self) -> Option<(Chess, Color)> {
        let x = self.review.as_ref()?.retry.as_ref()?;
        let open = matches!(x.stage, Stage::Asking | Stage::Playing(_)) && !self.play.in_running_game();
        open.then(|| (x.pos.clone(), x.me))
    }

    /// The position being tried, for "Play on from here".
    pub(super) fn retry_position(&self) -> Option<Chess> {
        Some(self.review.as_ref()?.retry.as_ref()?.pos.clone())
    }

    pub(super) fn retry_move(&mut self, m: Move, cx: &mut Context<Self>) {
        if self.retry_board_source().is_none() {
            return;
        }
        self.board.reset();
        let Some(r) = self.review.as_mut() else { return };
        let Some(x) = r.retry.as_mut() else { return };
        let playing = match x.stage {
            Stage::Playing(left) => Some(left),
            _ => None,
        };
        let known = if playing.is_none() { known(m, &x.start, &r.review.moves[r.cur - 1]) } else { None };
        x.pos.play_unchecked(m);
        x.last = Some(m);
        x.hint = false;
        x.note = None;
        x.stage = Stage::Thinking;
        x.id = next_id();
        cx.notify();
        let over = review::terminal_eval(&x.pos);
        match (known, over) {
            (Some(good), _) => return self.retry_judged(m, good, None, None),
            (None, Some(e)) => return self.retry_answered(m, playing, e, None),
            _ => {}
        }
        let (id, pos) = (x.id, x.pos.clone());
        self.ask_lines(&pos.clone(), 16, 900, cx, move |t, r, _| {
            if t.retry().is_none_or(|x| x.id != id) {
                return;
            }
            match r.ok().and_then(|l| l.into_iter().next()) {
                Some(l) => {
                    let answer = l.pv.first().and_then(|u| mistakes::parse_uci(&pos, u));
                    t.retry_answered(m, playing, l.eval, answer);
                }
                None => t.retry_back("Stockfish did not answer. Try the move again.".into()),
            }
        });
    }

    /// Stockfish looked at your move `m`; `answer` is the opponent's best reply.
    fn retry_answered(&mut self, m: Move, playing: Option<u32>, eval: Eval, answer: Option<Move>) {
        let Some(x) = self.retry() else { return };
        let win = win_for(eval, x.me);
        let Some(left) = playing else {
            let good = x.win - win < CLOSE;
            return self.retry_judged(m, good, Some(eval), answer);
        };
        let san = SanPlus::from_move(x.start.clone(), m).to_string();
        if x.win - win >= SLIP {
            let reply = answer.map(|a| format!(" after {}", SanPlus::from_move(x.pos.clone(), a))).unwrap_or_default();
            return self.retry_back(format!("{san} gives too much away{reply}. Try another move."));
        }
        x.eval = eval;
        x.win = win;
        if let Some(a) = answer {
            x.pos.play_unchecked(a);
            x.last = Some(a);
        }
        x.start = x.pos.clone();
        x.left = left - 1;
        x.stage = Stage::Playing(x.left);
        if x.pos.is_game_over() || left == 1 {
            x.stage = Stage::Over;
            x.note = Some(match x.pos.outcome().winner() {
                Some(w) if w == x.me => (true, "Checkmate. Well played!".into()),
                Some(_) => (false, "You were checkmated.".into()),
                None if x.pos.is_game_over() => (true, "The game ends in a draw.".into()),
                None => (true, format!("{PLAY_ON} moves without giving much away. {}", standing(win))),
            });
        }
    }

    /// The verdict on a try at the move from the game.
    fn retry_judged(&mut self, m: Move, good: bool, eval: Option<Eval>, answer: Option<Move>) {
        let Some(r) = self.review.as_mut() else { return };
        let game = &r.review.moves[r.cur - 1];
        let Some(x) = r.retry.as_mut() else { return };
        let san = SanPlus::from_move(x.start.clone(), m).to_string();
        if good {
            x.stage = if x.pos.is_game_over() { Stage::Over } else { Stage::Found };
            x.eval = review::terminal_eval(&x.pos).or(eval).unwrap_or(x.eval);
            x.note = Some((true, if x.pos.is_checkmate() {
                format!("{san} is checkmate.")
            } else if game.best_line.first() == Some(&m) {
                format!("{san} is the best move.")
            } else {
                format!("{san} is just as good as the best move.")
            }));
            return;
        }
        x.misses += 1;
        let text = if m == game.mv {
            format!("{san} is what was played in the game.")
        } else {
            match answer {
                Some(a) => format!("{san} is not it: the answer is {}.", SanPlus::from_move(x.pos.clone(), a)),
                None => format!("{san} is not it."),
            }
        };
        self.retry_back(text);
    }

    /// Takes your move back.
    fn retry_back(&mut self, text: String) {
        let Some(r) = self.review.as_mut() else { return };
        let before = r.cur.checked_sub(2).map(|p| r.review.moves[p].mv);
        let Some(x) = r.retry.as_mut() else { return };
        // `win` and `start` only change when a move is accepted.
        let on_game = x.start == r.review.positions[r.cur - 1];
        x.pos = x.start.clone();
        x.last = if on_game { before } else { None };
        x.stage = if on_game { Stage::Asking } else { Stage::Playing(x.left) };
        x.note = Some((false, text));
    }

    /// Stockfish answers the better move, then it is your turn again.
    fn retry_play_on(&mut self, cx: &mut Context<Self>) {
        let Some(x) = self.retry() else { return };
        if x.stage != Stage::Found {
            return;
        }
        x.stage = Stage::Thinking;
        x.note = None;
        x.id = next_id();
        let (id, pos) = (x.id, x.pos.clone());
        self.ask_lines(&pos.clone(), 16, 900, cx, move |t, r, _| {
            let Some(x) = t.retry().filter(|x| x.id == id) else { return };
            let line = r.ok().and_then(|l| l.into_iter().next());
            let Some((m, eval)) = line.and_then(|l| Some((mistakes::parse_uci(&pos, l.pv.first()?)?, l.eval))) else {
                x.stage = Stage::Found;
                x.note = Some((false, "Stockfish did not answer.".into()));
                return;
            };
            x.pos.play_unchecked(m);
            x.last = Some(m);
            x.start = x.pos.clone();
            x.eval = eval;
            x.win = win_for(eval, x.me);
            x.stage = if x.pos.is_game_over() { Stage::Over } else { Stage::Playing(x.left) };
        });
        cx.notify();
    }

    fn retry_hint(&mut self, cx: &mut Context<Self>) {
        if let Some(x) = self.retry().filter(|x| x.stage == Stage::Asking) {
            x.hint = true;
            cx.notify();
        }
    }

    fn retry_show(&mut self, cx: &mut Context<Self>) {
        self.retry_leave(cx);
        if let Some(r) = self.review.as_mut() {
            r.line_step = Some(1);
        }
    }

    /// Keys while trying. Returns false when the key means something for the review itself.
    pub(super) fn retry_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(stage) = self.retry().map(|x| x.stage) else { return false };
        match key {
            "escape" => {
                self.retry_leave(cx);
            }
            "h" => self.retry_hint(cx),
            "t" => self.retry_start(cx),
            "enter" if stage == Stage::Found => self.retry_play_on(cx),
            _ => return false,
        }
        true
    }

    /// What the board shows while trying: position, coloured squares, evaluation.
    pub(super) fn retry_view(&self) -> Option<(Chess, Vec<(Square, Hsla)>, Eval)> {
        let r = self.review.as_ref()?;
        let x = r.retry.as_ref()?;
        let mut marks = training_view::last_move_marks(x.last.map(|m| (m.from(), m.to())));
        if x.hint {
            let from = r.review.moves[r.cur - 1].best_line.first().and_then(|m| m.from());
            marks.extend(from.map(|f| (f, hex_alpha(0x9fcf3f, 0.6))));
        }
        Some((x.pos.clone(), marks, x.eval))
    }

    /// The card beside the board while trying.
    pub(super) fn render_retry(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let r = self.review.as_ref()?;
        let x = r.retry.as_ref()?;
        let game = &r.review.moves[r.cur - 1];
        let side = if x.me == Color::White { "White" } else { "Black" };
        let (title, text) = match x.stage {
            Stage::Asking => ("Find a better move".to_string(), format!("The game went {}. Play a better move for {side} on the board.", game.san)),
            Stage::Thinking => ("Stockfish is thinking…".into(), String::new()),
            Stage::Found => ("Better than the game".into(), "Play on to see whether you can keep it.".into()),
            Stage::Playing(n) => (
                format!("Your move, {n} to go"),
                format!("Play on for {side}. A move that gives too much away is taken back."),
            ),
            Stage::Over => ("Done".into(), String::new()),
        };
        let mut row = div().flex().flex_wrap().gap(u(8.));
        match x.stage {
            Stage::Asking => {
                if !x.hint {
                    row = row.child(button("retry-hint", "Hint", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.retry_hint(cx))));
                }
                row = row.child(
                    button("retry-show", "Show the better line", x.misses > 1)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.retry_show(cx))),
                );
            }
            Stage::Found => {
                row = row.child(
                    button("retry-on", format!("Play on for {PLAY_ON} moves"), true)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.retry_play_on(cx))),
                );
            }
            Stage::Over => {
                row = row.child(
                    button("retry-again", "Try again", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.retry_start(cx))),
                );
            }
            _ => {}
        }
        if matches!(x.stage, Stage::Found | Stage::Over) {
            row = row.child(button("retry-next", "Next mistake", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.next_mistake(cx))));
        }
        row = row.child(button("retry-leave", "Back to the game", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.retry_leave(cx);
        })));
        Some(
            card()
                .flex_shrink_0()
                .border(u(2.))
                .border_color(rgb(th().brass))
                .p(u(18.))
                .flex()
                .flex_col()
                .gap(u(12.))
                .child(div().font_family(title_font()).text_size(u(24.)).line_height(u(28.)).font_weight(FontWeight::BOLD).child(title))
                .children((!text.is_empty()).then(|| div().font_family(prose_font()).text_size(u(16.)).line_height(u(24.)).child(text)))
                .children(x.note.clone().map(|(ok, t)| verdict_box(ok, t)))
                .child(row)
                .child(
                    div()
                        .flex()
                        .gap(u(14.))
                        .children((x.stage == Stage::Asking).then(|| hint("H", "Hint")))
                        .children((x.stage == Stage::Found).then(|| hint("Enter", "Play on")))
                        .child(hint("Esc", "Back to the game")),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_better_move_is_known_without_stockfish() {
        let (_, rv) = mistakes::tests::sample();
        // 2... Qh4 was the blunder, Nc6 the best move.
        let (start, game) = (&rv.positions[3], &rv.moves[3]);
        let mv = |u: &str| mistakes::parse_uci(start, u).unwrap();
        assert_eq!(known(mv("b8c6"), start, game), Some(true));
        assert_eq!(known(mv("d8h4"), start, game), Some(false));
        assert_eq!(known(mv("d7d6"), start, game), None);
    }
}
