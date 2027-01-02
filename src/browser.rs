//! Account-scoped Library view. Full listings stay in memory. Only the current
//! page holds decoded posters, independently of local recording previews.
use crate::{
    Page, State,
    api::{Api, RateLimited, SessionExpired},
    downloads::{CopyState, Row},
    files::PAGE_SIZE,
    worker::Command,
};
use rune::TextEdit;
use std::{
    collections::BTreeMap,
    sync::{Arc, mpsc},
    time::Instant,
};
use uuid::Uuid;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Local,
    Missing,
}

#[derive(Clone, Copy)]
pub enum PlayerMenu {
    Speed,
    Quality,
}

#[derive(Default)]
pub struct Browser {
    pub player_menu: Option<PlayerMenu>,
    pub rows: Option<Vec<Row>>,
    indices: Vec<usize>,
    pub query: TextEdit,
    applied: String,
    pub scope: Scope,
    pub page: usize,
    pub selected: Option<Uuid>,
    pub saving: Option<Uuid>,
    pub posters: BTreeMap<Uuid, (String, rune::Image)>,
    pub icons: BTreeMap<String, rune::Image>,
    pub placeholders: BTreeMap<String, Option<rune::Pixels>>,
    ready_artwork: usize,
    pub playback: Option<Playback>,
    pub expanded: bool,
}

pub struct Playback {
    pub id: Uuid,
    pub version: String,
    pub rendition: Option<crate::recent::Rendition>,
    pub player: Option<rune::Player>,
    pub failed: bool,
    active: Arc<()>,
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Some(player) = &self.player {
            player.pause();
        }
    }
}

impl Browser {
    // Icons replace glyphs after decode. Posters keep their backdrop until upload.
    pub fn poll_artwork(&mut self) -> bool {
        let ready = self
            .icons
            .values()
            .filter(|image| image.size().is_some())
            .count()
            + self
                .posters
                .values()
                .filter(|(_, image)| image.is_resident())
                .count();
        let changed = self.ready_artwork != ready;
        self.ready_artwork = ready;
        changed
    }

    fn track_placeholders(&mut self, visible: bool) {
        if !visible {
            self.placeholders.clear();
            return;
        }
        let hashes: Vec<_> = self
            .visible()
            .filter_map(|row| row.source.clip.thumb_blur_hash.clone())
            .filter(|hash| hash.len() <= 166 && hash.is_ascii())
            .collect();
        self.placeholders.retain(|hash, _| hashes.contains(hash));
        for hash in hashes {
            self.placeholders.entry(hash).or_insert_with_key(|hash| {
                blurhash::decode(hash, 24, 14, 1.)
                    .ok()
                    .map(|rgba| rune::Pixels::from_rgba(24, 14, rgba))
            });
        }
    }

    pub fn select(&mut self, id: Option<Uuid>) {
        if self.selected != id || id.is_none() {
            self.player_menu = None;
            self.playback = None;
            self.expanded = false;
        }
        self.selected = id;
    }

    pub fn filter(&mut self) {
        self.applied.clone_from(&self.query.text);
        let q = self.applied.trim().to_lowercase();
        self.indices.clear();
        let rows = self.rows.as_deref().unwrap_or_default();
        for (i, row) in rows.iter().enumerate() {
            let in_scope = match self.scope {
                Scope::All => true,
                Scope::Local => matches!(row.copy, CopyState::Here(_)),
                Scope::Missing => {
                    row.copy == CopyState::Missing && row.source.clip.original_size().is_some()
                }
            };
            if !in_scope {
                continue;
            }
            let clip = &row.source.clip;
            if q.is_empty()
                || clip.title.to_lowercase().contains(&q)
                || clip
                    .game_name()
                    .is_some_and(|g| g.to_lowercase().contains(&q))
            {
                self.indices.push(i);
            }
        }
        self.page = self.page.min(self.pages().saturating_sub(1));
        if let Some(selected) = self.selected {
            if let Some(at) = self
                .indices
                .iter()
                .position(|&i| rows[i].source.id == selected)
            {
                self.page = at / PAGE_SIZE;
            } else {
                self.selected = None;
            }
        }
        // An automatic download or deletion can remove the open menu's anchor.
        if let Some(id) = self.saving
            && !self
                .visible()
                .any(|r| r.source.id == id && r.has_download_menu())
        {
            self.saving = None;
        }
        if let Some(playback) = &self.playback
            && !self.visible().any(|r| {
                r.source.id == playback.id
                    && r.source.clip.status == crate::recent::Status::Ready
                    && r.source.clip.source_version.as_deref() == Some(&playback.version)
                    && playback
                        .rendition
                        .as_ref()
                        .is_none_or(|tier| r.source.clip.renditions.contains(tier))
            })
        {
            self.playback = None;
            self.player_menu = None;
            self.expanded = false;
        }
    }

