//! Transport for the selected clip. Editing and image viewing stay in Funkbild.
use super::Palette;
use super::icons::{EXPAND, PAUSE, PLAY, SHRINK, SOUND, SOUND_OFF};
use super::primitives::{ButtonStyle, flex, txt};
use crate::{State, browser::PlayerMenu, downloads::Row};
use rune::{Color, Drag, El, Phase, Player, PlayerState, SurfaceFit, col, el, icon, row};

fn toggle(player: &Player) {
    if player.is_playing() {
        player.pause();
    } else {
        player.play();
    }
}

fn clock(seconds: f64) -> String {
    let n = seconds as u64;
    format!("{}:{:02}", n / 60, n % 60)
}

impl State {
    fn current_player(&self) -> Option<&Player> {
        self.local_player
            .as_ref()
            .map(|p| &p.player)
            .or_else(|| self.browser.playback.as_ref()?.player.as_ref())
    }

    pub fn poll_player(&mut self, tx: &mut rune::Tx) -> bool {
        let next = self.current_player().map(|player| {
            if player.is_playing() || player.is_seeking() {
                tx.wake_after(std::time::Duration::from_millis(33));
            }
            (player.state(), (player.time() * 30.) as u64)
        });
        if next == self.player_status {
            return false;
        }
        if matches!(next, Some((PlayerState::Failed(_), _))) {
            self.browser.expanded = false;
        }
        self.player_status = next;
        true
    }

    pub fn player_key(&mut self, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
        if self.account_open || self.browser.saving.is_some() {
            return false;
        }
        if self.browser.player_menu.is_some() {
            return false;
        }
        if event.key == rune::Key::Escape {
            if self.browser.expanded {
                self.browser.expanded = false;
            } else if let Some(video) = self.local_player.take() {
                if let Some(i) = self
                    .visible_files()
                    .iter()
                    .position(|f| f.path == video.path)
                {
                    tx.scroll_into_view(format!("file-{i}"));
                }
            } else if let Some(id) = self.browser.selected {
                if let Some(i) = self.browser.visible().position(|r| r.source.id == id) {
                    tx.scroll_into_view(format!("library-clip-{i}"));
                }
                self.browser.select(None);
            } else {
                return false;
            }
            return true;
        }
        let Some(player) = self.current_player() else {
            return false;
        };
        match &event.key {
            rune::Key::Text(t) if t == " " => toggle(player),
            rune::Key::Left => player.seek((player.time() - 5.).max(0.)),
            rune::Key::Right => player.seek(player.time() + 5.),
            _ => return false,
        }
        true
    }
}

impl Palette {
    pub(super) fn local_video(
        &self,
        s: &State,
        video: &crate::files::LocalPlayer,
        heading: El,
    ) -> El {
        let player = &video.player;
        let path = video.path.clone();
        let failed = matches!(player.state(), PlayerState::Failed(_));
        let expanded = s.browser.expanded && !failed;
        let mut view = col().grow(1.).min_h(0.).gap(8.);
        if !expanded {
            let open = self.button(
                "open-recording",
                "Open file",
                ButtonStyle::Secondary,
                move |s, tx| {
                    if tx.open_path(&path).is_err() {
                        s.error = "Unable to open recording".into();
                    } else if let Some(video) = &s.local_player {
                        video.player.pause();
                    }
                },
            );
            view = view.child(if self.viewport.0 < 560. {
                col().gap(4.).child(heading).child(open.self_start())
            } else {
                heading.child(flex()).child(open)
            });
        }
        if failed {
            return view.child(self.empty(
                "Playback unavailable",
                "Open the file in your video player instead.",
            ));
        }
        let playhead = player.clone();
        view.child(
            el().key("local-video")
                .grow(1.)
                .min_h(0.)
                .fill(Color::BLACK)
                .clip_rounded(6.)
                .video(player, SurfaceFit::Fit)
                .on_press(move |_: &mut State| toggle(&playhead)),
        )
        .child(self.transport(player, expanded, None))
        .pb(12.)
    }

