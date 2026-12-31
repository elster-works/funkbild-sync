//! Library mirrors the owner's catalogue. Opening a clip streams its current
//! cut in Funkbild. Only an explicit save or the archive writes a file.
use super::clips::{amount, clip_time, clip_url};
use super::icons::{CLIPS, PLAY};
use super::primitives::{ButtonStyle, INSET, flex, scroll_list, txt};
use super::{Palette, place};
use crate::{
    State,
    api::Media,
    browser::Scope,
    downloads::{CopyState, Row},
    recent::{Privacy, Remote, Status},
};
use rune::{Color, El, col, el, icon, row};

const SPLIT: f32 = 680.;

fn duration(ms: Option<u64>) -> String {
    ms.map(|n| format!("{}:{:02}", n / 60000, n / 1000 % 60))
        .unwrap_or_default()
}

impl Palette {
    pub(super) fn library(&self, s: &State) -> El {
        let page = col().key("library-page").grow(1.).min_h(0.).gap(14.);
        if !s.connected {
            return page.child(self.recent_grid(s, None));
        }
        if s.lib.library.is_none() {
            let title = "Browse clips from every device";
            let detail = "Approve read access in your browser to see all your clips, including private drafts. You choose what to download.";
            let connect = s.sign_in.is_none().then(|| {
                self.button(
                    "connect-library",
                    "Connect your library",
                    ButtonStyle::Primary,
                    |s, _| s.connect_library(),
                )
            });
            if s.recent_rows(false).next().is_none() {
                return page.child(self.introduction(&CLIPS, title, detail, connect));
            }
            // Scroll the prompt with recent clips so a short window can
            // still show a full card, even with an error banner.
            let words = col()
                .min_w(0.)
                .gap(4.)
                .child(txt(title, 15., 600., self.fg))
                .child(self.prose(detail));
            let intro = if self.viewport.0 < 620. {
                col()
                    .gap(10.)
                    .child(words)
                    .children(connect.map(El::self_start))
            } else {
                row()
                    .w_full()
                    .gap(22.)
                    .center_y()
                    .child(words.grow(1.))
                    .children(connect)
            };
            return page.child(self.recent_grid(s, Some(intro)));
        }
        let Some(rows) = &s.browser.rows else {
            return page.child(self.empty("Checking your library…", ""));
        };
        if rows.is_empty() {
            return page.child(self.introduction(
                &CLIPS,
                "Your library is empty",
                "Upload a recording from Folders to add your first clip. It starts as a private draft.",
                Some(self.button("library-folders", "Open folders", ButtonStyle::Secondary, |s, _| {
                    s.navigate(crate::Page::Folders)
                })),
            ));
        }
        let narrow = self.viewport.0 < SPLIT;
        let selected = s
            .browser
            .visible()
            .find(|r| Some(r.source.id) == s.browser.selected);
        if narrow && let Some(entry) = selected {
            return page
                .gap(6.)
                .child(
                    self.button(
                        "back-library",
                        "Back to clips",
                        ButtonStyle::Quiet,
                        |s, _| s.browser.selected = None,
                    )
                    .self_start()
                    .ml(-INSET),
                )
                .child(self.library_detail(s, entry));
        }
        let current = selected.or_else(|| s.browser.visible().next());
        let mut left = col().min_h(0.).gap(10.).child(self.library_tools(s));
        if let Some(entry) = current {
            left = left.child(self.library_list(s, (!narrow).then_some(entry.source.id)));
        }
        if narrow && current.is_some() {
            return page.child(left.grow(1.));
        }
        let detail = if let Some(entry) = current {
            self.library_detail(s, entry)
        } else {
            let (title, detail) = if !s.browser.query.text.trim().is_empty() {
                ("No matching clips", "Try another title or game.")
            } else {
                match s.browser.scope {
                    Scope::All => (
                        "No clips yet",
                        "Clips appear here when you upload them to Funkbild.",
                    ),
                    Scope::Local => (
                        "No local originals",
                        "Open All clips to download an original.",
                    ),
                    Scope::Missing => (
                        "Nothing to restore",
                        "No previously synced originals are missing from this computer.",
                    ),
                }
            };
            self.empty(title, detail)
        };
        if narrow {
            page.child(left).child(detail)
        } else {
            page.child(
                row()
                    .min_h(0.)
                    .grow(1.)
                    .gap(24.)
                    .child(left.w((self.viewport.0 * 0.35).clamp(276., 392.)))
                    .child(detail.min_w(0.)),
            )
        }
    }

