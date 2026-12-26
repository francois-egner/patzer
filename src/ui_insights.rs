//! Training, Insights tab: statistics over your reviewed games, and reviewing many at once.

use super::training_view::{empty_state, tile};
use super::*;
use crate::insights::{Facts, PHASES, Record, rated, summarise};
use crate::review::ErrorKind;

/// Games one press of the button reviews.
const BATCH: usize = 20;

pub(super) struct InsightsUi {
    pub(super) record: Record,
    /// Whose games: the active Lichess account, or your chess.com name.
    source: Source,
    /// Only this time class ("blitz"); empty for all.
    class: String,
    pub(super) note: Option<String>,
    loading: bool,
    /// Only games of the last days; 0 for all.
    days: i64,
    /// The chart and the game in it under the pointer.
    hover: Option<(usize, usize)>,
    /// Where the charts are on the screen: accuracy, rating.
    charts: [Rc<Cell<Option<Bounds<Pixels>>>>; 2],
}

/// Choices for the time looked at, in days.
const PERIODS: [(i64, &str); 4] = [(30, "30 days"), (90, "3 months"), (365, "1 year"), (0, "All time")];

/// One line over your games, oldest left.
struct Chart {
    /// 0 accuracy, 1 rating.
    which: usize,
    title: String,
    values: Vec<f32>,
    lo: f32,
    hi: f32,
    /// What pointing at each game says.
    captions: Vec<String>,
    dates: (i64, i64),
}

/// Round bounds around the values, `step` apart, so that differences stay visible.
fn bounds_for(values: &[f32], step: f32) -> (f32, f32) {
    let lo = (values.iter().copied().fold(f32::MAX, f32::min) / step).floor() * step;
    let hi = (values.iter().copied().fold(f32::MIN, f32::max) / step).ceil() * step;
    (lo, hi.max(lo + 2.0 * step))
}

fn result_word(g: &Facts) -> &'static str {
    match g.outcome.as_str() {
        "win" => "won",
        "draw" => "drew",
        _ => "lost",
    }
}

impl InsightsUi {
    pub(super) fn new() -> InsightsUi {
        InsightsUi {
            record: Record::load(),
            source: Source::Lichess,
            class: String::new(),
            note: None,
            loading: false,
            days: 0,
            hover: None,
            charts: Default::default(),
        }
    }
}

fn heading(t: &str) -> gpui::Div {
    div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(t.to_string())
}

/// A label, a bar for `share` (0..1) of the width, and the value at its end.
fn bar_row(label: String, share: f32, value: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(u(12.))
        .h(u(28.))
        .child(div().w(u(210.)).flex_shrink_0().text_size(u(13.)).child(label))
        .child(
            div().flex_1().h(u(10.)).children((share > 0.0).then(|| {
                div().h_full().w(gpui::relative(share.clamp(0.004, 1.0))).rounded(rad(4.)).bg(rgb(th().brass))
            })),
        )
        .child(div().w(u(56.)).flex_shrink_0().text_size(u(13.)).font_weight(FontWeight::SEMIBOLD).child(value))
}

impl ChessApp {
    fn insights_player(&self) -> (Source, String) {
        let cc = self.pref("me.chesscom").unwrap_or("").to_string();
        match self.insights.source {
            Source::ChessCom if !cc.is_empty() => (Source::ChessCom, cc),
            _ if self.cfg.lichess_username.is_empty() && !cc.is_empty() => (Source::ChessCom, cc),
            _ => (Source::Lichess, self.cfg.lichess_username.clone()),
        }
    }

