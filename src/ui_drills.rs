//! Training, tabs "Safe or blunder" and "Won games": picking the safe one of two moves, and
//! playing out positions that were won but not converted.

use super::shell::{seg_box, seg_button};
use super::training_view::{Tab, empty_state, last_move_marks, side_prompt, tile, verdict_box};
use super::*;
use crate::drills::{self, Drills, GONE, HOLD, Pick, Verdict, WINNING, Won};
use crate::mistakes::{parse_uci, win_for};
use shakmaty::Move;
use shakmaty::san::SanPlus;

/// Colours of the two moves before the answer: neither looks right or wrong.
const NEUTRAL: [u32; 2] = [0x5b9cf0, 0xb07be0];

struct Question {
    pick: Pick,
    start: Chess,
    moves: [Move; 2],
    /// Index of the safe move.
    safe: usize,
    chosen: Option<usize>,
    /// The two lines: after the safe move, and after the losing one.
    lines: [Vec<Move>; 2],
    /// Which line is on the board, and how many of its moves.
    shown: usize,
    step: usize,
    note: Option<String>,
}

struct Round {
    left: Vec<String>,
    total: usize,
    done: usize,
    right: usize,
    /// Only for practice: right answers get no new date.
    practice: bool,
    now: Option<Question>,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Mine,
    Thinking,
    Converted,
    Failed,
}

/// A won position being played out.
struct Playing {
    won: Won,
    me: Color,
    /// The start and every position after it.
    history: Vec<Chess>,
    moves: Vec<Move>,
    stage: Stage,
    win: f64,
    /// A move was taken back, so this try doesn't count.
    helped: bool,
    note: Option<(bool, String)>,
}

pub(super) struct DrillsUi {
    data: Drills,
    round: Option<Round>,
    playing: Option<Playing>,
    /// Answers for another question are dropped.
    generation: u64,
}

impl DrillsUi {
    pub(super) fn new(deck: &crate::mistakes::Deck) -> DrillsUi {
        let mut data = Drills::load();
        if data.take_cards(&deck.cards, storage::now()) {
            data.save();
        }
        DrillsUi { data, round: None, playing: None, generation: 0 }
    }
}

fn san(pos: &Chess, m: Move) -> String {
    SanPlus::from_move(pos.clone(), m).to_string()
}

/// A line of UCI moves from `pos`, as far as it is legal.
fn read_line(pos: &Chess, ucis: &[String]) -> Vec<Move> {
    let mut p = pos.clone();
    let mut out = Vec::new();
    for u in ucis {
        let Some(m) = parse_uci(&p, u) else { break };
        p.play_unchecked(m);
        out.push(m);
    }
    out
}

fn side_name(c: Color) -> &'static str {
    if c == Color::White { "White" } else { "Black" }
}

/// Marks of the move that led to a position, from its UCI text.
fn before_marks(before: Option<&str>) -> Vec<(Square, Hsla)> {
    let sq = |r: std::ops::Range<usize>| before.and_then(|b| b.get(r)).and_then(|t| t.parse::<Square>().ok());
    last_move_marks(sq(2..4).map(|to| (sq(0..2), to)))
}

impl ChessApp {
    // ----- collecting ------------------------------------------------------------------

    /// A review of a game of yours.
    pub(super) fn drills_learn(&mut self, game: &Game, user: &str, rv: &GameReview) {
        if !self.drills.data.has(&game.id) {
            self.drills.data.add(drills::extract(game, user, rv, storage::now()));
            self.drills.data.save();
        }
    }

