//! Training, Openings tab: replies people really play that your lines have no answer to.

use super::*;
use crate::gaps::{self, Gap};
use shakmaty::Move;
use shakmaty::san::SanPlus;

struct Row {
    gap: Gap,
    state: State,
}

enum State {
    Open,
    Thinking,
    /// The answer that was added, in SAN.
    Added(String),
    Failed(String),
}

#[derive(Default)]
pub(super) struct GapsUi {
    color: Option<Color>,
    loading: bool,
    rows: Vec<Row>,
    error: Option<String>,
    generation: u64,
}

/// "1. e4 c5"
fn text(moves: &[Move]) -> String {
    let mut pos = Chess::default();
    let sans: Vec<String> = moves
        .iter()
        .map(|m| {
            let s = SanPlus::from_move(pos.clone(), *m).to_string();
            pos.play_unchecked(*m);
            s
        })
        .collect();
    crate::scout::line_text(&sans)
}

impl ChessApp {
    /// Replies differ with strength, so look at players around your own rating.
    pub(super) fn my_rating_groups(&self) -> String {
        let facts = self.insights.record.of(Source::Lichess, &self.cfg.lichess_username);
        gaps::rating_groups(crate::insights::rated(&facts, "").1.last().map_or(1500, |f| f.rating))
    }

    pub(super) fn gaps_find(&mut self, color: Color, cx: &mut Context<Self>) {
        if self.gaps.loading || self.play.in_running_game() {
            return;
        }
        self.gaps = GapsUi { color: Some(color), generation: self.gaps.generation + 1, ..Default::default() };
        cx.notify();
        let Some(token) = self.token.clone() else {
            self.gaps.error = Some("Sign in to Lichess first: the numbers of what people play come from there.".into());
            return;
        };
        let groups = self.my_rating_groups();
        let tree = self.openings.book.tree(color).clone();
        let generation = self.gaps.generation;
        self.gaps.loading = true;
        let work = move || {
            let mut first = true;
            gaps::find(&tree, color, |play| {
                // Lichess asks apps for one request at a time, and not too many.
                if !std::mem::take(&mut first) {
                    std::thread::sleep(Duration::from_millis(250));
                }
                crate::li_explore::fetch_replies(play, &groups, &token)
            })
        };
        self.in_background(cx, work, move |t, r, _| {
            if t.gaps.generation == generation {
                t.gaps.loading = false;
                t.gaps.error = r.error;
                t.gaps.rows = r.gaps.into_iter().map(|gap| Row { gap, state: State::Open }).collect();
            }
        });
    }

    /// Saves Stockfish's answer to a gap as a line of yours.
    fn gaps_answer(&mut self, i: usize, cx: &mut Context<Self>) {
        let (Some(color), generation) = (self.gaps.color, self.gaps.generation) else { return };
        let Some(row) = self.gaps.rows.get_mut(i).filter(|r| matches!(r.state, State::Open | State::Failed(_))) else { return };
        row.state = State::Thinking;
        let mut line = row.gap.line.clone();
        let mut pos = Chess::default();
        line.iter().for_each(|m| pos.play_unchecked(*m));
        cx.notify();
        self.ask_lines(&pos.clone(), 20, 1500, cx, move |t, r, _| {
            if t.gaps.generation != generation {
                return;
            }
            let best = r.and_then(|l| {
                l.first()
                    .and_then(|l| crate::mistakes::parse_uci(&pos, l.pv.first()?))
                    .ok_or_else(|| "Stockfish did not answer. Try again.".to_string())
            });
            let state = match best {
                Ok(m) => {
                    line.push(m);
                    t.save_opening_line(color, &line);
                    State::Added(SanPlus::from_move(pos, m).to_string())
                }
                Err(e) => State::Failed(e),
            };
            if let Some(r) = t.gaps.rows.get_mut(i) {
                r.state = state;
            }
        });
    }

    pub(super) fn gaps_card(&self, color: Color, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let g = Some(&self.gaps).filter(|g| g.color == Some(color))?;
        let small = |t: String| div().text_size(u(13.)).line_height(u(19.)).text_color(rgb(th().muted)).child(t);
        let mut body = card()
            .p(u(18.))
            .flex()
            .flex_col()
            .gap(u(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child("Gaps in your openings"))
                    .when(!g.loading, |d| {
                        d.child(button("gap-close", "Close", false).h(u(26.)).text_size(u(12.)).on_click(cx.listener(
                            |t, _: &ClickEvent, _, cx| {
                                t.gaps = GapsUi { generation: t.gaps.generation + 1, ..Default::default() };
                                cx.notify();
                            },
                        )))
                    }),
            );
        if g.loading {
            return Some(body.child(small("Comparing your lines with what players of your strength play on Lichess…".into())));
        }
        if let Some(e) = &g.error {
            let more = if g.rows.is_empty() { "" } else { " These were found before that:" };
            body = body.child(div().text_size(u(13.)).text_color(rgb(th().loss)).child(format!("{e}{more}")));
        }
        if g.rows.is_empty() {
            return Some(body.children(g.error.is_none().then(|| {
                small("None found. Your lines have an answer to every common reply on the way.".into())
            })));
        }
        body = body.child(small("Replies you will meet that your lines don't answer yet, the most common first.".into()));
        for (i, r) in g.rows.iter().enumerate() {
            let line = r.gap.line.clone();
            let state = match &r.state {
                State::Added(m) => div().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(th().win)).child(format!("Added {m} ✓")),
                State::Thinking => small("Asking Stockfish…".into()),
                State::Open | State::Failed(_) => div().child(
                    button(SharedString::from(format!("gap-add-{i}")), "Add an answer", false)
                        .h(u(28.))
                        .text_size(u(12.))
                        .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.gaps_answer(i, cx))),
                ),
            };
            let failed = if let State::Failed(e) = &r.state { Some(e.clone()) } else { None };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .py(u(8.))
                    .border_t_1()
                    .border_color(rgb(th().line))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(u(2.))
                            .child(div().text_size(u(14.)).line_height(u(20.)).font_weight(FontWeight::SEMIBOLD).child(text(&r.gap.line)))
                            .child(small(match r.gap.one_in() {
                                1 => "In almost every game".into(),
                                n => format!("About 1 in {n} of your games as {}", if color == Color::White { "White" } else { "Black" }),
                            }))
                            .children(failed.map(|e| div().text_size(u(13.)).text_color(rgb(th().loss)).child(e))),
                    )
                    .child(state)
                    .child(
                        button(SharedString::from(format!("gap-see-{i}")), "Look at it", false)
                            .h(u(28.))
                            .text_size(u(12.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.explore_line(&line, color == Color::Black, cx))),
                    ),
            );
        }
        Some(body)
    }
}
