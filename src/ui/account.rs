//! First sign-in, the account menu, and signing in again.
use super::icons::DOWN;
use super::primitives::{ButtonStyle, INSET, flex, scroll_list, txt};
use super::{HEADER, Palette};
use crate::{Command, State, api::Access, recent::Storage, transfer::storage_size};
use rune::{ColorScheme, El, TextEdit, Tx, col, el, icon, row};

pub(super) fn hostname(origin: &str) -> &str {
    origin
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
}

fn connect(s: &mut State, _: &mut Tx) {
    sign_in(s, Access::for_sign_in(&s.url.text, &s.lib));
}

fn sign_in(s: &mut State, access: Access) {
    if s.sign_in.is_some() {
        return;
    }
    s.sign_in = Some(crate::api::SignIn::Checking);
    s.login_error = None;
    s.error.clear();
    s.send(Command::Connect(s.url.text.clone(), access));
}

impl Palette {
    /// The whole window before the first sign-in.
    pub(super) fn welcome(&self, s: &State, header: El) -> El {
        let tight = self.viewport.0 < 420. || self.viewport.1 < 440.;
        let mut card = self
            .dialog("welcome", "Sign in to Funkbild")
            .w_full()
            .max_w(368.)
            .padding(if tight { 20. } else { 24. })
            .gap(if self.viewport.1 < 440. { 16. } else { 20. })
            .fill(self.surface)
            .child(
                col()
                    .gap(6.)
                    .child(txt("Sign in to your server", 18., 600., self.fg))
                    .child(
                        self.prose("New recordings upload there as private drafts. You decide what to publish."),
                    ),
            );
        card = card.child(if s.sign_in.is_some() {
            self.approval(s)
        } else {
            self.sign_in_form(s)
        });
        if !s.error.is_empty() {
            card = card.child(self.notice("error", &s.error));
        }
        let body = if self.viewport.1 < 460. {
            scroll_list("welcome-body")
                .w_full()
                .items_center()
                .px(self.margin())
                .py(12.)
                .child(card)
        } else {
            // Center the card in the window, not in what the header leaves.
            col()
                .grow(1.)
                .min_h(0.)
                .w_full()
                .center()
                .px(self.margin())
                .pb(if self.viewport.1 < 500. { 16. } else { HEADER })
                .child(card)
        };
        col()
            .w_full()
            .h_full()
            .fill(self.background)
            .child(self.water())
            .child(header)
            .child(body)
    }

    fn sign_in_form(&self, s: &State) -> El {
        let library = Access::for_sign_in(&s.url.text, &s.lib) == Access::Library;
        let mut form =
            col()
                .gap(12.)
                .child(
                    col()
                        .gap(6.)
                        .child(self.label("Server address"))
                        .child(row().child(self.field(
                            "url",
                            "Server address",
                            "funkbild.example.com",
                            &s.url,
                            |s| &mut s.url,
                            connect,
                        ))),
                );
        if let Some(message) = &s.login_error {
            form = form.child(self.notice("login-error", message));
        }
        form = form.child(
            self.button(
                "login",
                if library {
                    "Sign in with Library"
                } else {
                    "Continue in browser"
                },
                ButtonStyle::Primary,
                connect,
            )
            .h(36.),
        );
        if library {
            form = form.child(
                self.button(
                    "login-uploads",
                    "Sign in for uploads only",
                    ButtonStyle::Secondary,
                    |s, _| sign_in(s, Access::Upload),
                )
                .h(36.),
            );
        }
        form
    }

    fn approval(&self, s: &State) -> El {
        let phase = s.sign_in.map_or("", |phase| phase.label());
        row()
            .key("sign-in-status")
            .center_y()
            .gap(12.)
            .child(
                col()
                    .gap(3.)
                    .grow(1.)
                    .min_w(0.)
                    .child(txt(phase, 14., 600., self.fg))
                    .child(self.small(hostname(&s.url.text)).truncate_middle()),
            )
            .child(
                self.button("cancel", "Cancel", ButtonStyle::Secondary, |s, _| {
                    s.send(Command::Cancel)
                }),
            )
    }

