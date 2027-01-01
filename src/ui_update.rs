//! Tells about a new version of Patzer: a bar with the install button, and a panel with what changed.

use super::setup_view::{NOTICE_H, notice_bar, progress_line};
use super::*;
use crate::setup::Progress;
use crate::update::{self, Update};
use std::path::PathBuf;

/// How often a running app looks again.
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// Setting: "off" to only look when asked.
const AUTO: &str = "update.check";
/// Setting: the version the bar stays quiet about.
const SKIP: &str = "update.skip";

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    /// The answer of the last check that was asked for.
    Checked(Result<(), String>),
    Installing(Arc<Progress>),
    Failed(String),
    /// Installed. The path starts the new version.
    Ready(PathBuf),
}

#[derive(Default)]
pub(super) struct UpdateUi {
    found: Option<Update>,
    state: State,
    /// The panel with the changes is open.
    open: bool,
    /// The bar was closed with "Later". It is back at the next start.
    later: bool,
}

impl UpdateUi {
    fn busy(&self) -> bool {
        matches!(self.state, State::Checking | State::Installing(_) | State::Ready(_))
    }
}

/// "3 new things, 1 fix": what to expect, in a few words.
fn summary(u: &Update) -> String {
    let count = |name: &str| -> usize {
        u.news.iter().flat_map(|e| &e.sections).filter(|(s, _)| s == name).map(|(_, points)| points.len()).sum()
    };
    let parts: Vec<String> = [
        ("Added", "new feature", "new features"),
        ("Modified", "change", "changes"),
        ("Fixed", "fix", "fixes"),
        ("Removed", "removal", "removals"),
    ]
    .into_iter()
    .filter_map(|(section, one, many)| match count(section) {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    })
    .collect();
    parts.join(", ")
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

impl ChessApp {
    /// Looks for a new version at the start and every few hours.
    pub(super) fn update_begin(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        cx.background_executor().spawn(async { update::clean_up() }).detach();
        if !update::automatic() {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                let alive = this.update(cx, |t, cx| {
                    if t.pref(AUTO) != Some("off") {
                        t.update_check(false, cx)
                    }
                });
                if alive.is_err() {
                    return;
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// `asked`: somebody waits for the answer. Otherwise errors stay quiet, and the next check comes by itself.
    fn update_check(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.update.busy() {
            return;
        }
        if asked {
            self.update.state = State::Checking;
            cx.notify();
        }
        let check = cx.background_executor().spawn(async { update::check() });
        cx.spawn(async move |this, cx| {
            let answer = check.await;
            let _ = this.update(cx, |t, cx| {
                // An installation may have started in the meantime.
                if !asked && t.update.busy() {
                    return;
                }
                let result = match answer {
                    Ok(found) => {
                        let version = |u: &Option<Update>| u.as_ref().map(|u| u.version.clone());
                        if version(&found) != version(&t.update.found) {
                            t.update.later = false;
                            t.update.state = State::Idle;
                        }
                        t.update.found = found;
                        Ok(())
                    }
                    Err(e) => Err(e),
                };
                if asked {
                    t.update.state = State::Checked(result);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the panel, and looks for a new version unless one is known.
    pub(super) fn update_open(&mut self, cx: &mut Context<Self>) {
        self.update.open = true;
        if self.update.found.is_none() {
            self.update_check(true, cx);
        }
        cx.notify();
    }

    /// Keys belong to the panel while it is open.
    pub(super) fn update_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if !self.update.open {
            return false;
        }
        if key == "escape" {
            self.update.open = false;
            cx.notify();
        }
        true
    }

    fn update_install(&mut self, cx: &mut Context<Self>) {
        let Some(found) = self.update.found.clone().filter(|_| !self.update.busy()) else { return };
        let progress = Arc::new(Progress::default());
        self.update.state = State::Installing(progress.clone());
        cx.notify();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::install(&found, &progress));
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
                    match result {
                        Some(Ok(app)) => {
                            t.update.state = State::Ready(app);
                            t.update.later = false;
                        }
                        Some(Err(e)) => t.update.state = if e.is_empty() { State::Idle } else { State::Failed(e) },
                        None => {}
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

    fn update_restart(&mut self, cx: &mut Context<Self>) {
        // The clock of a live game would keep running.
        if self.play.in_running_game() {
            return;
        }
        if let State::Ready(app) = &self.update.state {
            storage::save_config(&self.cfg);
            cx.set_restart_path(app.clone());
            cx.restart();
        }
    }

    fn update_bar_shown(&self) -> bool {
        // Never in the way of a live game.
        let Some(found) = self.update.found.as_ref().filter(|_| !self.play.in_running_game()) else { return false };
        match self.update.state {
            State::Installing(_) | State::Failed(_) => true,
            State::Ready(_) => !self.update.later,
            _ => !self.update.later && self.pref(SKIP) != Some(found.version.as_str()),
        }
    }

    /// Height of the bar in design pixels, 0 when it is hidden.
    pub(super) fn update_bar_h(&self) -> f32 {
        if self.update_bar_shown() { NOTICE_H } else { 0.0 }
    }

    /// The buttons that fit the current state, the main one last.
    fn update_buttons(&self, place: &'static str, found: &Update, cx: &mut Context<Self>) -> Vec<gpui::Stateful<gpui::Div>> {
        let id = |name: &str| format!("update-{place}-{name}");
        let website = |primary: bool| {
            button(id("site"), "Open the download page", primary).flex_shrink_0().on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                if let Err(e) = os::open_url(update::PAGE) {
                    t.update.state = State::Failed(e);
                    cx.notify();
                }
            }))
        };
        let install = |label: String| {
            button(id("install"), label, true).flex_shrink_0().on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.update_install(cx)))
        };
        // A build without its package, such as one started with cargo, has nothing to replace.
        let package = found.package.as_ref().filter(|_| update::installed().is_some());
        match (&self.update.state, package) {
            (State::Installing(p), _) => {
                let p = p.clone();
                vec![button(id("cancel"), "Cancel", false).flex_shrink_0().on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    p.cancel.store(true, Ordering::Relaxed);
                    cx.notify();
                }))]
            }
            (State::Ready(_), _) if self.play.in_running_game() => Vec::new(),
            (State::Ready(_), _) => vec![
                button(id("restart"), "Restart now", true)
                    .flex_shrink_0()
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.update_restart(cx))),
            ],
            (_, None) => vec![website(true)],
            (State::Failed(_), Some(_)) => vec![website(false), install("Try again".into())],
            (_, Some(p)) => vec![install(format!("Update now ({} MB)", megabytes(p.size)))],
        }
    }

    /// One line about what is going on.
    fn update_status(&self, found: &Update) -> (String, String) {
        let name = format!("Patzer {}", found.version);
        match &self.update.state {
            State::Installing(p) => {
                let total = found.package.as_ref().map_or(0, |p| p.size);
                let text = if p.share_of(total) >= 1.0 {
                    "Unpacking and testing it…".into()
                } else {
                    format!("{} of {} MB. You can keep using Patzer.", p.bytes.load(Ordering::Relaxed) / 1_000_000, megabytes(total))
                };
                (format!("Installing {name}"), text)
            }
            State::Failed(e) => (format!("{name} was not installed"), e.clone()),
            State::Ready(_) => (format!("{name} is installed"), "It starts with the next restart.".into()),
            _ => {
                let what = summary(found);
                let what = if what.is_empty() { String::new() } else { format!("{what}. ") };
                (format!("{name} is available"), format!("{what}You have {}.", update::CURRENT))
            }
        }
    }

    /// The bar under the title bar.
    pub(super) fn render_update_bar(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let found = self.update.found.as_ref().filter(|_| self.update_bar_shown())?;
        let (title, text) = self.update_status(found);
        let mut bar = notice_bar(title, text);
        if let State::Installing(p) = &self.update.state {
            bar = bar.child(progress_line(p.share_of(found.package.as_ref().map_or(0, |p| p.size))));
        } else {
            bar = bar.child(button("update-later", "Later", false).flex_shrink_0().on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                t.update.later = true;
                if matches!(t.update.state, State::Failed(_)) {
                    t.update.state = State::Idle;
                }
                cx.notify();
            })));
        }
        if !matches!(self.update.state, State::Failed(_)) {
            bar = bar.child(
                button("update-news", "What's new", false)
                    .flex_shrink_0()
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.update_open(cx))),
            );
        }
        Some(bar.children(self.update_buttons("bar", found, cx)))
    }

    /// The version at the bottom of the sidebar. Opens the panel.
    pub(super) fn update_link(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let (label, color) = match (&self.update.state, &self.update.found) {
            (State::Ready(_), _) => ("Restart to update".to_string(), th().brass),
            (_, Some(u)) => (format!("Update to {}", u.version), th().brass),
            _ => (format!("Patzer {}", update::CURRENT), th().faint),
        };
        div()
            .id("update-link")
            .mx(u(12.))
            .mb(u(8.))
            .h(u(24.))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(rad(8.))
            .text_size(u(12.))
            .text_color(rgb(color))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(th().raised)).text_color(rgb(th().text)))
            .child(label)
            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.update_open(cx)))
    }

    /// What changed, in the middle of the window. Clicking outside or Esc closes it.
    pub(super) fn render_update_panel(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        if !self.update.open {
            return None;
        }
        let close = |t: &mut ChessApp, cx: &mut Context<ChessApp>| {
            t.update.open = false;
            cx.notify();
        };
        let (title, text) = match (&self.update.found, &self.update.state) {
            (Some(u), _) => self.update_status(u),
            (None, State::Checked(Err(e))) => ("Could not look for updates".into(), e.clone()),
            (None, State::Checked(Ok(()))) => ("Patzer is up to date".into(), format!("{} is the newest version.", update::CURRENT)),
            _ => ("Looking for updates…".into(), format!("You have {}.", update::CURRENT)),
        };
        let mut news = div().id("update-changes").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(u(18.));
        for e in self.update.found.iter().flat_map(|u| &u.news) {
            let mut entry = div().flex().flex_col().gap(u(8.)).flex_shrink_0().child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(u(8.))
                    .child(div().text_size(u(15.)).font_weight(FontWeight::BOLD).child(e.version.clone()))
                    .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(e.date.clone())),
            );
            for (section, points) in &e.sections {
                let (label, color) = match section.as_str() {
                    "Added" => ("New", th().win),
                    "Modified" => ("Changed", th().brass),
                    "Fixed" => ("Fixed", th().muted),
                    "Removed" => ("Removed", th().loss),
                    other => (other, th().muted),
                };
                entry = entry.child(
                    div().text_size(u(12.)).font_weight(FontWeight::BOLD).text_color(rgb(color)).child(label.to_string()),
                );
                for p in points {
                    entry = entry.child(
                        div()
                            .flex()
                            .gap(u(8.))
                            .text_size(u(13.))
                            .line_height(u(19.))
                            .child(div().flex_shrink_0().text_color(rgb(th().faint)).child("•"))
                            .child(div().flex_1().min_w_0().child(p.clone())),
                    );
                }
            }
            news = news.child(entry);
        }

        let auto = self.pref(AUTO) != Some("off");
        let mut buttons = div().flex().items_center().gap(u(8.));
        match &self.update.found {
            Some(u) => {
                let skipped = self.pref(SKIP) == Some(u.version.as_str());
                if !skipped && !self.update.busy() {
                    let version = u.version.clone();
                    buttons = buttons.child(button("update-skip", "Skip this version", false).on_click(cx.listener(
                        move |t, _: &ClickEvent, _, cx| {
                            t.set_pref(SKIP, version.clone());
                            t.update.state = State::Idle;
                            close(t, cx);
                        },
                    )));
                }
                buttons = buttons.child(div().flex_1()).children(match &self.update.state {
                    State::Installing(p) => Some(progress_line(p.share_of(u.package.as_ref().map_or(0, |p| p.size)))),
                    _ => None,
                });
                buttons = buttons
                    .child(button("update-close", "Close", false).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| close(t, cx))))
                    .children(self.update_buttons("panel", u, cx));
            }
            None => {
                buttons = buttons.child(div().flex_1());
                if !self.update.busy() {
                    buttons = buttons.child(
                        button("update-again", "Check again", false)
                            .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.update_check(true, cx))),
                    );
                }
                buttons = buttons
                    .child(button("update-close", "Close", true).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| close(t, cx))));
            }
        }

        let panel = card()
            .w(u(620.))
            .max_h(u(640.))
            .p(u(24.))
            .flex()
            .flex_col()
            .gap(u(16.))
            .shadow(soft_shadow(14., 40., 0.55))
            // Clicks inside the panel don't close it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(shell::page_title(&title, &text).flex_shrink_0())
            .children(self.update.found.as_ref().is_some_and(|u| !u.news.is_empty()).then_some(news))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(u(10.))
                    .child(shell::switch("update-auto", auto).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
                        t.set_pref(AUTO, if auto { "off" } else { "on" });
                        cx.notify();
                    })))
                    .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("Look for updates automatically")),
            )
            .child(buttons.flex_shrink_0());
        Some(
            div()
                .id("update-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                // Nothing behind the panel reacts to the mouse.
                .occlude()
                .bg(hex_alpha(0x000000, 0.45))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(move |t, _: &MouseDownEvent, _, cx| close(t, cx)))
                .child(panel),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_says_what_to_expect() {
        let entry = |sections: &[(&str, usize)]| update::Entry {
            version: "1.0.0".into(),
            date: String::new(),
            sections: sections.iter().map(|(s, n)| (s.to_string(), vec!["x".to_string(); *n])).collect(),
        };
        let mut u = Update { version: "1.0.0".into(), news: vec![entry(&[("Added", 2)]), entry(&[("Added", 1), ("Fixed", 1)])], package: None };
        assert_eq!(summary(&u), "3 new features, 1 fix");
        u.news.clear();
        assert_eq!(summary(&u), "");
        assert_eq!(megabytes(22_335_991), 23);
    }
}
