//! The destination and optional archive are independent of Library access.
use super::clips::amount;
use super::primitives::{ButtonStyle, FORM, PAGE_GAP, counted, flex, scroll_list, txt};
use super::{Palette, name, place};
use crate::{
    Command, LibraryMode, Page, State,
    api::{Media, SignIn},
};
use rune::{El, col, el, row};
use std::path::{Path, PathBuf};

impl State {
    pub(super) fn connect_library(&mut self) {
        if self.connected && self.sign_in.is_none() && self.lib.library.is_none() {
            self.account_open = false;
            self.error.clear();
            self.sign_in = Some(SignIn::Checking);
            self.send(Command::ConnectLibrary);
        }
    }

    pub(super) fn save_media(&mut self, id: String, media: Media) {
        self.browser.saving = None;
        if !self.connected || self.lib.library.is_none() || self.sign_in.is_some() {
            return;
        }
        if self.lib.downloads.is_some() {
            self.queue_media(id, media, None);
        } else {
            choose(self, Some((id, media)));
        }
    }

    pub(crate) fn queue_media(&mut self, id: String, media: Media, folder: Option<PathBuf>) {
        if self.pending_saves.contains_key(&id) {
            return;
        }
        self.pending_saves.insert(id.clone(), media.clone());
        if let Some(worker) = &self.worker {
            worker.download(id, media, folder);
        }
    }
}

fn choose(s: &mut State, save: Option<(String, Media)>) {
    let Some(app) = s.app.clone() else { return };
    let account = s.lib.account.clone();
    let instance = s.lib.instance.clone();
    let page = s.page;
    std::thread::spawn(move || {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a Funkbild download folder outside your recording folders")
            .pick_folder()
        {
            app.update(move |s, _| {
                if s.page == page
                    && s.connected
                    && s.lib.library.is_some()
                    && s.lib.account == account
                    && s.lib.instance == instance
                    && s.sign_in.is_none()
                {
                    s.error.clear();
                    if let Some((id, media)) = save {
                        if s.lib.downloads.is_none() {
                            s.queue_media(id, media, Some(path));
                        }
                    } else {
                        s.download_target = Some(path);
                    }
                }
            });
        }
    });
}

impl Palette {
    pub(super) fn manage_downloads(&self) -> El {
        self.button(
            "manage-downloads",
            "Manage downloads",
            ButtonStyle::Quiet,
            |s, _| s.navigate(Page::Downloads),
        )
    }