    /// Reviews the latest games that aren't in the statistics yet.
    fn insights_review(&mut self, cx: &mut Context<Self>) {
        if self.insights.loading || self.batch.as_ref().is_some_and(|b| !b.auto) {
            return;
        }
        if engine::find_stockfish().is_none() {
            self.insights.note = Some("Stockfish is not installed. Open Terminal and run: brew install stockfish".into());
            cx.notify();
            return;
        }
        let (source, user) = self.insights_player();
        self.insights.note = None;
        self.insights.loading = true;
        let token = self.token.clone().filter(|_| source == Source::Lichess);
        let u2 = user.clone();
        self.in_background(cx, move || accounts_view::fetch_games(source, &u2, token.as_deref()), move |t, r, cx| {
            t.insights.loading = false;
            match r {
                Ok(games) => {
                    if t.insights.record.fill_ratings(&games, &user) {
                        t.insights.record.save();
                    }
                    let new: Vec<(Game, String)> = games
                        .into_iter()
                        .take(BATCH)
                        .filter(|g| !t.insights.record.has(&g.id, &user))
                        .map(|g| (g, user.clone()))
                        .collect();
                    if new.is_empty() {
                        t.insights.note = Some(format!("Your last {BATCH} games are already in here."));
                    }
                    t.batch_start(new, false, cx);
                }
                Err(e) => t.insights.note = Some(e),
            }
        });
        cx.notify();
    }