    pub fn pages(&self) -> usize {
        self.indices.len().div_ceil(PAGE_SIZE)
    }

    pub fn visible(&self) -> impl Iterator<Item = &Row> {
        let rows = self.rows.as_deref().unwrap_or_default();
        self.indices
            .iter()
            .skip(self.page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .filter_map(|&i| rows.get(i))
    }

    pub fn matches(&self, id: Uuid, version: &str) -> bool {
        self.visible()
            .any(|r| r.source.id == id && r.source.clip.thumb_version.as_deref() == Some(version))
    }

    pub fn estimate(&self) -> Option<(usize, u64)> {
        Some(
            self.rows
                .as_ref()?
                .iter()
                .filter(|row| row.copy == CopyState::New)
                .filter_map(|row| row.source.clip.original_size())
                .fold((0, 0u64), |(n, total), size| {
                    (n + 1, total.saturating_add(size))
                }),
        )
    }
}

impl State {
    pub fn play_clip(&mut self, id: Uuid, version: String) {
        let tier = self
            .browser
            .visible()
            .find(|row| row.source.id == id)
            .and_then(|row| row.source.clip.playback_tier())
            .cloned();
        self.play_quality(id, version, tier);
    }

    pub fn play_quality(
        &mut self,
        id: Uuid,
        version: String,
        rendition: Option<crate::recent::Rendition>,
    ) {
        if !self.connected || self.lib.library.is_none() || self.page != Page::Library {
            return;
        }
        self.browser.select(Some(id));
        let resume = self
            .browser
            .playback
            .as_ref()
            .and_then(|p| p.player.as_ref())
            .map(|p| (p.time(), p.is_playing(), p.volume(), p.muted(), p.rate()));
        let (stream_version, name) = match &rendition {
            Some(tier) => (tier.version.clone(), Some(tier.name.clone())),
            None => (version.clone(), None),
        };
        let active = Arc::new(());
        let request = Arc::downgrade(&active);
        self.browser.playback = Some(Playback {
            id,
            version,
            rendition,
            player: None,
            failed: self.app.is_none() || self.posters.is_none(),
            active,
        });
        let (Some(app), Some(session)) = (self.app.clone(), &self.posters) else {
            return;
        };
        let api = session.api.clone();
        std::thread::spawn(move || {
            let result = api.playback(id, stream_version, name, request.clone());
            app.update(move |s, _| {
                let Some(playback) = &mut s.browser.playback else {
                    return;
                };
                if !request.ptr_eq(&Arc::downgrade(&playback.active)) {
                    return;
                }
                match result {
                    Ok(stream) => {
                        let player = rune::Player::stream(stream);
                        if let Some(wake) = &s.player_waker {
                            player.set_waker(wake.clone());
                        }
                        if let Some((at, playing, volume, muted, rate)) = resume {
                            player.set_volume(volume);
                            player.set_muted(muted);
                            player.set_rate(rate);
                            player.seek(at);
                            if playing {
                                player.play();
                            } else {
                                player.pause();
                            }
                        } else {
                            player.set_muted(false);
                            player.play();
                        }
                        playback.player = Some(player);
                    }
                    Err(error) if error.is::<SessionExpired>() => s.send(Command::Expired),
                    Err(_) => playback.failed = true,
                }
            });
        });
    }

    pub fn clear_browser(&mut self) {
        self.browser = Browser::default();
        self.posters = None;
        self.download_target = None;
        self.download_mode = None;
        self.pending_saves.clear();
    }

    pub fn show_library_page(&mut self, page: usize) {
        self.browser.page = page;
        self.browser.select(None);
        self.browser.saving = None;
        self.browser.filter();
        self.track_files();
        self.refresh_page();
    }

    pub fn follow_library_search(&mut self) -> bool {
        if self.page != Page::Library || self.browser.applied == self.browser.query.text {
            return false;
        }
        self.show_library_page(0);
        true
    }

    pub fn update_missing_copies(&mut self) {
        if let Some(rows) = self.browser.rows.as_mut() {
            rows.retain(|r| {
                !self
                    .metadata
                    .get(&r.source.id.to_string())
                    .is_some_and(|m| m.unavailable)
            });
            self.browser.filter();
            self.track_files();
        }
    }