    pub(super) fn download_folder(&self, s: &State) -> El {
        let mut heading = row()
            .min_h(32.)
            .center_y()
            .child(txt("From Funkbild", 15., 600., self.fg))
            .child(flex());
        let block = col().gap(6.);
        if !s.connected {
            let state = if s.sign_in.is_some() || s.lib.signed_in {
                "Connecting to Funkbild"
            } else {
                "Sign in to resume"
            };
            return block.child(heading).child(self.hint(state));
        }
        heading = heading.child(self.manage_downloads());
        let Some(dir) = &s.lib.downloads else {
            return block.child(heading).child(
                self.hint("Save individual clips from Library or set up automatic downloads.")
                    .wrap(),
            );
        };
        let count = s.files.get(dir).map_or(0, Vec::len);
        let path = dir.clone();
        let entry = self
            .action("browse-downloads", "Browse downloads", move |s, _| {
                s.browse(Some(path.clone()), 0)
            })
            .h(56.)
            .gap(12.)
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(self.label(name(dir)).truncate_middle())
                    .child(
                        self.small(place(dir))
                            .truncate_middle()
                            .help_when_truncated(dir.display().to_string()),
                    ),
            )
            .child(self.hint(counted(count, "file", "files")));
        let mut block = block.child(heading).child(self.block([entry]));
        if s.lib.archive() {
            block = block.child(
                self.small("New originals download automatically while sync is running.")
                    .wrap(),
            );
        }
        block
    }

    fn destination_row(&self, target: Option<&Path>) -> El {
        let location = match target {
            Some(dir) => self
                .hint(place(dir))
                .key("download-path")
                .truncate_middle()
                .help(dir.display().to_string()),
            None => self.hint("Outside your recording folders").wrap(),
        };
        let words = col()
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(self.label("Download folder"))
            .child(location);
        let pick = self.button(
            "choose-downloads",
            if target.is_some() {
                "Change"
            } else {
                "Choose folder"
            },
            if target.is_some() {
                ButtonStyle::Secondary
            } else {
                ButtonStyle::Primary
            },
            |s, _| choose(s, None),
        );
        self.block([row()
            .px(14.)
            .py(if self.viewport.1 < 550. { 9. } else { 12. })
            .gap(12.)
            .center_y()
            .child(words)
            .child(pick)])
    }

    fn mode_choice(&self, mode: LibraryMode, selected: bool) -> El {
        let (key, title, detail) = match mode {
            LibraryMode::OnDemand => (
                "on-demand",
                "Only clips I choose",
                "Save cuts or originals from Library.",
            ),
            LibraryMode::KeepOriginals => (
                "keep-originals",
                "Keep originals",
                "Automatically save new and existing MP4 originals, including private drafts and footage you trimmed out.",
            ),
        };
        let mut radio = el()
            .size(16., 16.)
            .radius(8.)
            .center()
            .border(1., self.faint);
        if selected {
            radio = radio
                .fill(self.fg)
                .child(el().size(8., 8.).radius(4.).fill(self.on_ink));
        }
        row()
            .key(key)
            .role("radio")
            .label(title)
            .checked(selected)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State| s.download_mode = Some(mode))
            .hover(self.hover)
            .px(14.)
            .py(if self.viewport.1 < 550. { 9. } else { 12. })
            .gap(12.)
            .child(radio.mt(1.).a11y_hidden())
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(4.)
                    .child(self.label(title))
                    .child(self.prose(detail)),
            )
    }

    fn archive_estimate(&self, s: &State) -> El {
        match s.browser.estimate() {
            None => self.hint("Checking your library…"),
            Some((0, _)) => self.hint("No new originals to download.").wrap(),
            Some((n, size)) => row()
                .center_y()
                .gap(8.)
                .child(
                    self.hint(counted(n, "original to download", "originals to download"))
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                )
                .child(self.label(amount(size)).key("download-size")),
        }
    }

    pub(super) fn download_settings(&self, s: &State) -> El {
        let current = s.lib.downloads.as_ref();
        let target = s.download_target.as_ref().or(current);
        let mode = s
            .download_mode
            .or(s.lib.library)
            .unwrap_or(LibraryMode::OnDemand);
        let keep = mode == LibraryMode::KeepOriginals;
        let archive = s.lib.archive();
        let changed = target != current;
        let heading = self.back_heading_to("back-folders", "Downloads", |s, _| {
            s.navigate(Page::Folders)
        });
        let mut destination = col()
            .gap(8.)
            .child(self.destination_row(target.map(PathBuf::as_path)));
        if changed && current.is_some() {
            destination = destination.child(
                self.hint("Previous downloads stay in their original folder.")
                    .wrap(),
            );
        }
        let modes = self
            .block([
                self.mode_choice(LibraryMode::OnDemand, !keep),
                self.mode_choice(LibraryMode::KeepOriginals, keep),
            ])
            .role("radiogroup")
            .label("What to download");
        let mut options = col().gap(8.);
        if self.viewport.1 >= 440. {
            options = options.child(txt("What to download", 15., 600., self.fg));
        }
        options = options.child(modes);
        if keep {
            options = options.child(
                self.small("Restore missing originals separately in Library.")
                    .wrap(),
            );
            if !s.lib.running {
                options = options.child(
                    self.hint(
                        "Downloads start when you turn on Automatic sync in the account menu.",
                    )
                    .wrap(),
                );
            }
            options = options.child(self.archive_estimate(s));
        } else if archive {
            options = options.child(
                self.hint("Stopping automatic downloads keeps your saved files.")
                    .wrap(),
            );
        }
        // Keep the estimate and the action together, even in a short window.
        let gap = if self.viewport.1 < 440. {
            10.
        } else {
            PAGE_GAP
        };
        let mut form = scroll_list("download-options")
            .gap(gap)
            .pb(16.)
            .child(destination)
            .child(options);
        if let Some(dir) = target
            && (changed || archive != keep)
            && (!keep || archive || s.browser.rows.is_some())
        {
            let (key, label) = match (archive, keep) {
                (false, true) => ("start-archive", "Keep originals"),
                (true, false) => ("stop-archive", "Stop automatic downloads"),
                _ => ("save-folder", "Save folder"),
            };
            let folder = dir.clone();
            form = form.child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(flex())
                    .child(
                        self.button("cancel-downloads", "Cancel", ButtonStyle::Quiet, |s, _| {
                            s.navigate(Page::Folders)
                        }),
                    )
                    .child(self.button(key, label, ButtonStyle::Primary, move |s, _| {
                        s.send(Command::Downloads(folder.clone(), keep))
                    })),
            );
        }
        let page = col()
            .w_full()
            .max_w(FORM)
            .grow(1.)
            .min_h(0.)
            .gap(gap)
            .child(heading)
            .child(form);
        col().grow(1.).min_h(0.).items_center().child(page)
    }
}