    pub(super) fn insights_home(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let (source, user) = self.insights_player();
        let col = div().flex().flex_col().gap(u(20.));
        if user.is_empty() {
            return col.child(empty_state(
                "Whose games?",
                "Sign in to Lichess, or look up your chess.com name under Games and press \"This is me\".",
                button("in-login", "Sign in to Lichess", true).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                    t.screen = Screen::Login;
                    cx.notify()
                })),
            ));
        }

        // ----- whose games, which speed, and adding more -----
        let all: Vec<Facts> = self.insights.record.of(source, &user).into_iter().cloned().collect();
        let mut classes: Vec<String> = all.iter().map(|f| f.time_class.clone()).collect();
        classes.sort();
        classes.dedup();
        if !classes.contains(&self.insights.class) {
            self.insights.class.clear();
        }
        let class = self.insights.class.clone();
        let both = !self.cfg.lichess_username.is_empty() && self.pref("me.chesscom").is_some_and(|m| !m.is_empty());
        let mut filters = div().flex().flex_wrap().items_center().gap(u(8.));
        if both {
            for s in [Source::Lichess, Source::ChessCom] {
                filters = filters.child(chip(format!("in-src-{}", s.name()), s.name(), s == source).on_click(cx.listener(
                    move |t, _: &ClickEvent, _, cx| {
                        t.insights.source = s;
                        t.insights.hover = None;
                        cx.notify();
                    },
                )));
            }
            filters = filters.child(div().w(u(12.)));
        }
        if classes.len() > 1 {
            for c in std::iter::once(String::new()).chain(classes) {
                let label = if c.is_empty() { "All speeds".to_string() } else { capitalize(&c) };
                filters = filters.child(chip(format!("in-class-{c}"), label, c == class).on_click(cx.listener(
                    move |t, _: &ClickEvent, _, cx| {
                        t.insights.class = c.clone();
                        t.insights.hover = None;
                        cx.notify();
                    },
                )));
            }
        }
        let progress = self.batch.as_ref().map(|b| {
            let k = (b.done + b.failed) as f32 / b.total.max(1) as f32;
            card()
                .p(u(16.))
                .flex()
                .items_center()
                .gap(u(16.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(u(8.))
                        .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(if b.paused {
                            "Paused while you play or review another game".to_string()
                        } else {
                            format!("Reviewing your games: {} of {}", b.done + b.failed, b.total)
                        }))
                        .child(
                            div().h(u(6.)).w_full().rounded(round_r()).bg(rgb(th().raised)).child(
                                div().h_full().w(gpui::relative(k)).rounded(round_r()).bg(rgb(th().brass)),
                            ),
                        )
                        .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(
                            "About half a minute per game. You can use the rest of the app meanwhile.",
                        )),
                )
                .child(button("in-stop", "Stop", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.batch_stop(cx))))
        });
        let busy = self.batch.as_ref().is_some_and(|b| !b.auto);
        let loading = self.insights.loading;
        let label = if loading { "Loading your games…".to_string() } else { format!("Review my last {BATCH} games") };
        let add = |primary: bool, cx: &mut Context<Self>| {
            button("in-review", label.clone(), primary).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.insights_review(cx)))
        };
        let note = self.insights.note.clone().map(|n| div().text_size(u(13.)).text_color(rgb(th().muted)).child(n));

        if all.is_empty() {
            let intro = (!busy).then(|| {
                empty_state(
                    "No reviewed games yet",
                    &format!(
                        "Let Stockfish go through the latest games of {user}. You then see your accuracy over time, your weakest phase, \
                         how your openings do, and which mistakes keep coming back. The mistakes also become exercises."
                    ),
                    add(true, cx),
                )
            });
            return col.children(progress).children(intro).children(note);
        }

        let days = self.insights.days;
        let since = if days == 0 { 0 } else { storage::now() - days * 86_400 };
        let shown: Vec<&Facts> =
            all.iter().filter(|f| (class.is_empty() || f.time_class == class) && f.date >= since).collect();
        let s = summarise(&shown);
        let mut periods = div().flex().flex_wrap().items_center().gap(u(8.));
        for (d, label) in PERIODS {
            periods = periods.child(chip(format!("in-days-{d}"), label, d == days).on_click(cx.listener(
                move |t, _: &ClickEvent, _, cx| {
                    t.insights.days = d;
                    t.insights.hover = None;
                    cx.notify();
                },
            )));
        }
        let periods = periods.child(div().flex_1()).child(self.auto_switch("auto-insights", cx));
        let top = div().flex().items_center().gap(u(12.)).child(filters.flex_1()).children((!busy).then(|| add(false, cx)));

        if shown.is_empty() {
            return col.children(progress).child(top).child(periods).children(note).child(
                card().p(u(20.)).text_size(u(14.)).text_color(rgb(th().muted)).child("No reviewed games in this time. Pick a longer one."),
            );
        }

        // ----- the one thing to work on -----
        let advice = s.main_weakness().map(|(k, n)| {
            card()
                .p(u(20.))
                .flex()
                .items_center()
                .gap(u(16.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(u(4.))
                        .child(div().font_family(title_font()).text_size(u(20.)).font_weight(FontWeight::BOLD).child(format!("{}: {n} times", k.label())))
                        .child(div().text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                            "Your most frequent mistake with a clear pattern, in {} {}.",
                            s.games,
                            if s.games == 1 { "game" } else { "games" }
                        ))),
                )
                .child(self.train_button("in-train-top", k, true, cx))
        });

        let pct = |n: u32| format!("{:.0}%", n as f64 * 100.0 / s.games.max(1) as f64);
        let tiles = div()
            .flex()
            .gap(u(12.))
            .child(tile(s.games.to_string(), "reviewed games"))
            .child(tile(format!("{:.1}", s.accuracy), "average accuracy"))
            .child(tile(pct(s.wins), "won"))
            .child(tile(format!("{:.1}", s.errors), "mistakes per game"));

        // ----- phases -----
        let phases = card()
            .flex_1()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(8.))
            .child(heading("Accuracy by phase"))
            .children(PHASES.iter().zip(s.phases).map(|(name, p)| match p {
                Some(v) => bar_row(name.to_string(), v as f32 / 100.0, format!("{v:.1}")),
                None => bar_row(name.to_string(), 0.0, "–".into()),
            }))
            .children(s.weakest_phase().map(|w| {
                div().text_size(u(12.)).text_color(rgb(th().muted)).child(format!("Your weakest phase is the {}.", w.to_lowercase()))
            }));

        // ----- kinds of mistakes -----
        let most = s.kinds.first().map(|k| k.1).unwrap_or(1).max(1);
        let mut kinds = card().p(u(20.)).flex().flex_col().gap(u(8.)).child(heading("What your mistakes were"));
        if s.kinds.is_empty() {
            kinds = kinds.child(div().text_size(u(13.)).text_color(rgb(th().muted)).child("No serious mistakes in these games."));
        }
        for (i, (k, n)) in s.kinds.iter().enumerate() {
            kinds = kinds.child(
                bar_row(k.label().into(), *n as f32 / most as f32, n.to_string())
                    .h(u(34.))
                    .child(self.train_button(&format!("in-train-{i}"), *k, false, cx)),
            );
        }
        let (timed, fast, low) = s.timed;
        if timed > 0 {
            kinds = kinds.child(div().pt(u(6.)).text_size(u(13.)).text_color(rgb(th().muted)).child(format!(
                "Of {timed} mistakes with a known time, {fast} were played fast and {low} with little time left."
            )));
        }

        // ----- openings -----
        let cell = |w: f32, t: String| div().w(u(w)).flex_shrink_0().text_size(u(13.)).child(t);
        let head = |w: f32, t: &'static str| cell(w, t.into()).text_size(u(12.)).text_color(rgb(th().muted));
        let mut openings = card().p(u(20.)).flex().flex_col().child(heading("Your openings").pb(u(8.))).child(
            div()
                .flex()
                .h(u(26.))
                .items_center()
                .child(div().flex_1().text_size(u(12.)).text_color(rgb(th().muted)).child("Opening"))
                .child(head(80., "Games"))
                .child(head(150., "Won / drawn / lost"))
                .child(head(80., "Accuracy")),
        );
        for o in s.openings.iter().take(8) {
            openings = openings.child(
                div()
                    .flex()
                    .h(u(34.))
                    .items_center()
                    .border_t_1()
                    .border_color(rgb(th().line))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(o.name.clone()))
                    .child(cell(80., o.games.to_string()))
                    .child(cell(150., format!("{} / {} / {}", o.wins, o.draws, o.games - o.wins - o.draws)))
                    .child(cell(80., format!("{:.1}", o.accuracy))),
            );
        }

        // ----- as White and as Black -----
        let mut sides = card().p(u(20.)).flex().flex_col().child(heading("With White and with Black").pb(u(8.))).child(
            div()
                .flex()
                .h(u(26.))
                .items_center()
                .child(div().flex_1().text_size(u(12.)).text_color(rgb(th().muted)).child("Your colour"))
                .child(head(80., "Games"))
                .child(head(150., "Won / drawn / lost"))
                .child(head(80., "Points"))
                .child(head(80., "Accuracy")),
        );
        for (name, r) in ["White", "Black"].into_iter().zip(s.sides) {
            let some = |t: String| if r.games == 0 { "–".to_string() } else { t };
            sides = sides.child(
                div()
                    .flex()
                    .h(u(34.))
                    .items_center()
                    .border_t_1()
                    .border_color(rgb(th().line))
                    .child(div().flex_1().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(cell(80., r.games.to_string()))
                    .child(cell(150., format!("{} / {} / {}", r.wins, r.draws, r.games - r.wins - r.draws)))
                    .child(cell(80., some(format!("{:.0}%", r.score()))))
                    .child(cell(80., some(format!("{:.1}", r.accuracy)))),
            );
        }

        let dates = |v: &[&Facts]| (v[0].date, v[v.len() - 1].date);
        let chart = (shown.len() > 1).then(|| {
            let values: Vec<f32> = shown.iter().map(|g| g.accuracy as f32).collect();
            let lo = bounds_for(&values, 10.0).0.min(90.0);
            let captions = shown
                .iter()
                .map(|g| format!("{:.1} · {} against {} · {}", g.accuracy, result_word(g), g.opponent, chesscom::format_date(g.date)))
                .collect();
            let title = "Accuracy, game by game".to_string();
            self.line_chart(Chart { which: 0, title, values, lo, hi: 100.0, captions, dates: dates(&shown) }, cx)
        });
        let (speed, points) = rated(&shown, &class);
        let rating = (points.len() > 1).then(|| {
            let values: Vec<f32> = points.iter().map(|g| g.rating as f32).collect();
            let (lo, hi) = bounds_for(&values, 25.0);
            let captions = points
                .iter()
                .map(|g| format!("{} · {} against {} · {}", g.rating, result_word(g), g.opponent, chesscom::format_date(g.date)))
                .collect();
            let change = points[points.len() - 1].rating as i64 - points[0].rating as i64;
            let title = format!("{} rating, {change:+} over {} games", capitalize(&speed), points.len());
            self.line_chart(Chart { which: 1, title, values, lo, hi, captions, dates: dates(&points) }, cx)
        });
        col.children(progress)
            .child(top)
            .child(periods)
            .children(note)
            .children(advice)
            .child(tiles)
            .children(chart)
            .children(rating)
            .child(sides)
            .child(phases)
            .child(kinds)
            .children((!s.openings.is_empty()).then_some(openings))
    }

    fn train_button(&self, id: &str, k: ErrorKind, primary: bool, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        // Opening slips are trained with your own lines, everything else with puzzles.
        let b = button(SharedString::from(id.to_string()), if primary { "Train it with puzzles" } else { "Train" }, primary).flex_shrink_0();
        let b = if primary { b.h(u(38.)) } else { b.h(u(26.)).text_size(u(12.)) };
        b.on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
            if k == ErrorKind::Opening {
                t.training.tab = training_view::Tab::Openings;
                cx.notify();
            } else {
                t.open_puzzles(cx);
                t.train_angle(k.puzzle_theme(), cx);
            }
        }))
    }

    /// A value per game, oldest left. The pointer picks a game.
    fn line_chart(&self, chart: Chart, cx: &mut Context<Self>) -> gpui::Div {
        const H: f32 = 150.0;
        let Chart { which, title, values, lo, hi, captions, dates } = chart;
        let n = values.len();
        let hover = self.insights.hover.filter(|h| h.0 == which && h.1 < n).map(|h| h.1);
        let caption = hover.map(|i| captions[i].clone()).unwrap_or_else(|| "Point at a game to see it".into());
        let bounds = self.insights.charts[which].clone();
        let for_move = bounds.clone();
        let axis = |t: String| div().text_size(u(11.)).text_color(rgb(th().muted)).child(t);
        let plot = div()
            .id(("in-chart", which))
            .flex_1()
            .h(u(H))
            .on_mouse_move(cx.listener(move |t, ev: &gpui::MouseMoveEvent, _, cx| {
                let Some(b) = for_move.get() else { return };
                let share = f32::from(ev.position.x - b.origin.x) / f32::from(b.size.width);
                let i = (share * (n - 1) as f32).round().clamp(0.0, (n - 1) as f32) as usize;
                if t.insights.hover != Some((which, i)) {
                    t.insights.hover = Some((which, i));
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|t, over: &bool, _, cx| {
                if !over {
                    t.insights.hover = None;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |b, _, _| bounds.set(Some(b)),
                    move |b, _, window, _| {
                        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                        let at = |x: f32, y: f32| point(b.origin.x + px(x), b.origin.y + px(y));
                        // Room for the dots at the edges.
                        let pad = 5.0;
                        let xy = |i: usize| {
                            let x = i as f32 / (n - 1) as f32 * w;
                            let y = pad + (hi - values[i]) / (hi - lo) * (h - 2.0 * pad);
                            (x, y)
                        };
                        for y in [pad, h / 2.0, h - pad] {
                            window.paint_quad(fill(Bounds::new(at(0.0, y), size(px(w), px(1.))), rgb(th().line)));
                        }
                        let mut line = PathBuilder::stroke(px(2.));
                        for i in 0..n {
                            let (x, y) = xy(i);
                            if i == 0 { line.move_to(at(x, y)) } else { line.line_to(at(x, y)) }
                        }
                        if let Ok(p) = line.build() {
                            window.paint_path(p, rgb(th().brass));
                        }
                        let mut dot = |i: usize, r: f32| {
                            let (x, y) = xy(i);
                            for (r, c) in [(r + 2.0, th().surface), (r, th().brass)] {
                                window.paint_quad(
                                    fill(Bounds::new(at(x - r, y - r), size(px(2.0 * r), px(2.0 * r))), rgb(c)).corner_radii(px(r)),
                                );
                            }
                        };
                        if n <= 40 {
                            (0..n).for_each(|i| dot(i, 3.0));
                        }
                        if let Some(i) = hover {
                            dot(i, 5.5);
                        }
                    },
                )
                .size_full(),
            );
        card()
            .p(u(20.))
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(heading(&title).flex_1())
                    .child(div().text_size(u(12.)).text_color(rgb(th().muted)).child(caption)),
            )
            .child(
                div()
                    .flex()
                    .gap(u(12.))
                    .child(
                        div()
                            .h(u(H))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .items_end()
                            .child(axis(format!("{hi:.0}")))
                            .child(axis(format!("{:.0}", (hi + lo) / 2.0)))
                            .child(axis(format!("{lo:.0}"))),
                    )
                    .child(plot),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pl(u(30.))
                    .child(axis(chesscom::format_date(dates.0)))
                    .child(axis(chesscom::format_date(dates.1))),
            )
    }
}
