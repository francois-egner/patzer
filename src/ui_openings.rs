//! Training, Openings tab: the lines you saved for White and Black, and drilling them.

use super::training_view::{empty_state, last_move_marks, side_prompt, verdict_box};
use super::shell::{seg_box, seg_button};
use super::*;
use crate::mistakes;
use crate::repertoire::Book;
use shakmaty::Move;

/// A line being played through.
struct Drill {
    color: Color,
    /// Node ids of the line in your openings.
    line: Vec<usize>,
    /// Moves of it on the board.
    at: usize,
    failed: bool,
    /// Wrong tries at this move; from the second on the move is shown.
    tries: u32,
    note: Option<(bool, String)>,
    /// Lines still to come, their number when the session began, and the clean ones so far.
    left: Vec<Vec<usize>>,
    total: usize,
    right: usize,
    practice: bool,
}

pub(super) struct OpeningsUi {
    pub(super) book: Book,
    color: Color,
    drill: Option<Drill>,
    note: Option<(bool, String)>,
    generation: u64,
}

impl OpeningsUi {
    pub(super) fn new() -> OpeningsUi {
        OpeningsUi { book: Book::load(), color: Color::White, drill: None, note: None, generation: 0 }
    }
}

fn name(c: Color) -> &'static str {
    if c == Color::White { "White" } else { "Black" }
}

impl ChessApp {
    pub(super) fn openings_due(&self, now: i64) -> usize {
        Color::ALL.iter().map(|c| self.openings.book.due(*c, now).len()).sum()
    }

    /// Saves a line from the analysis board. Returns what to tell the user.
    pub(super) fn save_opening_line(&mut self, c: Color, moves: &[Move]) -> String {
        if c == Color::Black && moves.len() < 2 {
            return "Add Black's answer first, then save the line.".into();
        }
        let n = self.openings.book.add_line(c, moves);
        self.openings.book.save();
        self.openings.color = c;
        match n {
            0 => format!("This line was already in your {} openings.", name(c)),
            _ => format!("Saved to your {} openings. Train it under Training, Openings.", name(c)),
        }
    }

    fn openings_paste(&mut self, cx: &mut Context<Self>) {
        let c = self.openings.color;
        let text = cx.read_from_clipboard().and_then(|t| t.text()).unwrap_or_default();
        self.openings.note = Some(if text.trim().is_empty() {
            (false, "The clipboard is empty. Copy a PGN first.".into())
        } else {
            match self.openings.book.add_pgn(c, &text) {
                Ok(0) => (true, "Those moves were all saved already.".into()),
                Ok(n) => {
                    self.openings.book.save();
                    (true, format!("Added {n} moves to your {} openings.", name(c)))
                }
                Err(e) => (false, e),
            }
        });
        cx.notify();
    }

    // ----- drilling ------------------------------------------------------------------

    /// Up to `n` of the waiting lines, of the colour that has some.
    pub(super) fn drill_due(&mut self, n: usize, cx: &mut Context<Self>) {
        let now = storage::now();
        if self.openings.book.due(self.openings.color, now).is_empty() {
            self.openings.color = !self.openings.color;
        }
        let mut lines = self.openings.book.due(self.openings.color, now);
        lines.truncate(n);
        self.drill_start(lines, false, cx);
    }

    fn drill_start(&mut self, mut lines: Vec<Vec<usize>>, practice: bool, cx: &mut Context<Self>) {
        self.openings.note = None;
        if lines.is_empty() {
            cx.notify();
            return;
        }
        let total = lines.len();
        let line = lines.remove(0);
        let color = self.openings.color;
        self.openings.drill =
            Some(Drill { color, line, at: 0, failed: false, tries: 0, note: None, left: lines, total, right: 0, practice });
        self.board.reset();
        self.drill_advance(cx);
    }

    fn drill_next(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.openings.drill.as_mut() else { return };
        if d.left.is_empty() {
            let text = format!("{} of {} lines without a slip.", d.right, d.total);
            self.openings.note = Some((true, text));
            self.drill_stop(cx);
            return;
        }
        d.line = d.left.remove(0);
        d.at = 0;
        d.failed = false;
        d.tries = 0;
        d.note = None;
        self.board.reset();
        self.drill_advance(cx);
    }

    fn drill_stop(&mut self, cx: &mut Context<Self>) {
        self.openings.drill = None;
        self.openings.generation += 1;
        self.board.reset();
        cx.notify();
    }

    fn drill_pos(&self, d: &Drill) -> Chess {
        let node = d.at.checked_sub(1).map(|i| d.line[i]).unwrap_or(0);
        self.openings.book.tree(d.color).nodes[node].pos.clone()
    }

    /// Whether no move of yours is left on the line.
    fn drill_over(&self, d: &Drill) -> bool {
        let mine = |i: usize| (i % 2 == 0) == (d.color == Color::White);
        !(d.at..d.line.len()).any(mine)
    }

