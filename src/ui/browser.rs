//! Library mirrors the owner's catalogue. Only an explicit save or the archive writes a file.
use super::account::SIGN_IN;
use super::clips::{amount, clip_time, clip_url};
use super::icons::{CLIPS, GAMEPAD, LEFT};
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
            let detail = "Use the same account to approve access to all your clips, including private drafts. You choose what to download.";
            let connect = s.sign_in.is_none().then(|| {
                self.button("connect-library", SIGN_IN, ButtonStyle::Primary, |s, _| {
                    s.connect_library()
                })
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
        if let Some((index, entry)) = s
            .browser
            .visible()
            .enumerate()
            .find(|(_, r)| Some(r.source.id) == s.browser.selected)
        {
            if s.browser.expanded && s.browser.playback.is_some() {
                return page.child(self.library_detail(s, entry));
            }
            return page
                .gap(8.)
                .child(
                    self.action("back-library", "Back to clips", move |s, tx| {
                        s.browser.select(None);
                        let key = format!("library-clip-{index}");
                        tx.scroll_into_view(key.clone());
                        tx.focus(key, false);
                    })
                    .ml(-INSET)
                    .self_start()
                    .gap(4.)
                    .child(icon(&LEFT, 15.).color(self.muted))
                    .child(self.hint("Back to clips")),
                )
                .child(self.library_detail(s, entry));
        }
        let mut page = page.child(self.library_tools(s));
        if s.browser.visible().next().is_none() {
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
            return page.child(self.empty(title, detail));
        }
        page = page.child(
            scroll_list(format!("library-list-{}", s.browser.page))
                .pb(20.)
                .child(
                    self.clip_grid().children(
                        s.browser
                            .visible()
                            .enumerate()
                            .map(|(i, entry)| self.library_card(s, i, entry)),
                    ),
                ),
        );
        if s.browser.pages() > 1 {
            page = page.child(row().center().mb(10.).child(self.pager(
                s.browser.page,
                s.browser.pages(),
                State::show_library_page,
            )));
        }
        page
    }

    fn library_card(&self, s: &State, i: usize, entry: &Row) -> El {
        let id = entry.source.id;
        let clip = &entry.source.clip;
        let version = clip.source_version.clone().filter(|v| {
            !v.is_empty()
                && clip.status == Status::Ready
                && clip.media_kind.as_deref() != Some("image")
        });
        let mut picture = self.poster(s, entry, false).w_full().aspect_ratio(16. / 9.);
        if let Some(ms) = clip.duration_ms {
            picture = picture.child(
                row()
                    .pin(None, None, Some(7.), Some(7.))
                    .px(5.)
                    .h(19.)
                    .center_y()
                    .radius(4.)
                    .fill(Color::BLACK.alpha(0.78))
                    .child(txt(duration(Some(ms)), 12., 600., Color::WHITE)),
            );
        }
        let date = clip
            .posted_at()
            .map(|at| clip_time(at, time::OffsetDateTime::now_utc()))
            .unwrap_or_default();
        let info = if clip.status == Status::Ready {
            row()
                .center_y()
                .gap(6.)
                .children(self.game_icon(s, entry, 16.))
                .child(
                    self.hint(clip.game_name().unwrap_or_default())
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                )
                .child(self.small(date))
        } else {
            row().child(self.hint(clip.label()))
        };
        self.clip_card(
            format!("library-clip-{i}"),
            &clip.title,
            picture,
            info,
            move |s, _| {
                s.browser.select(Some(id));
                if let Some(version) = &version {
                    s.play_clip(id, version.clone());
                }
            },
        )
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
        if self.viewport.0 < 600. {
            col().gap(8.).child(search).child(tabs)
        } else {
            row()
                .center_y()
                .child(tabs)
                .child(flex())
                .child(search.w((self.viewport.0 * 0.3).clamp(210., 340.)))
        }
    }

    fn game_icon(&self, s: &State, entry: &Row, size: f32) -> Option<El> {
        let clip = &entry.source.clip;
        clip.game_name().filter(|n| !n.is_empty())?;
        let image = clip
            .game_ref
            .as_ref()
            .and_then(|g| g.icon_url.as_ref())
            .and_then(|url| s.browser.icons.get(url))
            .filter(|image| image.size().is_some());
        Some(
            if let Some(image) = image {
                el().size(size, size)
                    .clip_rounded(3.)
                    .pixels_fit(image.pixels(), rune::SurfaceFit::Fit)
            } else {
                icon(&GAMEPAD, size.min(26.)).color(self.faint)
            }
            .a11y_hidden(),
        )
    }

    pub(super) fn poster(&self, s: &State, entry: &Row, large: bool) -> El {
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
        let mut reserved = if short { 208. } else { 236. };
        if s.progress.is_some() || s.sign_in.is_some() {
            reserved += super::bar::BAR_HEIGHT;
        }
        let ready = clip.status == Status::Ready;
        let expanded = s.browser.expanded && s.browser.playback.is_some();
        let height = self.viewport.1
            - if expanded {
                92. + if s.progress.is_some() {
                    super::bar::BAR_HEIGHT
                } else {
                    0.
                }
            } else {
                reserved
            };
        let poster = if ready && let Some(link) = url.clone() {
            self.player(s, entry, link, height)
        } else {
            self.poster(s, entry, true)
                .w_full()
                .aspect_ratio(16. / 9.)
                .max_h(height.max(88.))
        };
        if expanded {
            return col().grow(1.).min_h(0.).center().child(poster);
        }
        let when = clip
            .posted_at()
            .map(|at| clip_time(at, time::OffsetDateTime::now_utc()))
            .unwrap_or_default();
        detail = detail.child(poster).child(
            row()
                .center_y()
                .gap(12.)
                .children(self.game_icon(s, entry, 38.))
                .child(
                    col()
                        .min_w(0.)
                        .grow(1.)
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
                    if self.viewport.0 < 510. {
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
                        s.browser.select(Some(selected));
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
