//! The destination and optional archive are independent of Library access.
use super::clips::amount;
use super::primitives::{ButtonStyle, FORM, PAGE_GAP, counted, flex, scroll_list, txt};
use super::{Palette, name, place};
use crate::{
    Command, Page, State,
    api::{Media, SignIn},
};
use rune::{El, col, row};
use std::path::PathBuf;

impl State {
    pub(super) fn library_access(&mut self, enabled: bool) {
        if self.connected && self.sign_in.is_none() && self.lib.library.is_some() != enabled {
            self.account_open = false;
            self.error.clear();
            self.sign_in = Some(SignIn::Checking);
            self.send(Command::Library(enabled));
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
        heading = heading.child(self.button(
            "manage-downloads",
            "Manage downloads",
            ButtonStyle::Quiet,
            |s, _| s.navigate(Page::Downloads),
        ));
        let Some(dir) = &s.lib.downloads else {
            return block.child(heading).child(
                self.hint("Choose a folder when you download your first clip.")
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
                    .child(self.small(place(dir)).truncate_middle()),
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

    pub(super) fn download_settings(&self, s: &State) -> El {
        let current = s.lib.downloads.as_ref();
        let target = s.download_target.as_ref().or(current);
        let archive = s.lib.archive();
        let heading = self.back_heading_to("back-folders", "Downloads", |s, _| {
            s.navigate(Page::Folders)
        });
        let folder = row()
            .min_h(60.)
            .px(12.)
            .py(10.)
            .center_y()
            .gap(12.)
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(3.)
                    .child(self.label("Download folder"))
                    .child(
                        self.small(target.map_or_else(
                            || "Outside your recording folders".into(),
                            |dir| place(dir),
                        ))
                        .truncate_middle(),
                    ),
            )
            .child(self.button(
                "choose-downloads",
                if target.is_some() {
                    "Change"
                } else {
                    "Choose folder"
                },
                ButtonStyle::Secondary,
                |s, _| choose(s, None),
            ));
        let mut form = scroll_list("download-options")
            .max_w(FORM)
            .gap(PAGE_GAP)
            .pb(24.)
            .child(self.block([folder]));
        if let Some(dir) = target.filter(|_| target != current).cloned() {
            form = form.child(
                self.button(
                    "save-folder",
                    "Save folder",
                    ButtonStyle::Secondary,
                    move |s, _| s.send(Command::Downloads(dir.clone(), archive)),
                )
                .self_start(),
            );
            if current.is_some() {
                form = form.child(self.small("Earlier downloads stay where they are.").wrap());
            }
        }
        form = form.child(txt("Keep originals on this computer", 15., 600., self.fg));
        if archive {
            form = form.child(self.prose(
                "Stopping automatic downloads keeps your files here. \
                 You can still download individual clips in Library.",
            ));
            if let Some(dir) = current.cloned() {
                form = form.child(
                    self.button(
                        "stop-archive",
                        "Stop automatic downloads",
                        ButtonStyle::Secondary,
                        move |s, _| s.send(Command::Downloads(dir.clone(), false)),
                    )
                    .self_start(),
                );
            }
        } else {
            form = form.child(self.prose(
                "Download every available MP4 original and new ones as they arrive. \
                 This includes private clips and footage you trimmed out. \
                 Previously removed copies stay off this computer.",
            ));
            if let Some((count, bytes)) = s.browser.estimate() {
                let detail = match count {
                    0 => "No originals to download yet.".to_owned(),
                    _ => format!(
                        "{} to download now, requiring {}.",
                        counted(count, "original", "originals"),
                        amount(bytes)
                    ),
                };
                form = form.child(self.hint(detail).wrap());
                if let Some(dir) = target.cloned() {
                    form = form.child(
                        self.button(
                            "start-archive",
                            "Keep originals",
                            ButtonStyle::Primary,
                            move |s, _| s.send(Command::Downloads(dir.clone(), true)),
                        )
                        .self_start(),
                    );
                    if !s.lib.running {
                        form =
                            form.child(self.small("Downloads start when you resume sync.").wrap());
                    }
                }
            } else {
                form = form.child(self.hint("Checking your library…"));
            }
        }
        col()
            .grow(1.)
            .min_h(0.)
            .gap(PAGE_GAP)
            .child(heading)
            .child(form)
    }
}