    pub(super) fn reconnect(&self, compact: bool) -> El {
        self.button(
            "reconnect",
            "Sign in again",
            ButtonStyle::Primary,
            move |s, tx| {
                if !s.can_reconnect() {
                    return;
                }
                if compact {
                    s.show_full();
                }
                // Always use the host shown beside the action, even if an edit
                // to the server field was dismissed without being submitted.
                s.url = TextEdit::new(&s.lib.instance);
                s.account_open = true;
                connect(s, tx);
            },
        )
    }

    fn avatar(&self, s: &State, size: f32) -> El {
        let circle = el()
            .size(size, size)
            .radius(size / 2.)
            .clip_rounded(size / 2.)
            .center()
            .a11y_hidden();
        if let Some(photo) = s.monitor.as_ref().and_then(|m| m.avatar.as_ref())
            && photo.size().is_some()
        {
            return circle.pixels_fit(photo.pixels(), rune::SurfaceFit::Fill);
        }
        let initials: String = s
            .user
            .name()
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .map(|c| c.to_ascii_uppercase())
            .collect();
        circle
            .fill(self.fg)
            .child(txt(initials, size * 0.41, 600., self.on_ink))
    }

    pub(super) fn account_button(&self, s: &State) -> El {
        let signed_in = s.connected && s.sign_in.is_none() && !s.user.name().is_empty();
        let title = if signed_in {
            s.user.name()
        } else if s.sign_in.is_some() {
            "Signing in"
        } else if s.connected || !s.lib.instance.is_empty() {
            hostname(&s.lib.instance)
        } else {
            "Sign in"
        };
        let label = if signed_in {
            format!("Account menu for {title}")
        } else {
            title.into()
        };
        let mut button = self
            .action("connection", &label, |s, tx| {
                s.account_open = true;
                if s.connected
                    && let Some(monitor) = &s.monitor
                {
                    monitor.storage();
                } else if s.sign_in.is_none() && !s.connected {
                    tx.focus("url", false);
                }
            })
            .expanded(s.account_open)
            .has_popup(rune::HasPopup::Dialog)
            .controls("account")
            .max_w(240.)
            .min_w(0.)
            .shrink()
            // The chevron ends where the page does.
            .mr(-INSET)
            .gap(6.)
            .hover_group();
        if signed_in {
            button = button.h(40.).min_w(70.).child(self.avatar(s, 30.));
        }
        if !signed_in || self.viewport.0 >= 660. {
            button = button.child(
                txt(
                    title,
                    13.,
                    500.,
                    if signed_in { self.fg } else { self.muted },
                )
                .group_color(self.fg)
                .min_w(0.)
                .truncate_middle(),
            );
        }
        button.child(icon(&DOWN, 14.).color(self.faint).group_color(self.fg))
    }

