//! "Today's 10 minutes": the card on Home, and the bar that leads through the steps.

use super::*;
use crate::today::{PUZZLES, Step, plan};

/// Height of the bar while a session runs.
const BAR_H: f32 = 52.0;

pub(super) struct Running {
    steps: Vec<(Step, usize)>,
    at: usize,
    /// Puzzles answered when the puzzle step began.
    puzzles_before: u32,
}

fn today() -> String {
    chesscom::format_date(storage::now())
}

impl ChessApp {
    fn today_plan(&self) -> Vec<(Step, usize)> {
        plan(
            self.training.deck.due(storage::now()).len(),
            self.drills_due(),
            self.openings_due(storage::now()),
            self.drills_next_won().is_some() as usize,
        )
    }

    fn today_start(&mut self, cx: &mut Context<Self>) {
        self.today = Some(Running { steps: self.today_plan(), at: 0, puzzles_before: 0 });
        self.today_step(cx);
    }

    /// Opens the current step.
    fn today_step(&mut self, cx: &mut Context<Self>) {
        let Some((step, n)) = self.today.as_ref().and_then(|r| r.steps.get(r.at).copied()) else { return };
        match step {
            Step::Mistakes => {
                self.open_training(cx);
                self.mistakes_start(n, cx);
            }
            Step::Picks => {
                self.open_training(cx);
                self.training.tab = training_view::Tab::Picks;
                self.picks_start(n, cx);
            }
            Step::Openings => {
                self.open_training(cx);
                self.training.tab = training_view::Tab::Openings;
                self.drill_due(n, cx);
            }
            Step::Won => {
                if let Some(id) = self.drills_next_won() {
                    self.won_start(&id, cx);
                }
            }
            Step::Puzzles => {
                let answered = self.puzzles_answered();
                if let Some(r) = self.today.as_mut() {
                    r.puzzles_before = answered;
                }
                let theme = self.my_weak_themes().first().map_or("mix", |t| t.0);
                self.screen = Screen::Puzzles;
                self.train_angle(theme, cx);
                self.open_puzzles(cx);
            }
        }
        cx.notify();
    }

    fn today_step_done(&self) -> bool {
        let Some(r) = self.today.as_ref() else { return false };
        match r.steps.get(r.at).map(|s| s.0) {
            Some(Step::Mistakes) => !self.mistakes_running(),
            Some(Step::Picks) => !self.picks_running(),
            Some(Step::Openings) => !self.openings_drilling(),
            Some(Step::Won) => !self.won_running(),
            Some(Step::Puzzles) => self.puzzles_answered() >= r.puzzles_before + PUZZLES as u32,
            None => true,
        }
    }

    fn today_next(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.today.as_mut() else { return };
        r.at += 1;
        if r.at >= r.steps.len() {
            self.today = None;
            self.set_pref("today.done", today());
            self.board.reset();
            self.screen = Screen::Home;
            cx.notify();
        } else {
            self.today_step(cx);
        }
    }

    /// Back to the step after looking at something else.
    fn today_show(&mut self, cx: &mut Context<Self>) {
        let Some((step, _)) = self.today.as_ref().and_then(|r| r.steps.get(r.at).copied()) else { return };
        self.board.reset();
        self.screen = if step == Step::Puzzles { Screen::Puzzles } else { Screen::Training };
        cx.notify();
    }

    /// Room the bar takes. Never during a live game.
    pub(super) fn today_bar_h(&self) -> f32 {
        if self.today.is_some() && !self.play.in_running_game() { BAR_H } else { 0.0 }
    }

    pub(super) fn render_today_bar(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let r = self.today.as_ref().filter(|_| !self.play.in_running_game())?;
        let (step, n) = r.steps.get(r.at).copied()?;
        let done = self.today_step_done();
        let last = r.at + 1 == r.steps.len();
        let label = match (last, done) {
            (true, _) => "Finish",
            (false, true) => "Next step",
            (false, false) => "Skip",
        };
        Some(
            div()
                .h(u(BAR_H))
                .flex_shrink_0()
                .mx(u(24.))
                .px(u(14.))
                .flex()
                .items_center()
                .gap(u(12.))
                .rounded(rad(10.))
                .bg(rgb(th().surface))
                .border(bw())
                .border_color(rgb(if done { th().win } else { th().line }))
                .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("Today {}/{}", r.at + 1, r.steps.len())))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(u(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{}: {}{}", step.title(), step.amount(n), if done { " ✓" } else { "" })),
                )
                .child(button("td-show", "Show", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.today_show(cx))))
                .child(button("td-next", label, done).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.today_next(cx))))
                .child(button("td-stop", "Stop", false).h(u(30.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.today = None;
                    cx.notify();
                }))),
        )
    }

    pub(super) fn today_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let done = self.pref("today.done") == Some(today().as_str());
        let steps = self.today_plan();
        let what = steps.iter().map(|(s, n)| format!("{}: {}", s.title(), s.amount(*n))).collect::<Vec<_>>().join(" · ");
        let running = self.today.is_some();
        card()
            .p(u(18.))
            .flex()
            .items_center()
            .gap(u(16.))
            .flex_shrink_0()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(u(4.))
                    .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child(
                        if done { "Done for today ✓" } else { "Today's 10 minutes" },
                    ))
                    .child(div().text_size(u(13.)).line_height(u(19.)).text_color(rgb(th().muted)).child(what)),
            )
            .child(
                button("td-start", if running { "Carry on" } else if done { "Another round" } else { "Start" }, !done)
                    .h(u(40.))
                    .px(u(20.))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        if running { t.today_show(cx) } else { t.today_start(cx) }
                    })),
            )
    }
}