    /// Looks through games of yours that were reviewed before these exercises existed.
    pub(super) fn drills_backfill(&mut self, source: Source, user: &str, games: &[Game], cx: &mut Context<Self>) {
        if !self.is_me(source, user) {
            return;
        }
        let old: Vec<Game> = games.iter().filter(|g| !self.drills.data.has(&g.id) && storage::has_analysis(&g.id)).cloned().collect();
        if old.is_empty() {
            return;
        }
        let user = user.to_string();
        let work = move || {
            old.iter()
                .filter_map(|g| {
                    let parsed = review::parse_pgn(&g.pgn).ok()?;
                    let lines = storage::load_analysis(&g.id, parsed.positions.len())?;
                    Some(drills::extract(g, &user, &review::build_review(parsed, &lines), storage::now()))
                })
                .collect::<Vec<_>>()
        };
        self.in_background(cx, work, |t, found, _| {
            if !found.is_empty() {
                found.into_iter().for_each(|f| t.drills.data.add(f));
                t.drills.data.save();
            }
        });
    }

    /// For the review screen: the position of this game that was won and not converted yet.
    pub(super) fn drills_won_in(&self, game: &str) -> Option<&Won> {
        self.drills.data.won.iter().find(|w| w.id == game && !w.converted && !w.removed)
    }

    pub(super) fn drills_due(&self) -> usize {
        self.drills.data.due(storage::now())
    }

    /// The won game to play out next.
    pub(super) fn drills_next_won(&self) -> Option<String> {
        self.drills.data.won_list().first().filter(|w| !w.converted).map(|w| w.id.clone())
    }

    pub(super) fn picks_running(&self) -> bool {
        self.drills.round.as_ref().is_some_and(|r| r.now.is_some())
    }

    pub(super) fn won_running(&self) -> bool {
        self.drills.playing.as_ref().is_some_and(|p| matches!(p.stage, Stage::Mine | Stage::Thinking))
    }

    // ----- safe or blunder ---------------------------------------------------------------

    pub(super) fn picks_start(&mut self, n: usize, cx: &mut Context<Self>) {
        let (mut ids, practice) = self.drills.data.session(storage::now(), &mut crate::learn::Rng::from_time());
        ids.truncate(n);
        if !ids.is_empty() {
            self.drills.round = Some(Round { total: ids.len(), left: ids, done: 0, right: 0, practice, now: None });
            self.picks_next(cx);
        }
    }

    fn picks_next(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        self.drills.generation += 1;
        let d = &mut self.drills;
        let Some(r) = d.round.as_mut() else { return };
        r.now = None;
        while r.now.is_none() && !r.left.is_empty() {
            let id = r.left.remove(0);
            r.now = d.data.picks.iter().find(|p| p.id == id).and_then(|p| {
                let start = crate::li_explore::parse_fen(&p.fen).ok()?;
                let good = read_line(&start, &p.good);
                let bad = parse_uci(&start, &p.bad)?;
                let safe = crate::learn::Rng::from_time().coin() as usize;
                let first = *good.first()?;
                let moves = if safe == 0 { [first, bad] } else { [bad, first] };
                Some(Question { pick: p.clone(), start, moves, safe, chosen: None, lines: [good, vec![bad]], shown: 0, step: 0, note: None })
            });
            if r.now.is_none() {
                r.total -= 1;
            }
        }
        cx.notify();
    }

    fn picks_end(&mut self, cx: &mut Context<Self>) {
        self.drills.round = None;
        self.drills.generation += 1;
        self.board.reset();
        cx.notify();
    }

