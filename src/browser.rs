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

#[derive(Default)]
pub struct Browser {
    pub rows: Option<Vec<Row>>,
    indices: Vec<usize>,
    pub query: TextEdit,
    applied: String,
    pub scope: Scope,
    pub page: usize,
    pub selected: Option<Uuid>,
    pub saving: Option<Uuid>,
    pub posters: BTreeMap<Uuid, (String, rune::Image)>,
}

impl Browser {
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
    pub fn clear_browser(&mut self) {
        self.browser = Browser::default();
        self.posters = None;
        self.download_target = None;
        self.download_mode = None;
        self.pending_saves.clear();
    }

    pub fn show_library_page(&mut self, page: usize) {
        self.browser.page = page;
        self.browser.selected = None;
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
        let Some(posters) = &mut self.posters else {
            return;
        };
        let mut wanted = Vec::new();
        if self.page == Page::Library && self.connected && self.lib.library.is_some() {
            for row in self.browser.visible() {
                if let Some(version) = &row.source.clip.thumb_version {
                    wanted.push((row.source.id, version.clone()));
                }
            }
        }
        self.browser
            .posters
            .retain(|id, (v, _)| wanted.iter().any(|(i, ver)| i == id && v == ver));
        if posters.wanted != wanted || posters.retry.is_some_and(|t| t <= Instant::now()) {
            posters.wanted = wanted;
            posters.retry = None;
            let missing = posters
                .wanted
                .iter()
                .filter(|(id, _)| !self.browser.posters.contains_key(id))
                .cloned()
                .collect();
            let _ = posters.tx.send(missing);
        }
    }
}

type Batch = Vec<(Uuid, String)>;
pub struct Posters {
    tx: Arc<mpsc::Sender<Batch>>,
    wanted: Batch,
    retry: Option<Instant>,
}

impl Posters {
    pub fn start(api: Api, app: rune::AppHandle<State>) -> Self {
        let (tx, rx) = mpsc::channel::<Batch>();
        let tx = Arc::new(tx);
        let session = Arc::downgrade(&tx);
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
                while let Some((id, version)) = batch.pop() {
                    if session.upgrade().is_none() {
                        return;
                    }
                    if let Some(next) = rx.try_iter().last() {
                        batch = next;
                        batch.reverse();
                        continue;
                    }
                    let result = api.poster(id, &version);
                    let active = session.clone();
                    match result {
                        Ok(data) => app.update(move |s, _| {
                            if active.upgrade().is_some()
                                && s.browser.matches(id, &version)
                                && let Some(cache) = &s.images
                            {
                                s.browser.posters.insert(id, (version, cache.load(data)));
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
            tx,
            wanted: Vec::new(),
            retry: None,
        }
    }
}