    fn library_list(&self, s: &State, selected: Option<uuid::Uuid>) -> El {
        let mut list = scroll_list(format!("library-list-{}", s.browser.page))
            .gap(3.)
            .pb(14.);
        for (i, entry) in s.browser.visible().enumerate() {
            let id = entry.source.id;
            let clip = &entry.source.clip;
            let selected = Some(id) == selected;
            let mut item = self
                .action(format!("library-clip-{i}"), &clip.title, move |s, _| {
                    s.browser.selected = Some(id)
                })
                .a11y_selected(selected)
                .h(66.)
                .gap(12.);
            if selected {
                item = item.fill(self.hover);
            }
            let subtitle = if clip.status == Status::Ready {
                clip.game_name().unwrap_or_default()
            } else {
                clip.label()
            };
            list = list.child(
                item.child(self.poster(s, entry, false).size(84., 47.))
                    .child(
                        col()
                            .min_w(0.)
                            .grow(1.)
                            .gap(4.)
                            .child(
                                txt(&clip.title, 13., 600., self.fg)
                                    .truncate()
                                    .help_when_truncated(&clip.title),
                            )
                            .child(
                                row()
                                    .gap(6.)
                                    .child(self.small(subtitle).grow(1.).min_w(0.).truncate())
                                    .child(self.small(duration(clip.duration_ms))),
                            ),
                    ),
            );
        }
        let mut left = col().grow(1.).min_h(0.).gap(4.).child(list);
        if s.browser.pages() > 1 {
            left = left.child(row().center().mb(10.).child(self.pager(
                s.browser.page,
                s.browser.pages(),
                State::show_library_page,
            )));
        }
        left
    }

    fn library_tools(&self, s: &State) -> El {
        let mut tabs = row().ml(-INSET).center_y();
        for (scope, key, label) in [
            (Scope::All, "library-all", "All clips"),
            (Scope::Local, "library-local", "Local originals"),
            (Scope::Missing, "library-missing", "Missing"),
        ] {
            let selected = s.browser.scope == scope;
            let mut tab = self
                .action(key, label, move |s, _| {
                    s.browser.scope = scope;
                    s.show_library_page(0);
                })
                .a11y_selected(selected)
                .child(txt(
                    label,
                    13.,
                    600.,
                    if selected { self.fg } else { self.muted },
                ));
            if selected {
                tab = tab.child(
                    el().pin(Some(INSET), None, Some(INSET), Some(0.))
                        .h(2.)
                        .fill(self.fg),
                );
            }
            tabs = tabs.child(tab);
        }
        let search = row().child(
            self.field(
                "library-search",
                "Search clips",
                "Search clips or games",
                &s.browser.query,
                |s| &mut s.browser.query,
                |_, _| {},
            )
            .h(32.)
            .padding(8.),
        );
        col().gap(8.).child(search).child(tabs)
    }

    fn poster(&self, s: &State, entry: &Row, large: bool) -> El {
        let id = entry.source.id;
        let frame = el().fill(self.raised).clip_rounded(6.).radius(6.);
        if let Some((_, image)) = s.browser.posters.get(&id) {
            let fit = if large {
                rune::SurfaceFit::Fit
            } else {
                rune::SurfaceFit::Fill
            };
            frame.pixels_fit(image.pixels(), fit)
        } else if large {
            frame.child(self.water())
        } else {
            frame.child(self.missing_picture(&id.to_string()))
        }
    }

