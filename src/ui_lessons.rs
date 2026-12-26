//! Learn, Openings: watch the main line, play it from memory, then answer what happens when the
//! opponent plays something else.

use super::learn_view::Page;
use super::training_view::{last_move_marks, side_prompt, verdict_box};
use super::*;
use crate::lessons::{OPENINGS, Opening, WhatIf, numbered};
use shakmaty::Move;
use shakmaty::san::SanPlus;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// Stepping through the line.
    Watch,
    /// Your moves from memory; the opponent's come by themselves.
    Try,
    /// The opponent leaves the line: which one, and whether it is answered.
    WhatIf(usize, bool),
    Done,
}

pub(super) struct OpeningRun {
    opening: &'static Opening,
    moves: Vec<Move>,
    positions: Vec<Chess>,
    phase: Phase,
    /// Moves of the main line on the board.
    at: usize,
    /// Wrong tries at this move; from the second on the move is shown.
    tries: u32,
    slips: u32,
    note: Option<(bool, String)>,
    saved: Option<String>,
    /// Bumped when anything restarts, so a late reply of the opponent is dropped.
    turn: u64,
}

impl OpeningRun {
    fn mine(&self, ply: usize) -> bool {
        (ply % 2 == 0) == (self.opening.side == Color::White)
    }

    fn what_if(&self, i: usize) -> &'static WhatIf {
        &self.opening.what_ifs[i]
    }

    /// The board, and the last move on it.
    fn board(&self) -> (Chess, Option<Move>) {
        if let Phase::WhatIf(i, answered) = self.phase {
            let w = self.what_if(i);
            let moves = self.opening.branch(w);
            let n = w.after + 1 + answered as usize;
            let mut pos = Chess::default();
            for m in &moves[..n] {
                pos.play_unchecked(*m);
            }
            return (pos, Some(moves[n - 1]));
        }
        (self.positions[self.at].clone(), self.at.checked_sub(1).map(|i| self.moves[i]))
    }

    /// The move you have to find now.
    fn wanted(&self) -> Option<Move> {
        match self.phase {
            Phase::Try if self.at < self.moves.len() && self.mine(self.at) => Some(self.moves[self.at]),
            Phase::WhatIf(i, false) => self.opening.branch(self.what_if(i)).last().copied(),
            _ => None,
        }
    }
}

fn done_key(o: &Opening) -> String {
    format!("learn.opening.{}", o.id)
}

impl ChessApp {
    /// Openings gone through, of all.
    pub(super) fn openings_learned(&self) -> (usize, usize) {
        (OPENINGS.iter().filter(|o| self.pref(&done_key(o)).is_some()).count(), OPENINGS.len())
    }

    fn opening_start(&mut self, o: &'static Opening, cx: &mut Context<Self>) {
        self.learn_go(Page::Opening, cx);
        self.learn.opening = Some(OpeningRun {
            opening: o,
            moves: o.moves(),
            positions: o.positions(),
            phase: Phase::Watch,
            at: 0,
            tries: 0,
            slips: 0,
            note: None,
            saved: None,
            turn: 0,
        });
    }

    fn opening_step(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(r) = self.learn.opening.as_mut().filter(|r| r.phase == Phase::Watch) else { return };
        r.at = (r.at as i32 + delta).clamp(0, r.moves.len() as i32) as usize;
        cx.notify();
    }

    /// The next part of the lesson.
    fn opening_next(&mut self, cx: &mut Context<Self>) {
        self.board.reset();
        let Some(r) = self.learn.opening.as_mut() else { return };
        r.note = None;
        r.tries = 0;
        r.turn += 1;
        match r.phase {
            Phase::Watch => {
                r.phase = Phase::Try;
                r.at = 0;
                r.slips = 0;
                self.opening_reply(cx);
            }
            Phase::Try => r.phase = Phase::WhatIf(0, false),
            Phase::WhatIf(i, _) if i + 1 < r.opening.what_ifs.len() => r.phase = Phase::WhatIf(i + 1, false),
            Phase::WhatIf(..) => {
                r.phase = Phase::Done;
                r.at = r.moves.len();
                let key = done_key(r.opening);
                self.set_pref(&key, "done");
            }
            Phase::Done => {}
        }
        cx.notify();
    }

