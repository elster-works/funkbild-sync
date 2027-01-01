//! The recordings in one folder.
use super::clips::{amount, clip_time, clip_url, edited_title};
use super::primitives::{ButtonStyle, INSET, PAGE_GAP, counted, flex, scroll_list, txt};
use super::{
    Palette,
    icons::{FOLDER, RIGHT},
    name,
};
use crate::{
    State,
    activity::{Outcome, Stage},
    files,
};
use rune::{El, col, icon, row};
use std::path::Path;

/// Upload history belongs to an account, so nobody knows it while signed out.
fn unknown(s: &State) -> bool {
    s.can_reconnect() || s.sign_in.is_some()
}

impl Palette {
    fn breadcrumbs(&self, s: &State, folder: &Path, playing: bool) -> El {
        let mut trail = row()
            .min_w(0.)
            .shrink()
            .center_y()
            .ml(-INSET)
            .child(
                self.button("back-folders", "Folders", ButtonStyle::Quiet, |s, _| {
                    s.browse(None, 0)
                }),
            );
        // Only offer paths within a configured root. Keep the nearest
        // parent visible when a long path won't fit in a narrow window.
        let root = s
            .lib
            .roots
            .iter()
            .find(|r| folder.starts_with(r))
            .map_or(folder, |p| p.as_path());
        let mut ancestors: Vec<_> = folder
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(root))
            .take(if self.viewport.0 < 620. { 1 } else { 3 })
            .collect();
        if playing {
            ancestors.insert(0, folder);
        }
        for (i, path) in ancestors.into_iter().enumerate().rev() {
            let dir = path.to_owned();
            let title = name(path);
            let page = if path == folder { s.file_page } else { 0 };
            trail = trail.child(icon(&RIGHT, 14.).color(self.faint)).child(
                self.action(format!("ancestor-{i}"), &title, move |s, _| {
                    s.browse(Some(dir.clone()), page)
                })
                .min_w(0.)
                .shrink()
                .max_w(160.)
                .child(
                    self.hint(&title)
                        .min_w(0.)
                        .truncate_middle()
                        .help_when_truncated(title),
                ),
            );
        }
        let title = s
            .local_player
            .as_ref()
            .map_or_else(|| name(folder), |v| name(&v.path));
        trail.child(icon(&RIGHT, 14.).color(self.faint)).child(
            txt(&title, 15., 600., self.fg)
                .ml(8.)
                .min_w(0.)
                .shrink()
                .truncate_middle()
                .help_when_truncated(title),
        )
    }

    pub(super) fn recordings(&self, s: &State, folder: &Path) -> El {
        let count = s.folder_files().len();
        let path = folder.to_owned();
        let heading = self.breadcrumbs(s, folder, s.local_player.is_some());
        if let Some(video) = &s.local_player {
            return self.local_video(s, video, heading);
        }
        let open_folder = self.button(
            "open-folder",
            "Open folder",
            ButtonStyle::Secondary,
            move |s, tx| {
                if tx.open_path(&path).is_err() {
                    s.error = "Unable to open folder".into();
                }
            },
        );
        let pager = (count > files::PAGE_SIZE).then(|| {
            self.pager(s.file_page, count.div_ceil(files::PAGE_SIZE), |s, page| {
                s.browse(s.folder.clone(), page)
            })
        });
        let header = if let Some(pager) = pager {
            if self.viewport.0 < 670. {
                col().gap(8.).child(heading).child(
                    row()
                        .center_y()
                        .gap(8.)
                        .child(pager.ml(-9.))
                        .child(flex())
                        .child(open_folder),
                )
            } else {
                heading.child(flex()).child(pager.mr(8.)).child(open_folder)
            }
        } else if self.viewport.0 < 480. {
            col().gap(4.).child(heading).child(open_folder.self_start())
        } else {
            heading.child(flex()).child(open_folder)
        };
        let mut page = col()
            .key("recordings")
            .grow(1.)
            .min_h(0.)
            .gap(PAGE_GAP)
            .child(header);
        let left = if s.connected { s.left_here().len() } else { 0 };
        if left > 0 {
            page = page.child(
                row()
                    .center_y()
                    .gap(12.)
                    .child(
                        self.hint(format!(
                            "{} on Funkbild.",
                            counted(left, "recording isn’t", "recordings aren’t")
                        ))
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                    )
                    .child(self.button(
                        "upload-all",
                        "Upload all",
                        ButtonStyle::Secondary,
                        |s, _| s.uploading_all = true,
                    )),
            );
        }
        let children: Vec<_> = s
            .folders
            .iter()
            .filter(|(p, _)| p.parent() == Some(folder))
            .map(|(p, n)| (p.clone(), *n))
            .collect();
        if count == 0 && children.is_empty() {
            return page.child(self.empty(
                "No recordings here",
                "MP4 files show up once your recorder saves them to this folder.",
            ));
        }
        let mut grid = scroll_list(format!("files-{}-{}", folder.display(), s.file_page))
            .gap(18.)
            .pb(24.);
        if !children.is_empty() && s.file_page == 0 {
            grid = grid.child(self.clip_grid().gaps(8., 16.).children(
                children.into_iter().enumerate().map(|(i, (path, count))| {
                    let title = name(&path);
                    self.action(format!("child-{i}"), &title, move |s, _| {
                        s.browse(Some(path.clone()), 0)
                    })
                    .min_w(0.)
                    .h(46.)
                    .border(1., self.border)
                    .child(icon(&FOLDER, 20.).color(self.muted))
                    .child(
                        self.label(&title)
                            .grow(1.)
                            .min_w(0.)
                            .truncate_middle()
                            .help_when_truncated(title),
                    )
                    .child(self.small(count.to_string()))
                }),
            ));
        }
        if count > 0 {
            grid = grid.child(
                self.clip_grid().children(
                    s.visible_files()
                        .iter()
                        .enumerate()
                        .map(|(i, file)| self.recording(s, i, file)),
                ),
            );
        }
        page.child(grid)
    }

    fn recording(&self, s: &State, i: usize, file: &files::Recording) -> El {
        let filename = name(&file.path);
        // Every recording is an MP4, so its name needs no extension.
        let title = file.path.file_stem().unwrap_or_default().to_string_lossy();
        let remote = file.remote.as_ref();
        let meta = remote.and_then(|r| s.metadata.get(&r.id));
        let clip = meta.and_then(|m| m.clip.as_ref());
        let active = s.progress.as_ref().filter(|job| job.path == file.path);
        let missing = remote.is_some() && meta.is_some_and(|m| m.unavailable);
        let mut detail = None;
        let entry = s.upload_entry(&file.path);
        let stage = entry.map(|entry| s.stage(entry));
        if let Some(Outcome::Failed(why)) = entry.map(|e| &e.outcome)
            && stage == Some(Stage::Failed)
        {
            detail = Some(
                txt(why, 12., 400., self.trouble)
                    .truncate()
                    .help_when_truncated(why),
            );
        } else if missing {
            detail = Some(
                self.small("No longer on Funkbild")
                    .truncate()
                    .help_when_truncated("No longer on Funkbild"),
            );
        } else if let Some(edited) = edited_title(&file.path, clip) {
            detail = Some(self.small(edited).truncate().help_when_truncated(edited));
        }
        let path = file.path.clone();
        let recorded = clip_time(file.stamp.modified.into(), time::OffsetDateTime::now_utc());
        let info = row()
            .center_y()
            .gap(8.)
            .child(self.hint(recorded).min_w(0.).grow(1.).truncate())
            .child(self.small(amount(file.stamp.size)));
        let local = self
            .clip_card(
                format!("file-{i}"),
                &title,
                self.picture(s, &file.path, Some(file.stamp))
                    .w_full()
                    .aspect_ratio(16. / 9.),
                info,
                move |s, _| {
                    let player = rune::Player::file(path.clone());
                    if let Some(wake) = &s.player_waker {
                        player.set_waker(wake.clone());
                    }
                    player.set_muted(false);
                    player.play();
                    s.local_player = Some(files::LocalPlayer {
                        path: path.clone(),
                        player,
                    });
                },
            )
            .label(format!("Play {filename}"));
        let words = |t: &str, ink| txt(t, 13., 500., ink).truncate();
        let state = match remote {
            _ if active.is_some() => words(active.map_or("", |job| job.phase.label()), self.fg),
            None if s.folder == s.lib.downloads => words("Saved cut", self.muted),
            None if unknown(s) => words("", self.faint),
            None if stage == Some(Stage::Queued) => self.hint("Queued"),
            None if s.connected => {
                let path = file.path.clone();
                let (title, style) = if stage == Some(Stage::Failed) {
                    ("Retry", ButtonStyle::Secondary)
                } else {
                    ("Upload", ButtonStyle::Quiet)
                };
                self.button(format!("upload-{i}"), title, style, move |s, _| {
                    s.upload(vec![path.clone()])
                })
                .ml(if style == ButtonStyle::Quiet {
                    -INSET
                } else {
                    0.
                })
            }
            None => words("Not uploaded", self.faint),
            Some(remote) if missing => {
                if s.reuploads.contains(&remote.id) {
                    self.hint("Queued")
                } else if s.connected {
                    self.reupload(i, &file.path, &remote.id)
                } else {
                    words("", self.faint)
                }
            }
            Some(remote) => {
                let status = Palette::clip_status(meta).unwrap_or("Synced");
                match clip_url(&s.lib.instance, remote, meta) {
                    Some(url) => self
                        .open_clip(format!("remote-{i}"), status, url)
                        .ml(-INSET),
                    None => words(status, self.muted),
                }
            }
        };
        col().min_w(0.).gap(4.).child(local).child(
            row()
                .center_y()
                .gap(8.)
                .child(state)
                .children(detail.map(|text| text.min_w(0.).shrink())),
        )
    }
    /// A folder can hold years of footage, so say how much before sending it.
    pub(super) fn upload_all_panel(&self, s: &State) -> El {
        let left = s.left_here();
        let size = left.iter().map(|(_, size)| size).sum();
        self.dialog("upload-all-panel", "Upload every recording here")
            .anchored_fit("upload-all", rune::Side::Bottom, rune::Align::End, 6.)
            .modal(true, |s: &mut State| s.uploading_all = false)
            .w((self.viewport.0 - 24.).clamp(240., 322.))
            .padding(16.)
            .gap(6.)
            .child(txt(
                format!("Upload {}?", counted(left.len(), "recording", "recordings")),
                15.,
                600.,
                self.fg,
            ))
            .child(self.prose(format!(
                "{} in total. They arrive as private drafts, after anything you record in the meantime.",
                amount(size)
            )))
            .child(
                row()
                    .mt(10.)
                    .gap(8.)
                    .justify_end()
                    .child(
                        self.button("keep-local", "Cancel", ButtonStyle::Quiet, |s, _| {
                            s.uploading_all = false
                        }),
                    )
                    .child(self.button(
                        "confirm-upload-all",
                        "Upload",
                        ButtonStyle::Primary,
                        |s, _| {
                            s.uploading_all = false;
                            let paths = s.left_here().into_iter().map(|(path, _)| path);
                            s.upload(paths.collect());
                        },
                    )),
            )
    }
}