    fn library_detail(&self, s: &State, entry: &Row) -> El {
        let source = &entry.source;
        let clip = &source.clip;
        let id = source.id.to_string();
        let remote = Remote {
            id: id.clone(),
            slug: clip.game_ref.as_ref().map(|g| g.slug.clone()),
        };
        let url = clip_url(&s.lib.instance, &remote, None);
        let short = self.viewport.1 < 440.;
        let mut detail = scroll_list(format!("detail-{id}"))
            .gap(if short { 8. } else { 12. })
            .pb(if short { 10. } else { 20. });
        // Leave room for metadata, actions and the optional transfer bar.
        let mut reserved = if short { 174. } else { 196. };
        if self.viewport.0 < SPLIT {
            reserved += 38.; // Back to clips
        }
        if s.progress.is_some() || s.sign_in.is_some() {
            reserved += super::bar::BAR_HEIGHT;
        }
        let mut poster = self
            .poster(s, entry, true)
            .w_full()
            .aspect_ratio(16. / 9.)
            .max_h((self.viewport.1 - reserved).max(88.));
        let ready = clip.status == Status::Ready;
        if ready && let Some(link) = url.clone() {
            let image = clip.media_kind.as_deref() == Some("image");
            let watch = if image {
                "View on Funkbild"
            } else {
                "Watch on Funkbild"
            };
            poster = poster
                .key("watch")
                .label(watch)
                .help(watch)
                .role("link")
                .focusable(true)
                .press_on_return()
                .hover_brightness(1.05)
                .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                    if tx.open_url(&link).is_err() {
                        s.error = "Unable to open Funkbild".into()
                    }
                })
                .child(
                    row()
                        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
                        .center()
                        .child(if image {
                            row()
                                .fill(self.fg)
                                .radius(8.)
                                .px(14.)
                                .h(34.)
                                .center_y()
                                .child(txt(watch, 13., 600., self.on_ink))
                        } else {
                            row()
                                .size(48., 48.)
                                .radius(24.)
                                .center()
                                .fill(Color::BLACK.alpha(0.62))
                                .child(icon(&PLAY, 24.).color(Color::WHITE).a11y_hidden())
                        }),
                );
        }
        let when = clip
            .posted_at()
            .map(|at| clip_time(at, time::OffsetDateTime::now_utc()))
            .unwrap_or_default();
        detail = detail.child(poster).child(
            col()
                .gap(4.)
                .child(
                    row()
                        .gap(10.)
                        .center_y()
                        .child(
                            txt(&clip.title, 18., 600., self.fg)
                                .grow(1.)
                                .min_w(0.)
                                .truncate()
                                .help_when_truncated(&clip.title),
                        )
                        .child(self.small(clip.label())),
                )
                .child(
                    row()
                        .gap(12.)
                        .child(
                            self.hint(clip.game_name().unwrap_or_default())
                                .grow(1.)
                                .min_w(0.)
                                .truncate(),
                        )
                        .child(self.small(when)),
                ),
        );
        if clip.status == Status::Failed
            && let Some(reason) = &clip.failure_reason
        {
            detail = detail.child(self.prose(reason));
        }
        let edit = format!(
            "{}/library/clips/{id}",
            s.lib.instance.trim_end_matches('/')
        );
        let mut actions = row().gap(6.).center_y().child(self.button(
            "edit-clip",
            "Edit in Funkbild",
            ButtonStyle::Secondary,
            move |s, tx| {
                if tx.open_url(&edit).is_err() {
                    s.error = "Unable to open the editor".into()
                }
            },
        ));
        if ready
            && matches!(clip.privacy, Privacy::Public | Privacy::Unlisted)
            && let Some(link) = url
        {
            actions = actions.child(self.copy_link(s, "library-copy".into(), &id, link));
        }
        if clip.original_size().is_some() {
            actions = actions.child(flex());
            let active = matches!(s.progress.as_ref().map(|p| p.phase),
                Some(crate::transfer::Phase::Downloading(active)) if active == source.id);
            if active {
                actions = actions.child(self.pending("Downloading"));
            } else if s.pending_saves.contains_key(&id) {
                actions = actions.child(self.pending("Queued"));
            } else if let CopyState::Here(path) = &entry.copy {
                let path = path.clone();
                actions = actions.child(self.button(
                    "open-original",
                    "Open file",
                    ButtonStyle::Secondary,
                    move |s, tx| {
                        if tx.open_path(&path).is_err() {
                            s.error = "Unable to open the original".into()
                        }
                    },
                ));
                if let Some(version) = clip.cut_version() {
                    let version = version.to_owned();
                    if self.viewport.0 < 760. {
                        detail = detail.child(actions);
                        actions = row().child(flex());
                    }
                    actions = actions.child(self.button(
                        "save-cut",
                        "Save cut",
                        ButtonStyle::Primary,
                        move |s, _| s.save_media(id.clone(), Media::Cut(version.clone())),
                    ));
                }
            } else if entry.has_download_menu() {
                let selected = source.id;
                actions = actions.child(self.button(
                    "download-clip",
                    "Download",
                    ButtonStyle::Primary,
                    move |s, _| {
                        s.browser.selected = Some(selected);
                        s.browser.saving = Some(selected);
                    },
                ));
            } else {
                actions = actions.child(self.button(
                    "restore",
                    "Restore",
                    ButtonStyle::Primary,
                    move |s, _| s.save_media(id.clone(), Media::Original),
                ));
            }
        }
        detail.child(actions)
    }

    pub(super) fn download_panel(&self, s: &State, entry: &Row) -> El {
        let clip = &entry.source.clip;
        let id = entry.source.id.to_string();
        let mut panel = self
            .dialog("download-panel", "Download clip")
            .anchored_fit("download-clip", rune::Side::Bottom, rune::Align::End, 6.)
            .modal(true, |s: &mut State| s.browser.saving = None)
            .w((self.viewport.0 - 24.).clamp(240., 370.))
            .padding(14.)
            .gap(12.)
            .child(txt(&clip.title, 15., 600., self.fg).truncate());
        let mut saves = Vec::new();
        if let Some(version) = clip.cut_version() {
            let version = version.to_owned();
            let key = id.clone();
            saves.push(
                row()
                    .h(56.)
                    .px(10.)
                    .gap(8.)
                    .center_y()
                    .child(self.label("Current cut").grow(1.).min_w(0.).truncate())
                    .child(self.small(duration(clip.duration_ms)))
                    .child(self.button(
                        "save-cut",
                        "Save cut",
                        ButtonStyle::Primary,
                        move |s, _| s.save_media(key.clone(), Media::Cut(version.clone())),
                    )),
            );
        }
        if let Some(size) = clip.original_size() {
            let (key, title) = if entry.copy == CopyState::Missing {
                ("restore", "Restore")
            } else {
                ("save-original", "Save original")
            };
            saves.push(
                row()
                    .h(56.)
                    .px(10.)
                    .gap(8.)
                    .center_y()
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(2.)
                            .child(self.label("Full original").truncate())
                            .child(self.small(amount(size))),
                    )
                    .child(self.small(duration(clip.source_duration_ms.or(clip.duration_ms))))
                    .child(
                        self.button(key, title, ButtonStyle::Secondary, move |s, _| {
                            s.save_media(id.clone(), Media::Original)
                        }),
                    ),
            );
        }
        panel = panel.child(self.block(saves));
        if clip.cut_version().is_some() {
            let note = "The original includes footage you trimmed out. Later edits won’t change saved files.";
            panel = panel.child(self.small(note).wrap());
        }
        if let Some(dir) = &s.lib.downloads {
            panel.child(
                self.small(format!("Save to {}", place(dir)))
                    .truncate_middle(),
            )
        } else {
            panel.child(
                self.small("Choose a folder when saving your first clip.")
                    .wrap(),
            )
        }
    }
}