    fn picks_choose(&mut self, i: usize, cx: &mut Context<Self>) {
        let d = &mut self.drills;
        let Some(r) = d.round.as_mut() else { return };
        let Some(q) = r.now.as_mut().filter(|q| q.chosen.is_none()) else { return };
        q.chosen = Some(i);
        q.note = None;
        let ok = i == q.safe;
        r.done += 1;
        r.right += ok as usize;
        if !(ok && r.practice) {
            if let Some(p) = d.data.picks.iter_mut().find(|p| p.id == q.pick.id) {
                p.schedule.record(ok, storage::now());
            }
            d.data.save();
        }
        // The losing move on the board first: seeing the punishment is the point.
        q.shown = 1;
        q.step = 1;
        let mut after = q.start.clone();
        after.play_unchecked(q.lines[1][0]);
        self.board.reset();
        cx.notify();
        if review::terminal_eval(&after).is_some() {
            return;
        }
        d.generation += 1;
        let generation = d.generation;
        self.ask_lines(&after.clone(), 16, 900, cx, move |t, r, _| {
            if t.drills.generation != generation {
                return;
            }
            let Some(q) = t.drills.round.as_mut().and_then(|r| r.now.as_mut()) else { return };
            match r.map(|l| l.into_iter().next()) {
                Ok(Some(l)) => {
                    q.lines[1].truncate(1);
                    q.lines[1].extend(read_line(&after, &l.pv).into_iter().take(6));
                }
                Ok(None) => {}
                Err(e) => q.note = Some(e),
            }
        });
    }

    fn picks_show(&mut self, line: usize, step: usize, cx: &mut Context<Self>) {
        if let Some(q) = self.drills.round.as_mut().and_then(|r| r.now.as_mut()).filter(|q| q.chosen.is_some()) {
            q.shown = line;
            q.step = step.min(q.lines[line].len());
            self.board.reset();
            cx.notify();
        }
    }

    // ----- won games ---------------------------------------------------------------------

    pub(super) fn won_start(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(won) = self.drills.data.won.iter().find(|w| w.id == id).cloned() else { return };
        let Ok(start) = crate::li_explore::parse_fen(&won.fen) else { return };
        self.board.reset();
        self.screen = Screen::Training;
        self.training.tab = Tab::Won;
        self.drills.generation += 1;
        self.drills.playing = Some(Playing {
            me: start.turn(),
            history: vec![start],
            moves: Vec::new(),
            stage: Stage::Mine,
            win: won.win,
            helped: false,
            note: None,
            won,
        });
        cx.notify();
    }

    fn won_end(&mut self, cx: &mut Context<Self>) {
        self.drills.playing = None;
        self.drills.generation += 1;
        self.board.reset();
        cx.notify();
    }

    fn won_move(&mut self, m: Move, cx: &mut Context<Self>) {
        let Some(p) = self.drills.playing.as_mut().filter(|p| p.stage == Stage::Mine) else { return };
        let mut pos = p.history.last().cloned().unwrap_or_default();
        let text = san(&pos, m);
        pos.play_unchecked(m);
        p.history.push(pos.clone());
        p.moves.push(m);
        p.note = None;
        self.board.reset();
        if pos.is_checkmate() {
            return self.won_over(true, "Checkmate. That is how to win a won game.".into());
        }
        if drills::drawn(&p.history) {
            return self.won_over(false, format!("After {text} the game is a draw."));
        }
        p.stage = Stage::Thinking;
        self.drills.generation += 1;
        let generation = self.drills.generation;
        self.ask_lines(&pos.clone(), 20, 800, cx, move |t, r, _| {
            if t.drills.generation != generation {
                return;
            }
            let Some(p) = t.drills.playing.as_mut() else { return };
            let line = r.and_then(|l| l.into_iter().next().ok_or_else(|| "Stockfish did not answer.".to_string()));
            let (eval, reply) = match line.map(|l| (l.eval, l.pv.first().and_then(|u| parse_uci(&pos, u)))) {
                Ok((e, Some(m))) => (e, m),
                other => {
                    // The move goes back on hold, so it can be played again.
                    p.history.pop();
                    p.moves.pop();
                    p.stage = Stage::Mine;
                    p.note = Some((false, other.err().unwrap_or_else(|| "Stockfish did not answer. Play the move again.".into())));
                    return;
                }
            };
            let (was, answer) = (p.win, san(&pos, reply));
            p.win = win_for(eval, p.me);
            let mut next = pos.clone();
            next.play_unchecked(reply);
            p.history.push(next.clone());
            p.moves.push(reply);
            p.stage = Stage::Mine;
            let mine = p.moves.len().div_ceil(2) as u32;
            if next.is_checkmate() {
                return t.won_over(false, format!("{text} allowed {answer}, checkmate."));
            }
            if drills::drawn(&p.history) {
                return t.won_over(false, format!("After {answer} the game is a draw."));
            }
            match drills::judge(p.win, mine) {
                Verdict::Lost => t.won_over(false, format!("The win is gone: {text} allowed {answer}.")),
                Verdict::Converted => t.won_over(true, format!("{mine} moves, and you are still clearly winning.")),
                Verdict::Goes if p.win < WINNING && was >= WINNING => {
                    p.note = Some((false, format!("Careful: {text} gave part of it away. You are still better.")));
                }
                Verdict::Goes => {}
            }
        });
    }