    pub fn track_posters(&mut self) {
        let visible = self.page == Page::Library && self.connected && self.lib.library.is_some();
        self.browser.track_placeholders(visible);
        let Some(posters) = &mut self.posters else {
            return;
        };
        let mut wanted = Vec::new();
        if visible {
            for row in self.browser.visible() {
                if let Some(version) = &row.source.clip.thumb_version {
                    wanted.push(Artwork::Poster(row.source.id, version.clone()));
                }
                if let Some(path) = row.source.clip.game_ref.as_ref().and_then(|g| g.artwork()) {
                    let icon = Artwork::Icon(path.clone());
                    if !wanted.contains(&icon) {
                        wanted.push(icon);
                    }
                }
            }
        }
        self.browser
            .posters
            .retain(|id, (v, _)| wanted.contains(&Artwork::Poster(*id, v.clone())));
        self.browser
            .icons
            .retain(|url, _| wanted.contains(&Artwork::Icon(url.clone())));
        if posters.wanted != wanted || posters.retry.is_some_and(|t| t <= Instant::now()) {
            self.browser.ready_artwork = 0;
            posters.wanted = wanted;
            posters.retry = None;
            let missing = posters
                .wanted
                .iter()
                .filter(|asset| match asset {
                    Artwork::Poster(id, _) => !self.browser.posters.contains_key(id),
                    Artwork::Icon(url) => !self.browser.icons.contains_key(url),
                })
                .cloned()
                .collect();
            let _ = posters.tx.send(missing);
        }
    }
}

#[derive(Clone, PartialEq)]
enum Artwork {
    Poster(Uuid, String),
    Icon(String),
}

type Batch = Vec<Artwork>;
pub struct Posters {
    api: Api,
    tx: Arc<mpsc::Sender<Batch>>,
    wanted: Batch,
    retry: Option<Instant>,
}

impl Posters {
    pub fn start(api: Api, app: rune::AppHandle<State>) -> Self {
        let (tx, rx) = mpsc::channel::<Batch>();
        let tx = Arc::new(tx);
        let session = Arc::downgrade(&tx);
        let client = api.clone();
        std::thread::spawn(move || {
            let mut backoff = Instant::now();
            while let Ok(mut batch) = rx.recv() {
                while let Some(delay) = backoff.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(delay) {
                        Ok(next) => batch = next,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(mpsc::RecvTimeoutError::Timeout) => break,
                    }
                }
                batch.reverse();
                while let Some(asset) = batch.pop() {
                    if session.upgrade().is_none() {
                        return;
                    }
                    if let Some(next) = rx.try_iter().last() {
                        batch = next;
                        batch.reverse();
                        continue;
                    }
                    let (id, version) = match asset {
                        Artwork::Poster(id, version) => (id, version),
                        Artwork::Icon(url) => {
                            let active = session.clone();
                            if let Ok(bytes) = api.game_icon(&url) {
                                app.update(move |s, _| {
                                    if active.upgrade().is_some()
                                        && let Some(cache) = &s.images
                                        && s.posters.as_ref().is_some_and(|p| {
                                            p.wanted.contains(&Artwork::Icon(url.clone()))
                                        })
                                    {
                                        s.browser.icons.insert(
                                            url,
                                            cache.load_resized_with_limits(
                                                bytes,
                                                [36., 36.],
                                                2.,
                                                rune::SurfaceFit::Fit,
                                                rune::ImageLimits::default()
                                                    .with_max_source_side(2048),
                                            ),
                                        );
                                    }
                                });
                            }
                            continue;
                        }
                    };
                    let result = api.poster(id, &version);
                    let active = session.clone();
                    match result {
                        Ok(data) => app.update(move |s, _| {
                            if active.upgrade().is_some()
                                && s.browser.matches(id, &version)
                                && let Some(cache) = &s.images
                            {
                                let image = cache.load(data);
                                image.warm();
                                s.browser.posters.insert(id, (version, image));
                            }
                        }),
                        Err(e) if e.is::<SessionExpired>() => {
                            app.update(move |s, _| {
                                if active.upgrade().is_some() {
                                    s.send(Command::Expired)
                                }
                            });
                            return;
                        }
                        Err(e) if crate::api::transient(&e) => {
                            backoff = Instant::now()
                                + e.downcast_ref::<RateLimited>()
                                    .map_or(std::time::Duration::from_secs(30), |r| r.0);
                            app.update(move |s, _| {
                                if active.upgrade().is_some()
                                    && let Some(posters) = &mut s.posters
                                {
                                    posters.retry = Some(backoff);
                                }
                            });
                            break;
                        }
                        Err(_) => {}
                    }
                }
            }
        });
        Self {
            api: client,
            tx,
            wanted: Vec::new(),
            retry: None,
        }
    }
}