    /// The opponent's move of the line, after a moment.
    fn opening_reply(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.learn.opening.as_mut() else { return };
        if r.phase != Phase::Try || r.at >= r.moves.len() || r.mine(r.at) {
            return;
        }
        r.turn += 1;
        let (turn, id) = (r.turn, r.opening.id);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |t, cx| {
                if let Some(r) = t.learn.opening.as_mut().filter(|r| r.turn == turn && r.opening.id == id) {
                    r.at += 1;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn opening_board_source(&self) -> Option<(Chess, Color)> {
        let r = self.learn.opening.as_ref()?;
        r.wanted().map(|_| (r.board().0, r.opening.side))
    }

    pub(super) fn opening_flipped(&self) -> bool {
        self.learn.opening.as_ref().is_some_and(|r| r.opening.side == Color::Black)
    }

    pub(super) fn opening_move(&mut self, m: Move, cx: &mut Context<Self>) {
        self.board.reset();
        let Some(r) = self.learn.opening.as_mut() else { return };
        let Some(want) = r.wanted() else { return };
        let san = SanPlus::from_move(r.board().0, m).to_string();
        cx.notify();
        if m != want {
            r.tries += 1;
            r.slips += 1;
            r.note = Some((false, if r.tries > 1 {
                format!("Not {san}. The arrow shows the move.")
            } else {
                format!("{san} is not the move of this lesson. Try again.")
            }));
            return;
        }
        r.tries = 0;
        if let Phase::WhatIf(i, _) = r.phase {
            r.phase = Phase::WhatIf(i, true);
            r.note = Some((true, format!("{san}. {}", r.what_if(i).why)));
            return;
        }
        r.note = Some((true, format!("{san}. {}", r.opening.line[r.at].1)));
        r.at += 1;
        self.opening_reply(cx);
    }

    fn opening_save(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.learn.opening.as_ref().map(|r| r.opening) else { return };
        for w in o.what_ifs {
            self.openings.book.add_line(o.side, &o.branch(w));
        }
        let said = self.save_opening_line(o.side, &o.moves());
        if let Some(r) = self.learn.opening.as_mut() {
            r.saved = Some(said);
        }
        cx.notify();
    }

    pub(super) fn opening_key(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(r) = self.learn.opening.as_ref() else { return };
        let (watch, end) = (r.phase == Phase::Watch, r.at == r.moves.len());
        match key {
            "left" => self.opening_step(-1, cx),
            "right" => self.opening_step(1, cx),
            "enter" | "space" if watch && !end => self.opening_step(1, cx),
            "enter" | "space" if watch || r.phase != Phase::Done && r.wanted().is_none() && self.opening_part_over() => {
                self.opening_next(cx)
            }
            _ => {}
        }
    }

    /// Nothing is left to do in this part.
    fn opening_part_over(&self) -> bool {
        self.learn.opening.as_ref().is_some_and(|r| match r.phase {
            Phase::Watch | Phase::Try => r.at == r.moves.len(),
            Phase::WhatIf(_, answered) => answered,
            Phase::Done => true,
        })
    }

    // ----- views -------------------------------------------------------------------------

    pub(super) fn openings_list_view(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let skin = crate::skins::current();
        let mut col = div().flex().flex_col().gap(u(12.));
        for (side, title) in [(Color::White, "For White"), (Color::Black, "For Black")] {
            col = col.child(div().pt(u(4.)).text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(title));
            let mut grid = div().flex().flex_wrap().gap(u(12.));
            for o in OPENINGS.iter().filter(|o| o.side == side) {
                let done = self.pref(&done_key(o)).is_some();
                let pos = o.positions().pop().unwrap_or_default();
                grid = grid.child(
                    card()
                        .id(SharedString::from(format!("opening-{}", o.id)))
                        .w(u(500.))
                        .p(u(14.))
                        .flex()
                        .gap(u(14.))
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(th().brass)))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.opening_start(o, cx)))
                        .child(board_view::mini_board(&skin, &pos, side == Color::Black, 112.).flex_shrink_0())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(u(4.))
                                .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(o.name))
                                .child(div().text_size(u(12.)).line_height(u(17.)).text_color(rgb(th().muted)).child(o.idea))
                                .children(done.then(|| {
                                    div().text_size(u(12.)).font_weight(FontWeight::BOLD).text_color(rgb(th().brass)).child("Learned ✓")
                                })),
                        ),
                );
            }
            col = col.child(grid);
        }
        self.learn_page(
            "learn-openings",
            "Openings",
            "Twelve openings that work at every level. Watch the moves, play them yourself, then answer surprises. About five minutes each.",
            true,
            col,
            cx,
        )
    }

    pub(super) fn opening_view(&mut self, sq: f32, cx: &mut Context<Self>) -> gpui::Div {
        let Some(r) = self.learn.opening.as_ref() else { return self.openings_list_view(cx) };
        let (pos, last) = r.board();
        let o = r.opening;
        let flipped = o.side == Color::Black;
        let mut arrows = Vec::new();
        if r.tries > 1 {
            if let Some((from, to)) = r.wanted().and_then(|m| Some((m.from()?, m.to()))) {
                arrows.push(Arrow { from, to, color: hex_alpha(0x9fcf3f, 0.85) });
            }
        }
        let input = r.wanted().map(|_| BoardKind::Learn);
        let marks = last_move_marks(last.map(|m| (m.from(), m.to())));
        let board = self.board_el(
            BoardSpec { pos: &pos, flipped, s: sq, highlights: marks, badge_at: None, arrows, input, coords: None, pieces: None },
            cx,
        );

        let r = self.learn.opening.as_ref().expect("opening");
        let over = self.opening_part_over();
        let side = if flipped { "Black" } else { "White" };
        let status = match (r.phase, r.wanted()) {
            (Phase::Watch, _) => "Watch the moves",
            (Phase::Done, _) => "Lesson over",
            (_, Some(_)) => "Your move",
            _ => "",
        };
        let prompt = side_prompt(o.side, format!("You play {side}"), status.into());
        let text = |t: String| div().text_size(u(15.)).line_height(u(23.)).child(t);
        let strong = |t: String| div().text_size(u(17.)).font_weight(FontWeight::BOLD).child(t);
        let (part, parts) = match r.phase {
            Phase::Watch => (1, 3),
            Phase::Try => (2, 3),
            _ => (3, 3),
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(u(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .child(button("opening-back", "←", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.learn_go(Page::Openings, cx))))
                    .child(div().flex_1().min_w_0().text_size(u(18.)).font_family(title_font()).font_weight(FontWeight::SEMIBOLD).child(o.name)),
            )
            .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!(
                "Part {part} of {parts}: {}",
                ["watch the line", "play it yourself", "what if they play something else?"][part - 1]
            )));
        let next = |label: &'static str, cx: &mut Context<Self>| {
            button("opening-next", label, true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.opening_next(cx)))
        };
        match r.phase {
            Phase::Watch => {
                panel = panel.child(match r.at.checked_sub(1) {
                    None => text(o.idea.into()),
                    Some(i) => {
                        let (san, why) = o.line[i];
                        div().flex().flex_col().gap(u(6.)).child(strong(numbered(i, san))).child(text(why.into()))
                    }
                });
                let step = |id: &'static str, label: &'static str, d: i32, on: bool, cx: &mut Context<Self>| {
                    button(id, label, on).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.opening_step(d, cx)))
                };
                let row = div().flex().flex_wrap().gap(u(8.)).child(step("opening-prev", "Back", -1, false, cx));
                panel = panel.child(if over {
                    row.child(next("Now you play it", cx))
                } else {
                    row.child(step("opening-step", if r.at == 0 { "First move" } else { "Next move" }, 1, true, cx))
                        .child(button("opening-skip", "I know this, let me play", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.opening_next(cx))))
                });
                panel = panel.child(
                    div().flex().gap(u(14.)).child(div().flex().gap(u(4.)).child(keycap("←")).child(hint("→", "step"))).child(hint("Enter", "go on")),
                );
            }
            Phase::Try => {
                if r.at == 0 && r.note.is_none() {
                    panel = panel.child(text("Play the line from memory. A wrong move only costs a second try.".into()));
                } else if r.note.is_none() && !over {
                    panel = panel.child(text("Go on with your next move.".into()));
                }
                panel = panel.children(r.note.clone().map(|(ok, t)| verdict_box(ok, t)));
                if over {
                    panel = panel
                        .child(text(match r.slips {
                            0 => "The whole line without a slip.".into(),
                            1 => "Line complete, with one slip.".into(),
                            n => format!("Line complete, with {n} slips."),
                        }))
                        .child(next("What if they play something else?", cx))
                        .child(hint("Enter", "go on"));
                }
            }
            Phase::WhatIf(i, answered) => {
                let w = r.what_if(i);
                panel = panel
                    .child(strong(format!("{} instead", numbered(w.after, w.theirs))))
                    .child(text(format!(
                        "{} In the main line it was {}.{}",
                        format!("Question {} of {}.", i + 1, o.what_ifs.len()),
                        o.line[w.after].0,
                        if answered { "" } else { " What do you play?" }
                    )))
                    .children(r.note.clone().map(|(ok, t)| verdict_box(ok, t)));
                if answered {
                    panel = panel
                        .child(next(if i + 1 < o.what_ifs.len() { "Next question" } else { "Finish" }, cx))
                        .child(hint("Enter", "go on"));
                }
            }
            Phase::Done => {
                let at = OPENINGS.iter().position(|x| x.id == o.id).unwrap_or(0);
                let following = &OPENINGS[(at + 1) % OPENINGS.len()];
                panel = panel
                    .child(verdict_box(true, format!("You know the {} now.", o.name)))
                    .child(match &r.saved {
                        Some(s) => text(s.clone()),
                        None => text("Save it to your openings: the app then asks you again after some days, and your reviews show where you left the line.".into()),
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(u(8.))
                            .when(r.saved.is_none(), |d| {
                                d.child(button("opening-save", "Save to my openings", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.opening_save(cx))))
                            })
                            .child(button("opening-play", "Play it against Stockfish", false).on_click(cx.listener(
                                move |t, _: &ClickEvent, _, cx| {
                                    let pos = o.positions().pop().unwrap_or_default();
                                    t.offline_from(pos, o.side == Color::White, cx);
                                },
                            )))
                            .child(button("opening-again", "Once more", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.opening_start(o, cx))))
                            .child(
                                button("opening-following", format!("Next: {}", following.name), false)
                                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.opening_start(following, cx))),
                            ),
                    );
            }
        }
        self.drill_layout(prompt, board, panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_asks_for_your_moves_only() {
        for o in OPENINGS {
            let mut r = OpeningRun {
                opening: o,
                moves: o.moves(),
                positions: o.positions(),
                phase: Phase::Watch,
                at: 0,
                tries: 0,
                slips: 0,
                note: None,
                saved: None,
                turn: 0,
            };
            assert!(r.wanted().is_none());
            r.phase = Phase::Try;
            for at in 0..r.moves.len() {
                r.at = at;
                assert_eq!(r.wanted().is_some(), r.board().0.turn() == o.side, "{} {at}", o.id);
            }
            for i in 0..o.what_ifs.len() {
                r.phase = Phase::WhatIf(i, false);
                let (pos, _) = r.board();
                assert_eq!(pos.turn(), o.side);
                assert!(pos.is_legal(r.wanted().unwrap()));
                r.phase = Phase::WhatIf(i, true);
                assert!(r.wanted().is_none());
            }
        }
    }
}