    fn won_over(&mut self, ok: bool, text: String) {
        let Some(p) = self.drills.playing.as_mut() else { return };
        p.stage = if ok { Stage::Converted } else { Stage::Failed };
        let counts = ok && !p.helped;
        p.note = Some((ok, if ok && p.helped { format!("{text} You took a move back, so it stays on the list.") } else { text }));
        if let Some(w) = self.drills.data.won_mut(&p.won.id) {
            w.tries += 1;
            w.converted |= counts;
        }
        self.drills.data.save();
    }

    /// Back to before your last move.
    fn won_back(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.drills.playing.as_mut().filter(|p| !p.moves.is_empty() && p.stage != Stage::Thinking) else { return };
        // Your moves have even numbers: every game starts with you to move.
        let keep = (p.moves.len() - 1) / 2 * 2;
        p.moves.truncate(keep);
        p.history.truncate(keep + 1);
        p.stage = Stage::Mine;
        p.helped = true;
        p.note = None;
        // The chance is known again after the next move; until then nothing was given away.
        p.win = p.win.max(WINNING);
        self.board.reset();
        cx.notify();
    }

    // ----- hooks for the board and keys ------------------------------------------------

    pub(super) fn drills_have_board(&self) -> bool {
        match self.training.tab {
            Tab::Picks => self.drills.round.as_ref().is_some_and(|r| r.now.is_some()),
            _ => self.drills.playing.is_some(),
        }
    }

    pub(super) fn drills_board_source(&self) -> Option<(Chess, Color)> {
        if self.training.tab == Tab::Picks {
            let q = self.drills.round.as_ref()?.now.as_ref()?;
            return q.chosen.is_none().then(|| (q.start.clone(), q.start.turn()));
        }
        let p = self.drills.playing.as_ref().filter(|p| p.stage == Stage::Mine)?;
        Some((p.history.last()?.clone(), p.me))
    }

    pub(super) fn drills_flipped(&self) -> bool {
        let side = match self.training.tab {
            Tab::Picks => self.drills.round.as_ref().and_then(|r| r.now.as_ref()).map(|q| q.start.turn()),
            _ => self.drills.playing.as_ref().map(|p| p.me),
        };
        side == Some(Color::Black)
    }

    pub(super) fn drills_move(&mut self, m: Move, cx: &mut Context<Self>) {
        if self.training.tab != Tab::Picks {
            return self.won_move(m, cx);
        }
        let Some(q) = self.drills.round.as_mut().and_then(|r| r.now.as_mut()) else { return };
        match q.moves.iter().position(|x| *x == m) {
            Some(i) => self.picks_choose(i, cx),
            None => {
                q.note = Some("Pick one of the two marked moves.".into());
                self.board.reset();
            }
        }
    }