    fn account_details(&self, s: &State) -> El {
        let (detail, fraction) = match &s.storage {
            Storage::Loading => ("Checking".into(), None),
            Storage::Unavailable => ("Unavailable".into(), None),
            Storage::Usage(usage) => {
                let used = storage_size(usage.used_bytes);
                match usage.quota_bytes {
                    Some(quota) => (
                        format!("{used} of {}", storage_size(quota)),
                        Some((usage.used_bytes as f64 / quota.max(1) as f64).min(1.)),
                    ),
                    None => (format!("{used}, no limit"), None),
                }
            }
        };
        let full = fraction.is_some_and(|used| used >= 0.9);
        // Keep the actions in place as the storage request completes.
        let mut meter = el().h(4.).w_full();
        if let Some(fraction) = fraction {
            meter = meter.key("quota").radius(2.).fill(self.border).child(
                el().w_frac(fraction as f32).h(4.).radius(2.).fill(if full {
                    self.signal
                } else {
                    self.fg
                }),
            );
        }
        let name = s.user.name();
        let mut identity = row().gap(7.).center_y().child(
            txt(name, 15., 600., self.fg)
                .key("username")
                .min_w(0.)
                .shrink()
                .truncate()
                .help_when_truncated(name),
        );
        if name != s.user.username {
            let handle = format!("@{}", s.user.username);
            identity = identity.child(
                self.small(&handle)
                    .min_w(0.)
                    .shrink()
                    .truncate()
                    .help_when_truncated(handle),
            );
        }
        let access = if s.lib.library.is_some() {
            "Uploads and Library"
        } else {
            "Uploads only"
        };
        col()
            .px(14.)
            .py(14.)
            .gap(14.)
            .child(
                row().gap(12.).center_y().child(self.avatar(s, 40.)).child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(3.)
                        .child(identity)
                        .child(self.hint(access).help("Access granted to Funkbild Sync")),
                ),
            )
            .child(
                col()
                    .gap(8.)
                    .child(
                        row()
                            .center_y()
                            .child(self.hint("Storage"))
                            .child(flex())
                            .child(
                                txt(detail, 13., 500., if full { self.trouble } else { self.fg })
                                    .key("storage"),
                            ),
                    )
                    .child(meter),
            )
    }

    fn appearance(&self, s: &State) -> El {
        let mut choices = row()
            .role("radiogroup")
            .label("Appearance")
            .padding(2.)
            .radius(8.)
            .fill(self.input);
        for (scheme, title, key) in [
            (ColorScheme::System, "System", "theme-system"),
            (ColorScheme::Light, "Light", "theme-light"),
            (ColorScheme::Dark, "Dark", "theme-dark"),
        ] {
            let active = s.appearance == scheme;
            let mut choice = self
                .action(key, title, move |s, tx| s.set_appearance(scheme, tx))
                .role("radio")
                .checked(active)
                .grow(1.)
                .center()
                .h(28.)
                .px(8.)
                .child(txt(
                    title,
                    12.,
                    600.,
                    if active { self.fg } else { self.muted },
                ));
            if active {
                choice = choice.fill(self.raised).border(1., self.strong);
            }
            choices = choices.child(choice);
        }
        choices
    }

    pub(super) fn account_panel(&self, s: &State) -> El {
        let wide = (self.viewport.0 - 24.).clamp(240., 320.);
        let panel = self
            .dialog("account", "Funkbild account")
            .modal(true, |s: &mut State| s.account_open = false)
            .anchored_fit("connection", rune::Side::Bottom, rune::Align::End, 8.);
        if s.sign_in.is_some() {
            return panel.w(wide).padding(14.).child(self.approval(s));
        }
        if !s.connected {
            return panel
                .w(wide)
                .child(col().padding(14.).child(self.sign_in_form(s)))
                .child(self.line())
                .child(col().padding(10.).child(self.appearance(s)));
        }
        let url = s.lib.instance.clone();
        let open = "Open web app in browser";
        panel
            .w(wide)
            .child(self.account_details(s))
            .child(self.line())
            .child(
                col()
                    .padding(4.)
                    .child(
                        self.action("open-server", open, move |s, tx| {
                            s.account_open = false;
                            if tx.open_url(&url).is_err() {
                                s.error =
                                    "Could not open the Funkbild web app in your browser".into();
                            }
                        })
                        .h(50.)
                        .child(
                            col()
                                .min_w(0.)
                                .grow(1.)
                                .gap(3.)
                                .child(self.label(open))
                                .child(
                                    self.small(hostname(&s.lib.instance))
                                        .key("account-host")
                                        .truncate_middle()
                                        .help(&s.lib.instance),
                                ),
                        ),
                    )
                    .children(s.lib.library.is_some().then(|| {
                        self.action("disconnect-library", "Switch to uploads only", |s, _| {
                            s.library_access(false)
                        })
                        .child(self.label("Switch to uploads only"))
                    })),
            )
            .child(self.line())
            .child(
                row()
                    .center_y()
                    .px(14.)
                    .py(8.)
                    .child(self.label("Appearance"))
                    .child(flex())
                    .child(self.appearance(s)),
            )
            .child(self.line())
            .child(
                col().padding(4.).child(
                    self.action("disconnect", "Sign out", |s, _| {
                        s.account_open = false;
                        s.send(Command::Disconnect);
                    })
                    .child(self.label("Sign out")),
                ),
            )
    }
}