    /// Plays the opponent's move after a moment, or finishes the line.
    fn drill_advance(&mut self, cx: &mut Context<Self>) {
        self.openings.generation += 1;
        cx.notify();
        let Some(d) = self.openings.drill.as_ref() else { return };
        if self.drill_over(d) {
            let (color, line, ok, practice) = (d.color, d.line.clone(), !d.failed, d.practice);
            // A clean run in practice doesn't move the date.
            if !(ok && practice) {
                self.openings.book.record(color, &line, ok, storage::now());
                self.openings.book.save();
            }
            if let Some(d) = self.openings.drill.as_mut() {
                d.right += ok as usize;
                d.note = Some(if ok {
                    (true, "Line complete.".into())
                } else {
                    (false, "Line complete, with a slip. It comes back tomorrow.".into())
                });
            }
            return;
        }
        if self.drill_pos(d).turn() == d.color {
            return;
        }
        let generation = self.openings.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(450)).await;
            let _ = this.update(cx, |t, cx| {
                if t.openings.generation == generation {
                    if let Some(d) = t.openings.drill.as_mut() {
                        d.at += 1;
                    }
                    t.drill_advance(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn openings_move(&mut self, m: Move, cx: &mut Context<Self>) {
        let Some(d) = self.openings.drill.as_ref() else { return };
        let pos = self.drill_pos(d);
        if pos.turn() != d.color || self.drill_over(d) {
            return;
        }
        let tree = self.openings.book.tree(d.color);
        let want = &tree.nodes[d.line[d.at]];
        let right = want.mv == Some(m);
        let parent = d.at.checked_sub(1).map(|i| d.line[i]).unwrap_or(0);
        let also = tree.nodes[parent].children.iter().any(|&c| tree.nodes[c].mv == Some(m));
        let san = shakmaty::san::SanPlus::from_move(pos, m).to_string();
        let d = self.openings.drill.as_mut().expect("drill");
        self.board.reset();
        if right {
            d.at += 1;
            d.tries = 0;
            d.note = None;
            self.drill_advance(cx);
        } else if also {
            // Another line of yours: not a mistake.
            d.note = Some((true, format!("{san} is in another line of yours. This one goes on differently.")));
        } else {
            d.failed = true;
            d.tries += 1;
            d.note = Some((false, if d.tries > 1 {
                format!("Not {san}. The arrow shows your move.")
            } else {
                format!("{san} is not what you saved. Try again.")
            }));
        }
    }

    pub(super) fn openings_drilling(&self) -> bool {
        self.openings.drill.is_some()
    }

    pub(super) fn openings_board_source(&self) -> Option<(Chess, Color)> {
        let d = self.openings.drill.as_ref()?;
        (!self.drill_over(d)).then(|| (self.drill_pos(d), d.color))
    }

    pub(super) fn openings_flipped(&self) -> bool {
        self.openings.drill.as_ref().is_some_and(|d| d.color == Color::Black)
    }

    pub(super) fn openings_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        let Some(d) = self.openings.drill.as_ref() else {
            if os::shortcut(&ks.modifiers) && ks.key == "v" {
                self.openings_paste(cx);
            }
            return;
        };
        match ks.key.as_str() {
            "escape" => self.drill_stop(cx),
            "enter" | "space" if self.drill_over(d) => self.drill_next(cx),
            _ => {}
        }
    }

    // ----- views -----------------------------------------------------------------------

    pub(super) fn openings_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let now = storage::now();
        let color = self.openings.color;
        let book = &self.openings.book;
        let lines = book.lines(color);
        let due = book.due(color, now);
        let sides = seg_box().w(u(260.)).children(Color::ALL.map(|c| {
            seg_button(SharedString::from(format!("op-{}", name(c))), if c == Color::White { "As White" } else { "As Black" }, c == color).on_click(
                cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.openings.color = c;
                    t.openings.note = None;
                    cx.notify();
                }),
            )
        }));
        let add = button("op-add", "Add a line on the board", lines.is_empty()).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
            t.explore_line(&[], color == Color::Black, cx);
        }));
        let paste = button("op-paste", "Paste a PGN", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.openings_paste(cx)));
        let note = self.openings.note.clone().map(|(ok, t)| {
            div().text_size(u(13.)).text_color(rgb(if ok { th().text } else { th().loss })).child(t)
        });
        let col = div().flex().flex_col().gap(u(16.)).child(sides);
        if lines.is_empty() {
            return col.child(
                empty_state(
                    &format!("No lines for {} yet", name(color)),
                    "Play a line on the analysis board and save it, or paste a PGN: every variation in it becomes a line. \
                     Then the app plays the other side, and after your games it shows where you left your lines.",
                    add,
                )
                .child(button("op-learn", "Learn an opening", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.open_learn(cx);
                    t.learn_go(learn_view::Page::Openings, cx);
                })))
                .child(paste)
                .children(note),
            );
        }
        let (n_due, all, due_lines) = (due.len(), lines.clone(), due);
        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(u(10.))
            .when(n_due > 0, |d| {
                let label = if n_due == 1 { "Train 1 line".to_string() } else { format!("Train {n_due} lines") };
                d.child(button("op-train", label, true).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                    t.drill_start(due_lines.clone(), false, cx)
                })))
            })
            .child(button("op-all", if n_due > 0 { "Practise all" } else { "Practise anyway" }, false).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    let mut l = all.clone();
                    crate::learn::Rng::from_time().shuffle(&mut l);
                    t.drill_start(l, true, cx)
                },
            )))
            .child(add)
            .child(paste)
            .child(button("op-spar", "Spar against real replies", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                t.offline_spar(color, cx)
            })))
            .child(button("op-gaps", "Find gaps", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.gaps_find(color, cx))));
        const SHOWN: usize = 100;
        let mut list = card().flex().flex_col().px(u(16.));
        for (i, l) in lines.iter().take(SHOWN).enumerate() {
            let s = book.schedule(color, l);
            let (open, gone, drill) = (l.clone(), l.clone(), l.clone());
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .py(u(10.))
                    .when(i > 0, |d| d.border_t_1().border_color(rgb(th().line)))
                    .child(div().flex_1().min_w_0().text_size(u(14.)).line_height(u(20.)).child(book.text(color, l)))
                    .child(
                        div()
                            .w(u(86.))
                            .flex_shrink_0()
                            .text_size(u(12.))
                            .text_color(rgb(if s.is_due(now) { th().brass } else { th().muted }))
                            .child(s.when(now)),
                    )
                    .child(button(SharedString::from(format!("op-one-{i}")), "Train", false).h(u(26.)).text_size(u(12.)).flex_shrink_0().on_click(
                        cx.listener(move |t, _: &ClickEvent, _, cx| {
                            // Early training only counts when the line was waiting.
                            let waiting = t.openings.book.schedule(color, &drill).is_due(storage::now());
                            t.drill_start(vec![drill.clone()], !waiting, cx)
                        }),
                    ))
                    .child(button(SharedString::from(format!("op-open-{i}")), "Open", false).h(u(26.)).text_size(u(12.)).flex_shrink_0().on_click(
                        cx.listener(move |t, _: &ClickEvent, _, cx| {
                            let tree = t.openings.book.tree(color);
                            let moves: Vec<Move> = open.iter().filter_map(|&n| tree.nodes[n].mv).collect();
                            t.explore_line(&moves, color == Color::Black, cx);
                        }),
                    ))
                    .child(button(SharedString::from(format!("op-del-{i}")), "Remove", false).h(u(26.)).text_size(u(12.)).flex_shrink_0().on_click(
                        cx.listener(move |t, _: &ClickEvent, _, cx| {
                            t.openings.book.remove(color, &gone);
                            t.openings.book.save();
                            t.openings.note = None;
                            cx.notify();
                        }),
                    )),
            );
        }
        let more = (lines.len() > SHOWN)
            .then(|| div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("And {} more lines.", lines.len() - SHOWN)));
        col.child(actions).children(note).children(self.gaps_card(color, cx)).child(list).children(more)
    }

    pub(super) fn render_drill(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let d = self.openings.drill.as_ref().expect("drill");
        let pos = self.drill_pos(d);
        let over = self.drill_over(d);
        let tree = self.openings.book.tree(d.color);
        let last = d.at.checked_sub(1).and_then(|i| tree.nodes[d.line[i]].mv);
        let mut arrows = Vec::new();
        if d.tries > 1 && !over {
            if let Some((f, to)) = tree.nodes[d.line[d.at]].mv.map(|m| mistakes::uci(m)).and_then(|m| {
                Some((m.get(0..2)?.parse::<Square>().ok()?, m.get(2..4)?.parse::<Square>().ok()?))
            }) {
                arrows.push(Arrow { from: f, to, color: hex_alpha(0x9fcf3f, 0.85) });
            }
        }
        let (color, note) = (d.color, d.note.clone());
        let so_far = self.openings.book.text(color, &d.line[..d.at]);
        let (n, total, left) = (d.total - d.left.len(), d.total, d.left.len());
        let mine = pos.turn() == color;
        let board = self.board_el(
            BoardSpec {
                pos: &pos,
                flipped: color == Color::Black,
                s: sq,
                highlights: last_move_marks(last.map(|m| (m.from(), m.to()))),
                badge_at: None,
                arrows,
                input: Some(BoardKind::Training),
                coords: None,
                pieces: None,
            },
            cx,
        );
        let prompt = side_prompt(
            color,
            format!("You play {}", name(color)),
            if over { "Line complete" } else if mine { "Your move" } else { "" }.into(),
        );
        let panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(button("op-back", "←", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.drill_stop(cx))))
                    .child(div().flex_1().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child("Your openings"))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!("{n} of {total}"))),
            )
            .child(div().text_size(u(14.)).line_height(u(22.)).child(if so_far.is_empty() {
                "Play the first move of your line.".to_string()
            } else {
                so_far
            }))
            .children(note.map(|(ok, t)| verdict_box(ok, t)))
            .when(over, |p| {
                p.child(
                    button("op-next", if left > 0 { "Next line" } else { "Finish" }, true)
                        .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.drill_next(cx))),
                )
                .child(hint("Enter", "next"))
            })
            .when(!over, |p| p.child(hint("Esc", "stop")));
        self.drill_layout(prompt, board, panel)
    }
}
