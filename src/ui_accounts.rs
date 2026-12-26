//! Lichess accounts (several can be connected, one is active) and the Games screen,
//! which lists the active account's games or those of any other player.

use super::*;

/// The games of a player looked up on the Games screen.
pub(super) struct Lookup {
    source: Source,
    user: String,
    games: Vec<Game>,
    loading: bool,
    error: Option<String>,
}

pub(super) fn fetch_games(source: Source, user: &str, token: Option<&str>) -> Result<Vec<Game>, String> {
    match source {
        Source::ChessCom => chesscom::fetch_recent_games(user, MAX_GAMES),
        Source::Lichess => lichess::fetch_recent_games(user, MAX_GAMES, token),
        Source::Local => Ok(Vec::new()),
    }
}

impl ChessApp {
    pub(super) fn signed_in(&self) -> bool {
        self.token.is_some() && !self.cfg.lichess_username.is_empty()
    }

    /// Like `in_background`, but the answer is dropped when another account became active meanwhile.
    pub(super) fn in_account<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let generation = self.account_gen;
        self.in_background(cx, work, move |t, r, cx| {
            if t.account_gen == generation {
                done(t, r, cx)
            }
        });
    }

    /// Asks Lichess what the current sign-in allows.
    pub(super) fn check_scopes(&mut self, cx: &mut Context<Self>) {
        self.scopes = None;
        let Some(token) = self.token.clone() else { return };
        self.in_account(cx, move || lichess::token_scopes(&token), |t, r, _| {
            if let Ok(s) = r {
                t.scopes = Some(s.unwrap_or_default());
            }
        });
    }

    // ----- switching accounts -----------------------------------------------

    /// Everything that belongs to the previous account is dropped and loaded again for the new one.
    fn account_changed(&mut self, cx: &mut Context<Self>) {
        self.account_gen += 1;
        self.error = None;
        self.board.reset();
        self.play.account_changed();
        self.puzzles.account_changed();
        self.social.account_changed();
        self.events.account_changed();
        self.check_scopes(cx);
        if self.token.is_some() {
            self.ensure_play_running(cx);
        }
        self.load_games(cx);
        self.explore_account_changed(cx);
        // The screen in front shows the new account right away.
        match self.screen {
            Screen::Play => self.open_play(cx),
            Screen::Puzzles => self.open_puzzles(cx),
            Screen::Community => self.open_social(cx),
            Screen::Events => self.open_events(cx),
            _ => {}
        }
        cx.notify();
    }

    /// Make a connected account the one that plays, trains and loads games.
    pub(super) fn activate_account(&mut self, name: String, cx: &mut Context<Self>) {
        // A running game belongs to the account that started it.
        if self.play.in_running_game() || (self.signed_in() && self.cfg.lichess_username.eq_ignore_ascii_case(&name)) {
            return;
        }
        self.account_notice = None;
        self.token = storage::load_token(&name);
        self.cfg.lichess_username = name.clone();
        storage::save_config(&self.cfg);
        self.account_changed(cx);
        if self.token.is_none() {
            self.error = Some(format!("Lichess needs you to sign in again as {name}."));
            self.screen = Screen::Login;
        }
        cx.notify();
    }

    /// Open the Lichess sign-in page in the browser and wait for the answer.
    /// `again` names the account to sign in again; None adds an account.
    pub(super) fn start_sign_in(&mut self, again: Option<String>, cx: &mut Context<Self>) {
        if self.signing_in.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.signing_in = Some(cancel.clone());
        self.error = None;
        self.account_notice = None;
        cx.notify();
        let adding = again.is_none();
        self.in_background(cx, move || lichess::sign_in(&cancel, again.as_deref()), move |t, result, cx| match result {
            // A cancelled sign-in may already have been replaced by a new one.
            Err(e) if e == "cancelled" => {}
            Err(e) => {
                t.signing_in = None;
                t.error = Some(e);
            }
            Ok(acc) => {
                t.signing_in = None;
                t.signed_in_as(acc, adding, cx);
                // Bring the app back in front of the browser.
                cx.activate(true);
            }
        });
    }

    fn signed_in_as(&mut self, acc: lichess::Account, adding: bool, cx: &mut Context<Self>) {
        let name = acc.username;
        let playing = self.play.in_running_game();
        let active = self.cfg.lichess_username.eq_ignore_ascii_case(&name);
        let known = self.cfg.is_connected(&name);
        let old = if active && self.token.is_some() {
            self.token.clone()
        } else if known {
            storage::load_token(&name)
        } else {
            None
        };
        let saved = storage::save_token(&name, &acc.token);
        self.cfg.add_account(&name);
        // Signing in again replaces the old key: revoke it, unless a game still uses it.
        if let Some(old) = old.filter(|t| *t != acc.token && !playing) {
            std::thread::spawn(move || lichess::sign_out(&old));
        }
        if playing {
            // The game goes on with the account that started it.
            if active {
                self.token = Some(acc.token);
            }
        } else {
            self.cfg.lichess_username = name.clone();
            self.token = Some(acc.token);
            self.account_changed(cx);
        }
        storage::save_config(&self.cfg);
        if let Err(e) = saved {
            self.error = Some(e);
        }
        if known && adding {
            self.account_notice = Some(format!(
                "{name} was already connected. To add a different account, switch to it on lichess.org in your browser first."
            ));
        }
    }

    pub(super) fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = self.signing_in.take() {
            flag.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Lichess no longer accepts the active account's key. The account stays listed and active,
    /// so nothing silently continues with another one.
    pub(super) fn sign_in_expired(&mut self, cx: &mut Context<Self>) {
        let name = self.cfg.lichess_username.clone();
        storage::delete_token(&name);
        self.token = None;
        self.account_changed(cx);
        self.error = Some(format!("The Lichess sign-in of {name} expired. Sign in again."));
        self.screen = Screen::Login;
    }

    /// Revoke an account's key and take it off the list.
    fn sign_out(&mut self, name: String, cx: &mut Context<Self>) {
        let active = self.cfg.lichess_username.eq_ignore_ascii_case(&name);
        if active && self.play.in_running_game() {
            return;
        }
        let token = if active { self.token.take() } else { storage::load_token(&name) };
        if let Some(token) = token {
            std::thread::spawn(move || lichess::sign_out(&token));
        }
        storage::delete_token(&name);
        self.cfg.remove_account(&name);
        storage::save_config(&self.cfg);
        self.account_notice = None;
        if active {
            let next = self.cfg.lichess_username.clone();
            self.token = if next.is_empty() { None } else { storage::load_token(&next) };
            self.account_changed(cx);
        }
        cx.notify();
    }

    // ----- games --------------------------------------------------------------

    /// Load the active account's games.
    pub(super) fn load_games(&mut self, cx: &mut Context<Self>) {
        let user = self.cfg.lichess_username.clone();
        self.games.clear();
        self.games_error = None;
        self.games_loading = !user.is_empty();
        if user.is_empty() {
            return;
        }
        let token = self.token.clone();
        self.in_account(cx, move || fetch_games(Source::Lichess, &user, token.as_deref()), |t, r, _| {
            t.games_loading = false;
            match r {
                Ok(games) => t.games = games,
                Err(e) => t.games_error = Some(e),
            }
        });
        cx.notify();
    }

    /// The name last looked up on a site, offered again.
    pub(super) fn last_lookup(cfg: &storage::Config) -> String {
        match cfg.tab {
            Source::ChessCom => cfg.username.clone(),
            _ => cfg.prefs.get("review.lichess").cloned().unwrap_or_default(),
        }
    }

    fn set_lookup_site(&mut self, site: Source, cx: &mut Context<Self>) {
        if self.cfg.tab != site {
            self.cfg.tab = site;
            storage::save_config(&self.cfg);
            self.lookup_text = Self::last_lookup(&self.cfg);
        }
        cx.notify();
    }

    /// List the games of the typed player.
    fn look_up(&mut self, cx: &mut Context<Self>) {
        let user = self.lookup_text.trim().to_string();
        if user.is_empty() {
            return;
        }
        match self.cfg.tab {
            Source::ChessCom => self.cfg.username = user.clone(),
            _ => {
                self.cfg.prefs.insert("review.lichess".into(), user.clone());
            }
        }
        storage::save_config(&self.cfg);
        self.fetch_lookup(self.cfg.tab, user, cx);
    }

    fn fetch_lookup(&mut self, source: Source, user: String, cx: &mut Context<Self>) {
        self.error = None;
        self.lookup = Some(Lookup { source, user: user.clone(), games: Vec::new(), loading: true, error: None });
        self.lookup_gen += 1;
        let generation = self.lookup_gen;
        // Without the key: these games are public, and an expired sign-in must not get in the way.
        self.in_background(cx, move || fetch_games(source, &user, None), move |t, r, _| {
            if t.lookup_gen != generation {
                return;
            }
            if let Some(l) = t.lookup.as_mut() {
                l.loading = false;
                match r {
                    Ok(games) => l.games = games,
                    Err(e) => l.error = Some(e),
                }
            }
        });
        cx.notify();
    }

    /// Marks the shown chess.com player as you, so their mistakes and statistics are collected.
    fn toggle_chesscom_me(&mut self, cx: &mut Context<Self>) {
        let Some(user) = self.lookup.as_ref().map(|l| l.user.clone()) else { return };
        let on = self.is_me(Source::ChessCom, &user);
        self.set_pref("me.chesscom", if on { String::new() } else { user });
        cx.notify();
    }

    fn show_my_games(&mut self, cx: &mut Context<Self>) {
        self.lookup = None;
        self.error = None;
        cx.notify();
    }

    fn open_game(&mut self, idx: usize, cx: &mut Context<Self>) {
        let (games, user) = match &self.lookup {
            Some(l) => (&l.games, l.user.clone()),
            None => (&self.games, self.cfg.lichess_username.clone()),
        };
        let Some(game) = games.get(idx).cloned() else { return };
        self.review_game(game, user, cx);
    }

    /// Typing on the Games screen goes to the player field.
    pub(super) fn games_key(&mut self, ks: &gpui::Keystroke, cx: &mut Context<Self>) {
        match ks.key.as_str() {
            "enter" => self.look_up(cx),
            "escape" => self.show_my_games(cx),
            "tab" => {
                let other = if self.cfg.tab == Source::ChessCom { Source::Lichess } else { Source::ChessCom };
                self.set_lookup_site(other, cx)
            }
            _ => edit_text(&mut self.lookup_text, ks, cx),
        }
        cx.notify();
    }

    // ----- rendering: accounts --------------------------------------------------

    /// The account list at the bottom of the sidebar. A click makes an account the active one.
    pub(super) fn render_sidebar_accounts(&self, cx: &mut Context<Self>) -> gpui::Div {
        let free = !self.play.in_running_game();
        let mut rows = div().id("side-accounts").flex().flex_col().gap(u(2.)).max_h(u(150.)).overflow_y_scroll();
        for (i, name) in self.cfg.accounts.iter().enumerate() {
            let active = self.cfg.lichess_username.eq_ignore_ascii_case(name);
            let ok = !active || self.token.is_some();
            let n = name.clone();
            rows = rows.child(
                div()
                    .id(("side-account", i))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(u(9.))
                    .px(u(10.))
                    .h(u(34.))
                    .rounded(rad(8.))
                    .text_size(u(13.))
                    .child(div().size(u(8.)).flex_shrink_0().rounded(round_r()).when(active, |d| {
                        d.bg(rgb(if ok { th().win } else { th().loss }))
                    }))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .when(active, |d| {
                        d.bg(hex_alpha(th().brass, 0.14))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(th().text))
                            .child(div().text_size(u(11.)).text_color(rgb(if ok { th().brass } else { th().loss })).child(if ok {
                                "Active"
                            } else {
                                "Sign in"
                            }))
                    })
                    .when(!active, |d| d.text_color(rgb(if free { th().muted } else { th().faint })))
                    .when(free && (!active || !ok), |d| {
                        d.cursor_pointer().hover(|s| s.bg(rgb(th().raised)).text_color(rgb(th().text))).on_click(cx.listener(
                            move |t, _: &ClickEvent, _, cx| t.activate_account(n.clone(), cx),
                        ))
                    }),
            );
        }
        let open = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px(u(10.))
                .h(u(28.))
                .flex()
                .items_center()
                .rounded(rad(8.))
                .text_size(u(12.))
                .text_color(rgb(if free { th().muted } else { th().faint }))
                .child(label)
                .when(free, |d| {
                    d.cursor_pointer().hover(|s| s.bg(rgb(th().raised)).text_color(rgb(th().text))).on_click(cx.listener(
                        |t, _: &ClickEvent, _, cx| {
                            t.board.reset();
                            t.screen = Screen::Login;
                            cx.notify()
                        },
                    ))
                })
        };
        div()
            .mx(u(12.))
            .flex()
            .flex_col()
            .gap(u(4.))
            .child(
                div()
                    .px(u(10.))
                    .text_size(u(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(th().faint))
                    .child("Lichess accounts"),
            )
            .child(rows)
            .child(if self.cfg.accounts.is_empty() {
                open("side-manage", "Sign in to Lichess")
            } else {
                open("side-manage", "Add or manage accounts")
            })
    }

    /// "Playing as": the connected accounts as choices, for the lobby.
    pub(super) fn account_chips(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut row = div().flex().flex_wrap().gap(u(8.));
        for name in &self.cfg.accounts {
            let n = name.clone();
            row = row.child(
                chip(format!("play-as-{name}"), name.clone(), self.cfg.lichess_username.eq_ignore_ascii_case(name))
                    .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.activate_account(n.clone(), cx))),
            );
        }
        row
    }

    /// Accounts screen; without an account it is the welcome screen.
    pub(super) fn render_login(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let none = self.cfg.accounts.is_empty();
        let playing = self.play.in_running_game();
        let small = |t: String| div().text_size(u(13.)).line_height(u(20.)).text_color(rgb(th().muted)).child(t);
        let mut list = div().flex().flex_col().gap(u(8.));
        for (i, name) in self.cfg.accounts.iter().enumerate() {
            let active = self.cfg.lichess_username.eq_ignore_ascii_case(name);
            let ok = !active || self.token.is_some();
            let (a, b, c) = (name.clone(), name.clone(), name.clone());
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .h(u(56.))
                    .px(u(16.))
                    .rounded(rad(11.))
                    .bg(rgb(th().surface))
                    .border(bw())
                    .border_color(rgb(if active { th().brass } else { th().line }))
                    .child(avatar(name, true))
                    .child(div().flex_1().min_w_0().truncate().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                    .child(if !ok {
                        button(format!("acc-again-{i}"), "Sign in again", true)
                            .h(u(30.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.start_sign_in(Some(a.clone()), cx)))
                            .into_any_element()
                    } else if active {
                        div()
                            .text_size(u(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(th().brass))
                            .child("Active")
                            .into_any_element()
                    } else {
                        button(format!("acc-use-{i}"), "Make active", false)
                            .h(u(30.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.activate_account(b.clone(), cx)))
                            .into_any_element()
                    })
                    .child(
                        button(format!("acc-out-{i}"), "Sign out", false)
                            .h(u(30.))
                            .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.sign_out(c.clone(), cx))),
                    ),
            );
        }
        let sign_in = if self.signing_in.is_some() {
            button("signin", "Cancel sign-in", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.cancel_sign_in(cx)))
        } else {
            button("signin", if none { "Sign in to Lichess" } else { "Add another account" }, true)
                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.start_sign_in(None, cx)))
        };
        let note = if self.signing_in.is_some() {
            Some("Finish signing in on lichess.org in your browser. The app never sees your password.".to_string())
        } else if none {
            None
        } else {
            Some("Lichess connects the account your browser is signed in to. To add a different one, switch to it on lichess.org first.".to_string())
        };
        div().flex_1().flex().items_center().justify_center().child(
            div()
                .w(u(500.))
                .flex()
                .flex_col()
                .gap(u(18.))
                .when(none, |d| {
                    match crate::art::ui("welcome", 500.) {
                        Some(art) => d.child(img(art).w(u(500.)).h(u(300.)).object_fit(gpui::ObjectFit::Contain)),
                        None => d.child(
                            img(crate::skins::piece_image(&crate::skins::current(), Role::Knight, Color::White, 72.)).size(u(72.)),
                        ),
                    }
                })
                .child(
                    div()
                        .font_family(title_font())
                        .text_size(u(if none { 40. } else { 32. }))
                        .line_height(u(if none { 46. } else { 38. }))
                        .font_weight(FontWeight::BOLD)
                        .child(if none { "Learn from every game you play" } else { "Lichess accounts" }),
                )
                .child(small(
                    if none {
                        "Sign in to Lichess to play, train and review your games. You can also review any player's Lichess or chess.com games without signing in."
                    } else {
                        "The active account plays your games, solves your puzzles and fills your game list."
                    }
                    .into(),
                ))
                .child(list)
                .child(div().flex().gap(u(10.)).child(sign_in.h(u(46.)).px(u(20.))).when(none, |d| {
                    d.child(button("just-review", "Review a player's games", false).h(u(46.)).px(u(20.)).on_click(cx.listener(
                        |t, _: &ClickEvent, _, cx| {
                            t.screen = Screen::Games;
                            cx.notify()
                        },
                    )))
                }))
                .children(note.map(small))
                .children(playing.then(|| small("You can switch accounts when your running game is over.".into())))
                .children(self.account_notice.clone().map(|n| div().text_color(rgb(th().brass)).text_size(u(13.)).child(n)))
                .children(self.error.clone().map(|e| div().text_color(rgb(th().loss)).text_size(u(13.)).child(e))),
        )
    }

    // ----- rendering: games -------------------------------------------------------

    pub(super) fn render_games(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mine = self.lookup.is_none();
        let (source, user, games, loading, error) = match &self.lookup {
            Some(l) => (l.source, l.user.clone(), &l.games, l.loading, &l.error),
            None => (Source::Lichess, self.cfg.lichess_username.clone(), &self.games, self.games_loading, &self.games_error),
        };
        let line = |t: String, c: u32| div().text_size(u(14.)).text_color(rgb(c)).child(t);
        let mut list = div().id("games").flex().flex_col().gap(u(8.)).overflow_y_scroll().flex_1().pb_6();
        if loading {
            list = list.child(line(format!("Loading {user}'s games from {}…", source.name()), th().muted));
        } else if let Some(e) = error {
            list = list.child(line(e.clone(), th().loss));
        } else if user.is_empty() {
            list = list.child(line("Type a player's name above, or sign in to Lichess to see your own games here.".into(), th().muted));
        } else if games.is_empty() {
            list = list.child(line(format!("{user} has no recent games on {}.", source.name()), th().muted));
        }
        for (i, g) in games.iter().enumerate() {
            let me_white = g.user_is_white(&user);
            let opp = if me_white { &g.black } else { &g.white };
            let reviewed = storage::has_analysis(&g.id());
            let meta = |t: String| div().text_size(u(12.)).text_color(rgb(th().muted)).child(t);
            let ending = result_view::ending(g);
            let mut about = format!("by {}", g.end_reason());
            if let Some((_, moves)) = &ending {
                about += &format!(" · {moves} moves");
            }
            about += &format!(" · {}", capitalize(&g.time_class));
            list = list.child(
                div()
                    .id(("game", i))
                    .flex()
                    .items_center()
                    .gap(u(16.))
                    .px(u(16.))
                    .h(u(112.))
                    .flex_shrink_0()
                    .rounded(rad(12.))
                    .bg(rgb(th().surface))
                    .border(bw())
                    .border_color(rgb(th().surface))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(th().raised)).border_color(rgb(th().line)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_game(i, cx)))
                    .child(result_view::emblem(g.outcome_for(&user), 56.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(u(4.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(u(8.))
                                    .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).child(opp.username.clone()))
                                    .children((opp.rating > 0).then(|| meta(opp.rating.to_string()))),
                            )
                            .child(meta(about)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(u(4.))
                            .child(meta(chesscom::format_date(g.end_time)))
                            .child(
                                div()
                                    .text_size(u(12.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(th().brass))
                                    .child(if reviewed { "Reviewed ✓" } else { "Review ›" }),
                            ),
                    )
                    .children(ending.map(|(pos, _)| board_view::mini_board(&crate::skins::current(), &pos, !me_white, 96.).border(bw()).border_color(rgb(th().line)))),
            );
        }
        let site = |id: &'static str, s: Source| {
            shell::seg_button(id.into(), s.name(), self.cfg.tab == s)
                .on_click(cx.listener(move |t, _: &ClickEvent, _, cx| t.set_lookup_site(s, cx)))
        };
        let finder = div()
            .flex()
            .items_center()
            .gap(u(10.))
            .child(shell::seg_box().w(u(200.)).child(site("site-li", Source::Lichess)).child(site("site-cc", Source::ChessCom)))
            .child(text_field(&self.lookup_text, &format!("Any {} username", self.cfg.tab.name()), true).flex_1().h(u(36.)).text_size(u(14.)))
            .child(button("look-up", "Show games", false).h(u(36.)).on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.look_up(cx))))
            .children((!mine && !self.cfg.lichess_username.is_empty()).then(|| {
                button("my-games", "Back to my games", false)
                    .h(u(36.))
                    .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.show_my_games(cx)))
            }));
        let title = if mine { "Your games".to_string() } else { format!("Games of {user}") };
        let sub = if user.is_empty() {
            "Look up any player on Lichess or chess.com.".to_string()
        } else {
            format!("{user} on {}. Pick a game to review.", source.name())
        };
        div().flex_1().min_h_0().flex().justify_center().child(
            div()
                .w_full()
                .max_w(u(900.))
                .h_full()
                .flex()
                .flex_col()
                .px_6()
                .gap(u(18.))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_family(title_font())
                                        .text_size(u(32.))
                                        .line_height(u(38.))
                                        .font_weight(FontWeight::BOLD)
                                        .child(title),
                                )
                                .child(div().text_color(rgb(th().muted)).text_size(u(14.)).child(sub)),
                        )
                        .child(div().flex_1())
                        .children((source == Source::ChessCom && !user.is_empty()).then(|| {
                            let on = self.is_me(source, &user);
                            chip("this-is-me", if on { "This is me ✓" } else { "This is me" }, on).h(u(34.)).on_click(cx.listener(
                                |t, _: &ClickEvent, _, cx| t.toggle_chesscom_me(cx),
                            ))
                        }))
                        .children((!user.is_empty()).then(|| {
                            button("refresh", "Refresh", false).on_click(cx.listener(|t, _: &ClickEvent, _, cx| {
                                match t.lookup.as_ref().map(|l| (l.source, l.user.clone())) {
                                    Some((s, name)) => t.fetch_lookup(s, name, cx),
                                    None => t.load_games(cx),
                                }
                            }))
                        }))
                        .child(
                            button("play", if self.signed_in() { "Play on Lichess" } else { "Sign in to play" }, true)
                                .on_click(cx.listener(|t, _: &ClickEvent, _, cx| t.open_play(cx))),
                        ),
                )
                .child(finder)
                .children(self.error.clone().map(|e| div().text_color(rgb(th().loss)).child(e)))
                .child(list),
        )
    }
}
