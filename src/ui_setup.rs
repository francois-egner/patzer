//! The bar that appears when Stockfish is missing or broken, with a button that installs it.

use super::*;
use crate::setup::{self, Health, Progress};

/// Height of a notice bar in design pixels.
pub(super) const NOTICE_H: f32 = 58.0;

/// A bar under the title bar with a title and one line of text. Buttons are added on the right.
pub(super) fn notice_bar(title: String, text: String) -> gpui::Div {
    div()
        .h(u(NOTICE_H))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(u(12.))
        .px(u(24.))
        .bg(rgb(th().surface))
        .border_t_1()
        .border_b_1()
        .border_color(rgb(th().line))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().truncate().text_size(u(12.)).text_color(rgb(th().muted)).child(text)),
        )
}

/// How far a download is, 0 to 1.
pub(super) fn progress_line(share: f32) -> gpui::Div {
    div()
        .w(u(220.))
        .h(u(6.))
        .flex_shrink_0()
        .rounded(round_r())
        .bg(rgb(th().line))
        .child(div().h_full().w(gpui::relative(share)).rounded(round_r()).bg(rgb(th().brass)))
}

enum State {
    /// Nothing to say: Stockfish works, or the check is still running.
    Fine,
    Needed(Health),
    Installing(Arc<Progress>),
    Failed(String),
    /// Just installed. Stays until it is closed.
    Done,
}

pub(super) struct SetupUi {
    state: State,
}

impl SetupUi {
    pub(super) fn new() -> SetupUi {
        SetupUi { state: State::Fine }
    }

    /// Height of the bar in design pixels, 0 when it is hidden.
    pub(super) fn bar_h(&self) -> f32 {
        if matches!(self.state, State::Fine) { 0.0 } else { NOTICE_H }
    }
}

impl ChessApp {
    /// Checks at the start whether Stockfish is there and works.
    pub(super) fn setup_check(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let check = cx.background_executor().spawn(async { setup::check() });
        cx.spawn(async move |this, cx| {
            let health = check.await;
            let _ = this.update(cx, |t, cx| {
                if health != Health::Ready && matches!(t.setup.state, State::Fine) {
                    t.setup.state = State::Needed(health);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn setup_install(&mut self, cx: &mut Context<Self>) {
        if matches!(self.setup.state, State::Installing(_)) {
            return;
        }
        let progress = Arc::new(Progress::default());
        self.setup.state = State::Installing(progress.clone());
        cx.notify();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(setup::install(&progress));
        });
        cx.spawn(async move |this, cx| {
            loop {
                let result = match rx.try_recv() {
                    Ok(r) => Some(r),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(_) => Some(Err("The installation stopped unexpectedly. Try again.".to_string())),
                };
                let over = result.is_some();
                let alive = this.update(cx, |t, cx| {
                    if let Some(r) = result {
                        t.setup_done(r, cx);
                    }
                    cx.notify();
                });
                if over || alive.is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(150)).await;
            }
        })
        .detach();
    }

    fn setup_done(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.setup.state = match result {
            Ok(()) => State::Done,
            Err(e) if e.is_empty() => State::Needed(setup_health()),
            Err(e) => State::Failed(e),
        };
        if !matches!(self.setup.state, State::Done) {
            return;
        }
        // Remove the messages that asked for Stockfish, and review what had to wait for it.
        if self.error.as_deref() == Some(os::NO_STOCKFISH) {
            self.error = None;
        }
        if self.insights.note.as_deref() == Some(os::NO_STOCKFISH) {
            self.insights.note = None;
        }
        self.learn_engine_ready(cx);
        self.load_games(cx);
    }

    /// The bar under the title bar.
    pub(super) fn render_setup(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let (title, text): (&str, String) = match &self.setup.state {
            State::Fine => return None,
            State::Needed(Health::Broken) => {
                ("Stockfish does not start", "The one on this computer is broken. Patzer can install its own copy.".into())
            }
            State::Needed(_) => (
                "Stockfish is missing",
                "This free chess engine does the reviews, lessons and offline games. Everything else works without it.".into(),
            ),
            State::Installing(p) if p.share() >= 1.0 => ("Installing Stockfish", "Unpacking and testing it…".into()),
            State::Installing(p) => {
                let mb = p.bytes.load(Ordering::Relaxed) / 1_000_000;
                ("Installing Stockfish", format!("{mb} of {} MB", setup::download_mb().unwrap_or(0)))
            }
            State::Failed(e) => ("Stockfish was not installed", e.clone()),
            State::Done => ("Stockfish is ready", "Reviews, lessons and offline games work now.".into()),
        };
        let website = || {
            button("setup-site", "Open its website", false).flex_shrink_0().on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                if let Err(e) = os::open_url(setup::STOCKFISH_PAGE) {
                    t.setup.state = State::Failed(e);
                    cx.notify();
                }
            }))
        };
        let install = |label: String| {
            button("setup-install", label, true)
                .flex_shrink_0()
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.setup_install(cx)))
        };
        let bar = notice_bar(title.to_string(), text);
        Some(match &self.setup.state {
            State::Installing(p) => {
                let cancel = p.clone();
                bar.child(progress_line(p.share()))
                .child(button("setup-cancel", "Cancel", false).flex_shrink_0().on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cancel.cancel.store(true, Ordering::Relaxed);
                    cx.notify();
                })))
            }
            State::Done => bar.child(button("setup-close", "Close", false).flex_shrink_0().on_click(cx.listener(
                |t, _: &ClickEvent, _, cx| {
                    t.setup.state = State::Fine;
                    cx.notify();
                },
            ))),
            state => match setup::download_mb() {
                Some(mb) if matches!(state, State::Failed(_)) => bar.child(website()).child(install(format!("Try again ({mb} MB)"))),
                Some(mb) => bar.child(install(format!("Install Stockfish ({mb} MB)"))),
                None => bar.child(website()),
            },
        })
    }
}

/// What to show again after a cancelled installation.
fn setup_health() -> Health {
    if os::find_stockfish().is_some() { Health::Broken } else { Health::Missing }
}