    pub(super) fn drills_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        if self.training.tab != Tab::Picks {
            if ks.key == "escape" {
                self.won_end(cx);
            }
            return;
        }
        let Some(r) = self.drills.round.as_ref() else { return };
        let state = r.now.as_ref().map(|q| (q.chosen.is_some(), q.shown, q.step));
        match (ks.key.as_str(), state) {
            ("escape", _) | ("enter", None) => self.picks_end(cx),
            ("1" | "a", Some((false, ..))) => self.picks_choose(0, cx),
            ("2" | "b", Some((false, ..))) => self.picks_choose(1, cx),
            ("enter" | "space", Some((true, ..))) => self.picks_next(cx),
            ("right", Some((true, l, k))) => self.picks_show(l, k + 1, cx),
            ("left", Some((true, l, k))) => self.picks_show(l, k.saturating_sub(1), cx),
            _ => {}
        }
    }

    // ----- views -----------------------------------------------------------------------

    fn pick_games(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        button("dr-games", "Pick a game to review", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
            t.screen = Screen::Games;
            cx.notify()
        }))
    }

    pub(super) fn picks_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let now = storage::now();
        let col = div().flex().flex_col().gap(u(16.));
        let ended = self.drills.round.as_ref().filter(|r| r.now.is_none()).map(|r| {
            verdict_box(r.right * 2 >= r.total, format!("{} of {} right.", r.right, r.total))
        });
        let picks = &self.drills.data.picks;
        if picks.is_empty() {
            return col.child(empty_state(
                "No positions yet",
                "Review one of your own games. Moments where you or your opponent blundered become questions: two moves, one of them loses.",
                self.pick_games(cx),
            ));
        }
        let due = self.drills.data.due(now);
        let learned = picks.iter().filter(|p| p.schedule.learned()).count();
        let n = if due > 0 { due } else { picks.len() }.min(drills::SESSION);
        let what = if n == 1 { "position" } else { "positions" };
        col.children(ended)
            .child(
                div()
                    .flex()
                    .gap(u(12.))
                    .child(tile(due.to_string(), "waiting today"))
                    .child(tile(picks.len().to_string(), "positions"))
                    .child(tile(learned.to_string(), "learned")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .child(
                        button("dr-start", if due > 0 { format!("Start with {n} {what}") } else { format!("Practise {n} {what}") }, true)
                            .h(u(42.))
                            .px(u(20.))
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.picks_start(drills::SESSION, cx))),
                    )
                    .children((due == 0).then(|| div().text_size(u(13.)).text_color(rgb(th().muted)).child("Nothing is waiting today."))),
            )
            .child(div().max_w(u(640.)).text_size(u(13.)).line_height(u(20.)).text_color(rgb(th().muted)).child(
                "The positions come from your reviewed games: your own blunders and your opponents'. A right answer comes back later, a wrong one tomorrow.",
            ))
    }

    pub(super) fn render_pick(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let r = self.drills.round.as_ref().expect("round");
        let q = r.now.as_ref().expect("question");
        let me = q.start.turn();
        let answered = q.chosen.is_some();
        let (n, total, left) = (r.done + !answered as usize, r.total, r.left.len());
        let mut pos = q.start.clone();
        let mut last = None;
        for m in &q.lines[q.shown][..q.step] {
            pos.play_unchecked(*m);
            last = Some(*m);
        }
        let marks = match last {
            Some(m) => last_move_marks(Some((m.from(), m.to()))),
            None => before_marks(q.pick.before.as_deref()),
        };
        let color = |i: usize| match answered {
            false => NEUTRAL[i],
            true if i == q.safe => th().win,
            true => th().loss,
        };
        let arrows = if q.step == 0 {
            (0..2).filter_map(|i| Some(Arrow { from: q.moves[i].from()?, to: q.moves[i].to(), color: hex_alpha(color(i), 0.85) })).collect()
        } else {
            Vec::new()
        };
        let names = [san(&q.start, q.moves[0]), san(&q.start, q.moves[1])];
        let colors = [color(0), color(1)];
        let (chosen, safe, step, shown) = (q.chosen, q.safe, q.step, q.shown);
        let (comment, note, opponent, date, mine) = (q.pick.comment.clone(), q.note.clone(), q.pick.opponent.clone(), q.pick.date, q.pick.mine);
        // The line on the board, as numbered moves.
        let mut p = q.start.clone();
        let chips: Vec<String> = q.lines[shown]
            .iter()
            .enumerate()
            .map(|(j, m)| {
                let num = crate::li_explore::move_number(&p, j == 0).map(|n| format!("{n} ")).unwrap_or_default();
                let s = san(&p, *m);
                p.play_unchecked(*m);
                format!("{num}{s}")
            })
            .collect();

        let board = self.board_el(
            BoardSpec {
                pos: &pos,
                flipped: me == Color::Black,
                s: sq,
                highlights: marks,
                badge_at: None,
                arrows,
                input: Some(BoardKind::Training),
                coords: None,
                pieces: None,
            },
            cx,
        );
        let prompt = side_prompt(
            me,
            format!("{} to move", side_name(me)),
            if answered { String::new() } else { "One of the two moves loses".into() },
        );
        let choices = div().flex().flex_col().gap(u(8.)).children((0..2).map(|i| {
            let picked = chosen == Some(i);
            div()
                .id(("dr-choice", i))
                .flex()
                .items_center()
                .gap(u(12.))
                .h(u(52.))
                .px(u(14.))
                .rounded(rad(10.))
                .border(u(2.))
                .border_color(rgb(if picked || !answered { colors[i] } else { th().line }))
                .when(!answered, |d| d.cursor_pointer().hover(|s| s.bg(rgb(th().raised))))
                .child(div().size(u(12.)).flex_shrink_0().rounded(round_r()).bg(rgb(colors[i])))
                .child(div().flex_1().text_size(u(18.)).font_weight(FontWeight::BOLD).child(names[i].clone()))
                .children(match chosen {
                    None => Some(keycap(["1", "2"][i])),
                    Some(_) => Some(div().text_size(u(13.)).text_color(rgb(colors[i])).font_weight(FontWeight::SEMIBOLD).child(if i == safe { "Safe" } else { "Loses" })),
                })
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.picks_choose(i, cx)))
        }));
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(button("dr-back", "←", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.picks_end(cx))))
                    .child(div().flex_1().min_w_0().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child("Safe or blunder?"))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("{n}/{total}"))),
            )
            .when(!answered, |d| d.child(div().text_size(u(14.)).line_height(u(21.)).child("Which move is safe? Look at what the opponent can answer.")))
            .child(choices)
            .children(note.map(|t| div().text_size(u(13.)).text_color(rgb(th().muted)).child(t)));
        if let Some(c) = chosen {
            let who = if mine { "You played" } else { "Your opponent played" };
            let when = if date > 0 { format!(" on {}", chesscom::format_date(date)) } else { String::new() };
            panel = panel
                .child(verdict_box(c == safe, if c == safe { format!("Right. {} loses.", names[1 - safe]) } else { format!("{} loses. {} was safe.", names[c], names[safe]) }))
                .child(
                    seg_box().children([(1, "Why it loses"), (0, "The safe move")].map(|(l, label)| {
                        seg_button(SharedString::from(format!("dr-l{l}")), label, shown == l)
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.picks_show(l, 1, cx)))
                    })),
                )
                .child(div().flex().flex_wrap().gap(u(4.)).children(chips.into_iter().enumerate().map(|(j, text)| {
                    let on = j + 1 == step;
                    div()
                        .id(("dr-line", j))
                        .px(u(7.))
                        .h(u(26.))
                        .flex()
                        .items_center()
                        .rounded(rad(6.))
                        .cursor_pointer()
                        .text_size(u(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(rgb(if on { th().brass } else { th().raised }))
                        .when(on, |d| d.text_color(rgb(th().accent_ink)))
                        .child(text)
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.picks_show(shown, j + 1, cx)))
                })))
                .child(div().font_family(prose_font()).text_size(u(15.)).line_height(u(23.)).child(comment))
                .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("{who} {} against {}{when}.", names[1 - safe], if mine { opponent } else { "you".into() })))
                .child(
                    button("dr-next", if left > 0 { "Next position" } else { "Finish" }, true)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.picks_next(cx))),
                )
                .child(div().flex().gap(u(14.)).child(hint("Enter", "next")).child(hint("→", "step the line")));
        }
        self.drill_layout(prompt, board, panel)
    }

    pub(super) fn won_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let list = self.drills.data.won_list();
        let col = div().flex().flex_col().gap(u(16.));
        if list.is_empty() {
            return col.child(empty_state(
                "No thrown-away wins yet",
                "Review your own games. When you were clearly winning but lost or drew, the position lands here, and you play it out against Stockfish.",
                self.pick_games(cx),
            ));
        }
        let done = list.iter().filter(|w| w.converted).count();
        let first = list.iter().find(|w| !w.converted).map(|w| w.id.clone());
        let tiles = div()
            .flex()
            .gap(u(12.))
            .child(tile((list.len() - done).to_string(), "still to win"))
            .child(tile(done.to_string(), "won here"));
        let start = first.map(|id| {
            div().flex().child(
                button("won-first", "Play the next one", true)
                    .h(u(42.))
                    .px(u(20.))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.won_start(&id, cx))),
            )
        });
        let mut rows = card().flex().flex_col().px(u(16.));
        for (i, w) in list.iter().take(40).enumerate() {
            let Ok(pos) = crate::li_explore::parse_fen(&w.fen) else { continue };
            let (go, drop) = (w.id.clone(), w.id.clone());
            let tries = match (w.converted, w.tries) {
                (true, _) => "Won ✓".to_string(),
                (_, 0) => "Not tried yet".into(),
                (_, 1) => "1 try".into(),
                (_, n) => format!("{n} tries"),
            };
            let how = if w.outcome == "draw" { "You drew" } else { "You lost" };
            let why = if w.reason.is_empty() { String::new() } else { format!(" by {}", w.reason) };
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(16.))
                    .py(u(12.))
                    .when(i > 0, |d| d.border_t_1().border_color(rgb(th().line)))
                    .child(board_view::mini_board(&crate::skins::current(), &pos, pos.turn() == Color::Black, 84.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(u(3.))
                            .child(div().truncate().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(format!("vs {}, move {}", w.opponent, w.ply / 2 + 1)))
                            .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                                "{:.0}% winning chance. {how}{why}{}.",
                                w.win,
                                if w.date > 0 { format!(" on {}", chesscom::format_date(w.date)) } else { String::new() }
                            )))
                            .child(div().text_size(u(12.)).text_color(rgb(if w.converted { th().win } else { th().muted })).child(tries)),
                    )
                    .child(button(SharedString::from(format!("won-go-{i}")), if w.converted { "Play again" } else { "Play it out" }, false).on_click(
                        cx.listener(move |t, _: &ClickEvent, _, cx| t.won_start(&go, cx)),
                    ))
                    .child(button(SharedString::from(format!("won-del-{i}")), "Remove", false).on_click(cx.listener(
                        move |t, _: &ClickEvent, _, cx| {
                            if let Some(w) = t.drills.data.won_mut(&drop) {
                                w.removed = true;
                                t.drills.data.save();
                            }
                            cx.notify();
                        },
                    ))),
            );
        }
        col.child(tiles).children(start).child(rows)
    }

    pub(super) fn render_won(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let p = self.drills.playing.as_ref().expect("won game");
        let pos = p.history.last().cloned().unwrap_or_default();
        let marks = match p.moves.last() {
            Some(m) => last_move_marks(Some((m.from(), m.to()))),
            None => before_marks(p.won.before.as_deref()),
        };
        let (me, stage, win, helped, note, id) = (p.me, p.stage, p.win, p.helped, p.note.clone(), p.won.id.clone());
        let mine = p.moves.len().div_ceil(2) as u32;
        let how = if p.won.outcome == "draw" { "drew" } else { "lost" };
        let intro = format!("Against {} you were winning here and {how}. This time, bring it home.", p.won.opponent);
        let mut text = Vec::new();
        for (m, b) in p.moves.iter().zip(&p.history) {
            text.extend(crate::li_explore::move_number(b, text.is_empty()));
            text.push(san(b, *m));
        }
        let next = self.drills.data.won_list().iter().find(|w| !w.converted && w.id != id).map(|w| w.id.clone());
        let board = self.board_el(
            BoardSpec {
                pos: &pos,
                flipped: me == Color::Black,
                s: sq,
                highlights: marks,
                badge_at: None,
                arrows: Vec::new(),
                input: Some(BoardKind::Training),
                coords: None,
                pieces: None,
            },
            cx,
        );
        let over = matches!(stage, Stage::Converted | Stage::Failed);
        let prompt = side_prompt(
            me,
            format!("You play {}", side_name(me)),
            match stage {
                Stage::Mine => "Your move",
                Stage::Thinking => "Stockfish is thinking…",
                Stage::Converted => "Won",
                Stage::Failed => "Not won this time",
            }
            .into(),
        );
        // Your winning chance, with the line it must not fall below.
        let bar = div()
            .flex()
            .flex_col()
            .gap(u(6.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(u(13.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Your winning chance"))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{win:.0}%"))),
            )
            .child(
                div().relative().h(u(8.)).w_full().rounded(round_r()).bg(rgb(th().raised))
                    .child(div().h_full().w(gpui::relative((win / 100.0) as f32)).rounded(round_r()).bg(rgb(if win >= WINNING { th().win } else { th().brass })))
                    .child(div().absolute().top_0().left(gpui::relative((GONE / 100.0) as f32)).h_full().w(u(2.)).bg(rgb(th().text))),
            );
        let again = id.clone();
        let panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(button("won-back", "←", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.won_end(cx))))
                    .child(div().flex_1().min_w_0().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child("Win the won game"))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(if over { String::new() } else { format!("{mine}/{HOLD}") })),
            )
            .child(div().text_size(u(14.)).line_height(u(21.)).child(intro))
            .child(bar)
            .children(note.map(|(ok, t)| verdict_box(ok, t)))
            .children((!text.is_empty()).then(|| div().text_size(u(14.)).line_height(u(22.)).child(text.join(" "))))
            .when(stage == Stage::Failed, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(u(8.))
                        .child(button("won-again", "Start again", true).flex_1().on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.won_start(&again, cx))))
                        .child(button("won-undo", "Take the move back", false).flex_1().on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.won_back(cx)))),
                )
            })
            .when(stage == Stage::Converted, |d| {
                let (from, white) = (pos.clone(), me == Color::White);
                d.children(next.map(|id| button("won-next", "Next position", true).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.won_start(&id, cx)))))
                    .children((!from.is_game_over()).then(|| {
                        button("won-on", "Play it to the end", false)
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.offline_from(from.clone(), white, cx)))
                    }))
                    .child(button("won-list", "Back to the list", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.won_end(cx))))
            })
            .when(!over, |d| {
                d.child(
                    button("won-undo", "Take back", false)
                        .when(mine == 0 || stage == Stage::Thinking, |b| b.opacity(0.5))
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.won_back(cx))),
                )
                .child(div().text_size(u(12.)).line_height(u(18.)).text_color(rgb(th().muted)).child(if helped {
                    "You took a move back: this try is practice and stays on the list.".to_string()
                } else {
                    format!("Give checkmate, or play {HOLD} moves and still be clearly winning. Below the mark, the win is gone.")
                }))
            });
        self.drill_layout(prompt, board, panel)
    }
}