    pub(super) fn player(&self, s: &State, entry: &Row, link: String, height: f32) -> El {
        let id = entry.source.id;
        let clip = &entry.source.clip;
        let image = clip.media_kind.as_deref() == Some("image");
        let playback = s.browser.playback.as_ref().filter(|p| p.id == id);
        let player = playback.and_then(|p| p.player.as_ref());
        let state = player.map(Player::state);
        let failed =
            playback.is_some_and(|p| p.failed) || matches!(state, Some(PlayerState::Failed(_)));
        let version = clip.source_version.clone().filter(|v| !v.is_empty());
        let can_play = !image && version.is_some() && !failed;
        let mut frame = if let Some(player) = player.filter(|_| !failed) {
            el().clip_rounded(6.)
                .radius(6.)
                .fill(Color::BLACK)
                .video(player, SurfaceFit::Fit)
        } else {
            self.poster(s, entry, true)
        };
        let playing = player.is_some_and(Player::is_playing);
        let loading = can_play
            && playback.is_some()
            && (player.is_none() || matches!(state, Some(PlayerState::Loading)));
        let label = if image {
            "View on Funkbild"
        } else if !can_play {
            "Watch in browser"
        } else if loading {
            "Cancel playback"
        } else if playing {
            "Pause"
        } else {
            "Play"
        };
        frame = frame
            .key("watch")
            .label(label)
            .help(label)
            .role(if can_play { "button" } else { "link" })
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                if !can_play {
                    if tx.open_url(&link).is_err() {
                        s.error = "Unable to open Funkbild".into();
                    }
                } else if loading {
                    s.browser.playback = None;
                    s.browser.expanded = false;
                } else if let Some(player) =
                    s.browser.playback.as_ref().and_then(|p| p.player.as_ref())
                {
                    toggle(player);
                } else if let Some(version) = &version {
                    s.play_clip(id, version.clone());
                }
            });
        if !playing || loading || failed {
            let overlay = if loading || !can_play {
                row()
                    .fill(Color::BLACK.alpha(0.78))
                    .radius(6.)
                    .px(12.)
                    .h(34.)
                    .center_y()
                    .child(txt(
                        if loading { "Loading…" } else { label },
                        13.,
                        600.,
                        Color::WHITE,
                    ))
            } else {
                row()
                    .size(48., 48.)
                    .radius(24.)
                    .center()
                    .fill(Color::BLACK.alpha(0.62))
                    .child(icon(&PLAY, 24.).color(Color::WHITE).a11y_hidden())
            };
            frame = frame.child(
                row()
                    .pin(Some(0.), Some(0.), Some(0.), Some(0.))
                    .center()
                    .child(overlay),
            );
        }
        let mut view = col().w_full().gap(4.).child(
            frame.w_full().aspect_ratio(16. / 9.).max_h(
                (height
                    - if playback.is_none() {
                        0.
                    } else if self.viewport.0 < 540. {
                        68.
                    } else {
                        36.
                    })
                .max(88.),
            ),
        );
        if failed {
            view = view.child(
                row()
                    .center_y()
                    .child(self.hint("Playback unavailable."))
                    .child(flex())
                    .child(
                        self.button("retry-play", "Retry", ButtonStyle::Quiet, move |s, _| {
                            if let Some(p) = &s.browser.playback {
                                s.play_quality(id, p.version.clone(), None);
                            }
                        }),
                    ),
            );
        } else if let Some(player) = player {
            let quality = (!clip.renditions.is_empty()).then(|| {
                playback
                    .and_then(|p| p.rendition.as_ref())
                    .map_or("Source", |r| r.name.as_str())
            });
            view = view.child(self.transport(player, s.browser.expanded, quality));
        }
        view
    }

    pub(super) fn player_menu(&self, s: &State) -> Option<El> {
        let player = s.current_player()?;
        let menu = s.browser.player_menu?;
        let (key, title) = match menu {
            PlayerMenu::Speed => ("speed", "Playback speed"),
            PlayerMenu::Quality => ("quality", "Video quality"),
        };
        let mut choices = Vec::new();
        match menu {
            PlayerMenu::Speed => {
                for rate in [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.] {
                    let label = format!("{rate}×");
                    let selected = player.rate() == rate;
                    choices.push(
                        self.action(format!("speed-{rate}"), &label, move |s, _| {
                            if let Some(player) = s.current_player() {
                                player.set_rate(rate);
                            }
                            s.browser.player_menu = None;
                        })
                        .a11y_selected(selected)
                        .child(txt(
                            label,
                            13.,
                            if selected { 700. } else { 500. },
                            if selected { self.fg } else { self.muted },
                        )),
                    );
                }
            }
            PlayerMenu::Quality => {
                let current = s.browser.playback.as_ref()?;
                let row = s.browser.visible().find(|r| r.source.id == current.id)?;
                for (i, tier) in std::iter::once(None)
                    .chain(row.source.clip.renditions.iter().map(Some))
                    .enumerate()
                {
                    let label = tier.map_or("Source", |r| r.name.as_str());
                    let selected = current.rendition.as_ref() == tier;
                    let tier = tier.cloned();
                    choices.push(
                        self.action(format!("quality-{i}"), label, move |s, _| {
                            s.browser.player_menu = None;
                            if let Some(p) = &s.browser.playback
                                && p.rendition != tier
                            {
                                s.play_quality(p.id, p.version.clone(), tier.clone());
                            }
                        })
                        .a11y_selected(selected)
                        .child(
                            txt(
                                label,
                                13.,
                                if selected { 700. } else { 500. },
                                if selected { self.fg } else { self.muted },
                            )
                            .truncate(),
                        ),
                    );
                }
            }
        }
        let height = (choices.len() as f32 * 32.).min(224.);
        Some(
            self.dialog("playback-menu", title)
                .anchored_fit(key, rune::Side::Top, rune::Align::End, 6.)
                .modal(true, |s: &mut State| s.browser.player_menu = None)
                .w(164.)
                .h(height + 38.)
                .padding(6.)
                .child(self.label(title).px(8.).h(26.))
                .child(super::primitives::scroll_list("playback-options").children(choices)),
        )
    }

    fn volume(&self, player: &Player) -> El {
        let level = if player.muted() { 0. } else { player.volume() };
        let adjust = |s: &mut State, value: f32| {
            if let Some(player) = s.current_player() {
                player.set_volume(value.clamp(0., 1.));
                player.set_muted(value <= 0.);
            }
        };
        el().key("volume")
            .label("Volume")
            .role("slider")
            .focusable(true)
            .range_value(level.into(), 0., 1.)
            .range_step(0.05)
            .a11y_value(format!("{:.0}%", level * 100.))
            .on_step(move |s, steps, _| adjust(s, level + steps as f32 * 0.05))
            .on_set_value(move |s, value, _| adjust(s, value as f32))
            .on_drag(move |s, d: &mut Drag, _| {
                if d.phase == Phase::Down {
                    d.data = level;
                }
                adjust(
                    s,
                    if d.cancelled() {
                        d.data
                    } else {
                        d.x / d.w.max(1.)
                    },
                );
            })
            .w(64.)
            .h(32.)
            .center_y()
            .child(
                el().w_full()
                    .h(4.)
                    .radius(2.)
                    .fill(self.strong)
                    .child(el().w_frac(level).h(4.).radius(2.).fill(self.fg)),
            )
    }

    fn transport(&self, player: &Player, expanded: bool, quality: Option<&str>) -> El {
        let (play, glyph) = if player.is_playing() {
            ("Pause", &PAUSE)
        } else {
            ("Play", &PLAY)
        };
        let (sound, speaker) = if player.muted() {
            ("Unmute", &SOUND_OFF)
        } else {
            ("Mute", &SOUND)
        };
        let (size, resize) = if expanded {
            ("Show details", &SHRINK)
        } else {
            ("Expand video", &EXPAND)
        };
        let length = player.duration().unwrap_or_default().max(0.);
        let at = player.time().clamp(0., length);
        let fraction = if length > 0. {
            (at / length) as f32
        } else {
            0.
        };
        let scrub = player.clone();
        let step = player.clone();
        let seek = player.clone();
        let bar = el()
            .key("seek")
            .role("slider")
            .label("Playback position")
            .focusable(true)
            .range_value(at, 0., length.max(0.001))
            .range_step(5.)
            .a11y_value(format!("{} of {}", clock(at), clock(length)))
            .on_step(move |_: &mut State, steps, _| {
                step.seek((at + steps as f64 * 5.).clamp(0., length))
            })
            .on_set_value(move |_: &mut State, value, _| seek.seek(value.clamp(0., length)))
            .on_drag(move |_: &mut State, d: &mut Drag, _| {
                if length <= 0. {
                    return;
                }
                let target = f64::from((d.x / d.w.max(1.)).clamp(0., 1.)) * length;
                match d.phase {
                    Phase::Down => {
                        d.data = at as f32;
                        scrub.seek_fast(target);
                    }
                    Phase::Move => scrub.seek_fast(target),
                    Phase::Up => scrub.seek(if d.cancelled() {
                        f64::from(d.data)
                    } else {
                        target
                    }),
                }
            })
            .h(32.)
            .grow(1.)
            .min_w(0.)
            .center_y()
            .child(
                el().h(4.)
                    .w_full()
                    .radius(2.)
                    .fill(self.strong)
                    .child(el().h(4.).w_frac(fraction).radius(2.).fill(self.fg)),
            );
        let playhead = player.clone();
        let audio = player.clone();
        let timeline = row()
            .gap(6.)
            .center_y()
            .child(self.icon_button("play-pause", play, glyph, move |_, _| toggle(&playhead)))
            .child(self.hint(clock(at)))
            .child(bar)
            .child(self.hint(clock(length)));
        let narrow = self.viewport.0 < 540.;
        let controls = row()
            .gap(4.)
            .center_y()
            .child(self.icon_button("mute", sound, speaker, move |_, _| {
                if audio.muted() && audio.volume() == 0. {
                    audio.set_volume(1.);
                }
                audio.set_muted(!audio.muted())
            }))
            .child(self.volume(player))
            .children(narrow.then(flex))
            .child(
                self.action("speed", "Playback speed", |s, _| {
                    s.browser.player_menu = Some(PlayerMenu::Speed)
                })
                .help("Playback speed")
                .px(6.)
                .child(self.label(format!("{}×", player.rate()))),
            )
            .children(quality.map(|name| {
                self.action("quality", "Video quality", |s, _| {
                    s.browser.player_menu = Some(PlayerMenu::Quality)
                })
                .help("Video quality")
                .px(6.)
                .max_w(104.)
                .child(self.label(name).truncate())
            }))
            .child(self.icon_button("expand-video", size, resize, move |s, _| {
                s.browser.expanded = !expanded
            }));
        if narrow {
            col().w_full().child(timeline).child(controls)
        } else {
            row()
                .w_full()
                .gap(6.)
                .child(timeline.grow(1.).min_w(0.))
                .child(controls)
        }
    }
}
