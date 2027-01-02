use super::*;
use crate::activity::{Outcome, Tab};
use crate::scenes::{sample, sample_activity, sample_downloads, sample_files, sample_metadata};
use rune::{Env, Runtime};

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.);
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1. / 60.);
}

/// Scroll until the control is inside the page, above any transfer bar.
fn scroll_to(rt: &mut Runtime<State>, key: &str) {
    for _ in 0..40 {
        rt.frame(1. / 60.);
        let [_, top, _, height] = bounds(rt, "content");
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        if y < top + height - 20. {
            return;
        }
        rt.wheel(x, 200., -40.);
    }
    panic!("Could not scroll to {key}");
}

fn keyboard_activate(rt: &mut Runtime<State>, target: &str) {
    rt.frame(0.);
    let press = |rt: &mut Runtime<State>, key| {
        rt.key(rune::KeyEvent {
            key,
            mods: Default::default(),
        });
        rt.frame(1. / 60.);
    };
    let controls = rt.elements().iter().filter(|e| e.focusable).count();
    for _ in 0..=controls {
        press(rt, rune::Key::Tab);
        if rt
            .elements()
            .iter()
            .any(|e| e.key.as_deref() == Some(target) && e.focused && e.focus_visible && !e.exiting)
        {
            press(rt, rune::Key::Enter);
            return;
        }
    }
    panic!("Could not Tab to {target}");
}

fn labels(rt: &Runtime<State>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.text)
        .collect()
}

#[test]
fn download_countdown_stops_after_the_last_second() {
    let mut state = State::default();
    sample_downloads(&mut state);
    state.progress = Some(transfer::Progress {
        path: "highlight.mp4".into(),
        phase: transfer::Phase::Downloading(uuid::Uuid::nil()),
        done: 9_750_000,
        total: 10_000_000,
        rate: 1_000_000.,
    });
    let mut rt = Runtime::new(state, ui::view, (760., 500.), Env::default());
    rt.frame(0.);
    let active = labels(&rt);
    assert!(active.iter().any(|t| t == "1s left at 1.0 MB/s"));
    assert!(active.iter().any(|t| t == "98%"));
    rt.update(|s, _| s.progress.as_mut().unwrap().done = 10_000_000);
    rt.frame(1. / 60.);
    let complete = labels(&rt);
    assert!(complete.iter().any(|t| t == "100%"));
    assert!(
        !complete.iter().any(|t| t.contains(" left")),
        "{complete:?}"
    );
}

#[test]
fn catalog_selection_requests_resolution_before_changing_a_link() {
    let mut state = State::default();
    sample(&mut state);
    let (tx, rx) = std::sync::mpsc::channel();
    state.games.sender = Some(tx);
    let mut rt = Runtime::new(
        state,
        ui::view,
        FULL,
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    tap(&mut rt, "game-2");
    let path = rt.state.picker.clone().unwrap();
    let original = rt.state.lib.rules[&path].game.clone();
    rt.update(|s, _| {
        s.games.results.hits = serde_json::from_value(serde_json::json!([
            {"id":5512140,"name":"CONTROL Resonant"}
        ]))
        .unwrap();
    });
    // A row takes presses once it starts to fade in.
    for _ in 0..6 {
        rt.frame(1. / 60.);
    }
    tap(&mut rt, "result-0");
    assert!(matches!(
        rx.try_recv(),
        Ok((_, games::Request::Resolve(5512140)))
    ));
    assert!(rt.state.games.resolving);
    assert_eq!(rt.state.lib.rules[&path].game, original);
}

#[test]
fn appearance_changes_keep_page_and_sync_state() {
    let mut state = State::default();
    sample(&mut state);
    let mut rt = Runtime::new(
        state,
        ui::view,
        (760., 500.),
        Env {
            system_dark: false,
            scale: 1.,
        },
    );
    tap(&mut rt, "library");
    tap(&mut rt, "connection");
    for (key, scheme) in [
        ("theme-dark", ColorScheme::Dark),
        ("theme-light", ColorScheme::Light),
        ("theme-system", ColorScheme::System),
    ] {
        tap(&mut rt, key);
        assert_eq!(rt.state.appearance, scheme);
        assert!(rt.state.account_open && rt.state.page == Page::Library);
        assert!(rt.state.connected && rt.state.lib.running);
    }
}

#[test]
fn account_menu_names_the_user_and_opens_the_displayed_instance() {
    let mut state = State::default();
    scenes::sample_library(&mut state);
    state.user.display_name = Some("Alex Walker".into());
    state.url = TextEdit::new("other.example");
    let mut rt = Runtime::new(state, ui::view, MIN, Env::default());
    tap(&mut rt, "connection");
    let text = labels(&rt);
    for label in [
        "Alex Walker",
        "@player",
        "Open web app in browser",
        "funkbild.example",
    ] {
        assert!(text.iter().any(|t| t == label), "Missing {label}");
    }
    assert!(!text.iter().any(|t| t == "Uploads and Library"));
    assert!(rt.find("disconnect-library").is_none());
    for key in [
        "account",
        "open-server",
        "sync-toggle",
        "theme-dark",
        "disconnect",
    ] {
        let [x, y, w, h] = bounds(&rt, key);
        assert!(
            x >= 0. && y >= 0. && x + w <= MIN.0 && y + h <= MIN.1,
            "{key}"
        );
    }
    tap(&mut rt, "open-server");
    assert_eq!(rt.take_url_requests(), ["https://funkbild.example"]);
    assert!(!rt.state.account_open);
}

#[test]
fn storage_updates_keep_account_actions_in_place() {
    use recent::Storage;
    let mut state = State::default();
    sample(&mut state);
    state.user.display_name = Some("a".repeat(48));
    let mut rt = Runtime::new(
        state,
        ui::view,
        (760., 500.),
        Env {
            system_dark: false,
            scale: 1.,
        },
    );
    tap(&mut rt, "connection");
    assert!(!labels(&rt).iter().any(|t| t == "Uploads only"));
    for key in ["username", "storage", "quota"] {
        assert!(rt.find(key).is_some());
    }
    let position = rt.find("disconnect").unwrap();
    for storage in [
        Storage::Loading,
        Storage::Unavailable,
        Storage::Usage(api::StorageUsage {
            used_bytes: 987_654_321_000,
            quota_bytes: None,
        }),
    ] {
        rt.update(move |s, _| s.storage = storage);
        rt.frame(1. / 60.);
        assert!(rt.find("quota").is_none());
        assert_eq!(rt.find("disconnect"), Some(position));
    }
}

#[test]
fn reconnect_uses_the_displayed_server_from_the_window_and_tray() {
    for (size, compact) in [((760., 500.), false), (SMALL, true)] {
        let mut state = State::default();
        scenes::reconnect(&mut state);
        state.compact = compact;
        state.page = Page::Library;
        state.lib.instance = "https://a-long-server-name-for-funkbild.example.com".into();
        // A dismissed server edit must not redirect a one-click sign-in.
        state.url = TextEdit::new("https://different.example.org");
        let mut rt = Runtime::new(
            state,
            ui::view,
            size,
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.frame(0.);
        assert!(rt.find("error").is_none());
        assert!(rt.find("clip-0").is_none());
        assert!(rt.find("control").is_none());
        assert!(labels(&rt).iter().any(|t| t == "Sign in"));
        tap(&mut rt, "reconnect");
        assert!(rt.state.account_open && !rt.state.compact);
        assert_eq!(rt.state.url.text, rt.state.lib.instance);
        assert_eq!(rt.state.sign_in, Some(api::SignIn::Checking));
        assert!(rt.find("reconnect").is_none());
        assert!(rt.find("sign-in-status").is_some());
        tap(&mut rt, "cancel");
        assert!(rt.state.page == Page::Library && !rt.state.lib.running);
        assert!(rt.find("url").is_some());
        assert!(rt.state.can_reconnect());
    }
}

#[test]
fn cancelling_reconnection_preserves_the_archive() {
    let mut state = State::default();
    scenes::reconnect(&mut state);
    state.account_open = true;
    state.lib.library = Some(LibraryMode::KeepOriginals);
    state.lib.downloads = Some("/home/player/Videos/Funkbild".into());
    let mut rt = Runtime::new(
        state,
        ui::view,
        (760., 500.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    assert!(labels(&rt).iter().any(|t| t == "Sign in to resume"));
    assert!(rt.find("manage-downloads").is_none());
    assert!(rt.find("browse-downloads").is_none());
    assert!(rt.find("reconnect").is_none());
    assert!(rt.find("login-uploads").is_none());
    tap(&mut rt, "login");
    assert_eq!(rt.state.sign_in, Some(api::SignIn::Checking));
    tap(&mut rt, "cancel");
    assert!(rt.state.lib.downloads.is_some());
}

#[test]
fn clicks_around_the_text_focus_the_whole_field() {
    for (scene, key) in [("connect", "url"), ("game-search", "query")] {
        let mut state = State::default();
        let (_, setup) = scenes::SCENES
            .iter()
            .find(|(name, _)| *name == scene)
            .unwrap();
        setup(&mut state);
        let mut rt = Runtime::new(state, ui::view, (760., 500.), Env::default());
        rt.frame(0.);
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y - 15.);
        rt.pointer_up(x, y - 15.);
        rt.frame(1. / 60.);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some(key) && e.focused)
        );
    }
}

#[test]
fn first_run_asks_for_a_server_before_showing_anything_else() {
    let mut rt = Runtime::new(State::default(), ui::view, (760., 500.), Env::default());
    rt.frame(0.);
    assert!(labels(&rt).iter().any(|label| label == "Sign in"));
    for key in [
        "folders",
        "library",
        "connection",
        "choose",
        "bar",
        "login-uploads",
    ] {
        assert!(rt.find(key).is_none(), "{key}");
    }
    rt.update(|s, _| s.url = TextEdit::new("https://clips.example.org"));
    tap(&mut rt, "login");
    assert_eq!(rt.state.sign_in, Some(api::SignIn::Checking));
    assert!(rt.find("url").is_none() && rt.find("cancel").is_some());
    // The worker reports a failure this way. The address stays for a retry.
    rt.update(|s, _| {
        s.sign_in = None;
        s.account_open = true;
        s.login_error = Some("No Funkbild server answered at that address.".into());
    });
    rt.frame(1. / 60.);
    assert!(rt.find("login-error").is_some() && rt.find("login").is_some());
    assert_eq!(rt.state.url.text, "https://clips.example.org");
    rt.update(|s, _| {
        s.connected = true;
        s.account_open = false;
        s.lib.instance = "https://clips.example.org".into();
        s.lib.connect_library();
        s.browser.rows = Some(Vec::new());
    });
    rt.frame(1. / 60.);
    assert!(rt.find("url").is_none() && rt.find("choose").is_some());
    tap(&mut rt, "library");
    assert!(rt.find("connect-library").is_none());
    assert!(rt.find("library-folders").is_some());
}

#[test]
fn a_saved_account_skips_the_first_run_page() {
    let mut state = State::default();
    state.lib.instance = "https://clips.example.org".into();
    state.lib.signed_in = true;
    let mut rt = Runtime::new(state, ui::view, (760., 500.), Env::default());
    rt.frame(0.);
    assert!(rt.find("welcome").is_none() && rt.find("folders").is_some());
    assert!(labels(&rt).iter().any(|t| t == "Connecting"));
}

#[test]
fn first_launch_and_pending_restore_do_not_offer_another_sign_in() {
    let mut state = State::default();
    assert!(!state.can_reconnect());
    scenes::reconnect(&mut state);
    state.lib.signed_in = true;
    assert!(!state.can_reconnect());
}

#[test]
fn account_menu_preserves_the_page_and_pending_approval() {
    let mut state = State::default();
    scenes::reconnect(&mut state);
    let mut rt = Runtime::new(
        state,
        ui::view,
        FULL,
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    tap(&mut rt, "library");
    tap(&mut rt, "connection");
    assert!(rt.find("url").is_some());
    rt.state.url = TextEdit::new("https://clips.example.org");
    tap(&mut rt, "login");
    assert_eq!(rt.state.sign_in, Some(api::SignIn::Checking));
    assert!(rt.find("sign-in-status").is_some());
    assert!(rt.find("url").is_none());
    rt.update(|s, _| s.sign_in = Some(api::SignIn::Approving));
    assert!(rt.find("cancel").is_some());
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    rt.frame(1. / 60.);
    assert!(!rt.state.account_open);
    assert_eq!(rt.state.sign_in, Some(api::SignIn::Approving));
    assert!(rt.state.page == Page::Library);
    tap(&mut rt, "connection");
    tap(&mut rt, "cancel");
    assert!(rt.state.sign_in.is_none());
    assert!(rt.find("sign-in-status").is_none());
    assert!(rt.find("url").is_some());
    assert_eq!(rt.state.url.text, "https://clips.example.org");
    tap(&mut rt, "folders");
    assert!(!rt.state.account_open);
}
#[test]
fn folder_controls_preserve_choices_and_confirm_removal() {
    let mut s = State::default();
    sample(&mut s);
    let mut rt = Runtime::new(
        s,
        ui::view,
        (760., 500.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    tap(&mut rt, "pause-0");
    assert!(!rt.state.lib.has_active_folder());
    assert!(rt.state.lib.running);
    tap(&mut rt, "pause-0");
    assert!(rt.state.lib.has_active_folder());
    tap(&mut rt, "remove-0");
    tap(&mut rt, "keep");
    assert_eq!(rt.state.lib.roots.len(), 1);
    tap(&mut rt, "remove-0");
    tap(&mut rt, "confirm-remove");
    assert!(rt.state.lib.roots.is_empty());
    assert!(rt.state.folders.is_empty());
    assert!(rt.find("choose").is_some());
    assert_eq!(rt.state.recent.len(), 3);
}
#[test]
fn recent_clips_and_tray_show_server_dates_after_a_download() {
    for (compact, size) in [(false, (760., 500.)), (true, SMALL)] {
        let mut state = State::default();
        sample_files(&mut state);
        state.navigate(Page::Library);
        state.compact = compact;
        state.recent[0].synced = std::time::SystemTime::now();
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        let visible = labels(&rt);
        assert!(visible.iter().any(|t| t == "Published"));
        assert!(visible.iter().any(|t| t.ends_with(", 2022")));
        assert!(visible.iter().any(|t| t.ends_with(", 2021")));
        assert!(!visible.iter().any(|t| t.contains("Just now")));
        assert_eq!(visible.iter().any(|t| t == "Counter-Strike 2"), !compact);
        for element in rt.elements() {
            if element
                .text
                .as_deref()
                .is_some_and(|t| t.ends_with(", 2021") || t.ends_with(", 2022"))
            {
                assert!(!element.text_cut, "Clipped date {:?}", element.text);
            }
        }
    }
}

#[test]
fn missing_pairs_stay_out_of_recent_and_tray_while_local_copies_can_be_reuploaded() {
    let mut state = State::default();
    sample_metadata(&mut state, true);
    state.metadata.get_mut("0").unwrap().unavailable = true;
    assert_eq!(
        state
            .recent_rows(true)
            .map(|(_, r)| r.remote.id.as_str())
            .collect::<Vec<_>>(),
        ["1", "2", "3"]
    );
    assert_eq!(state.recent_rows(false).count(), 3);
    for meta in state.metadata.values_mut() {
        meta.unavailable = true;
    }
    assert_eq!(state.recent_rows(true).count(), 0);
    assert_eq!(state.recent_rows(false).count(), 0);
    let mut local = State::default();
    sample_files(&mut local);
    assert!(
        local
            .recent_rows(false)
            .any(|(_, row)| row.remote.id == "4")
    );
    assert!(!local.recent_rows(true).any(|(_, row)| row.remote.id == "4"));
}

#[test]
fn empty_folders_offers_recording_setup_and_library_actions_without_a_destination() {
    for size in [MIN, FULL] {
        let mut state = State::default();
        let (_, setup) = scenes::SCENES
            .iter()
            .find(|(name, _)| *name == "no-folders")
            .unwrap();
        setup(&mut state);
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        let [_, icon, _, h] = bounds(&rt, "intro-icon");
        assert!(icon + h <= bounds(&rt, "intro-title")[1]);
        assert!(rt.find("downloads-folder").is_none());
        for key in ["choose", "browse-library", "manage-downloads"] {
            let [x, y, w, h] = bounds(&rt, key);
            assert!(x >= 0. && x + w <= size.0 && y + h <= size.1, "{key}");
        }
        tap(&mut rt, "manage-downloads");
        assert!(rt.find("choose-downloads").is_some());
        assert!(rt.find("start-archive").is_none() && rt.find("save-folder").is_none());
        tap(&mut rt, "back-folders");
        tap(&mut rt, "browse-library");
        assert!(rt.state.page == Page::Library);
        assert!(rt.state.lib.downloads.is_none() && !rt.state.lib.running);
    }
}

#[test]
fn download_changes_require_confirmation_and_use_the_whole_library_estimate() {
    let mut state = State::default();
    scenes::sample_library(&mut state);
    state.browser.scope = browser::Scope::Local;
    state.browser.filter();
    state.navigate(Page::Downloads);
    let mut rt = Runtime::new(state, ui::view, FULL, Env::default());
    let dir = PathBuf::from("/home/player/Downloads/Funkbild");
    keyboard_activate(&mut rt, "keep-originals");
    assert!(rt.find("start-archive").is_none());
    rt.update(|s, _| s.download_target = Some(dir.clone()));
    rt.frame(0.);
    assert!(labels(&rt).iter().any(|label| label == "2.16 GB"));
    assert!(rt.find("start-archive").is_some() && rt.find("save-folder").is_none());
    tap(&mut rt, "cancel-downloads");
    assert!(rt.state.lib.downloads.is_none() && !rt.state.lib.archive());
    assert!(rt.state.download_mode.is_none() && rt.state.download_target.is_none());
    tap(&mut rt, "manage-downloads");
    rt.update(|s, _| {
        s.browser.rows = None;
        s.download_target = Some(dir.clone());
    });
    tap(&mut rt, "keep-originals");
    assert!(rt.find("start-archive").is_none());
    tap(&mut rt, "on-demand");
    tap(&mut rt, "save-folder");
    assert_eq!(rt.state.lib.downloads.as_ref(), Some(&dir));
    assert!(!rt.state.lib.archive());
}

#[test]
fn download_estimate_stays_with_confirmation_in_short_windows() {
    let (_, setup) = scenes::SCENES
        .iter()
        .find(|(name, _)| *name == "light-archive")
        .unwrap();
    for size in [MIN, (760., 500.), FULL] {
        let mut state = State::default();
        setup(&mut state);
        let target = state.download_target.clone();
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        scroll_to(&mut rt, "start-archive");
        let [_, y, _, h] = bounds(&rt, "download-size");
        let [_, top, _, height] = bounds(&rt, "start-archive");
        assert!(y >= bounds(&rt, "download-options")[1] && y + h <= top);
        assert!(top + height <= size.1);
        tap(&mut rt, "start-archive");
        assert!(rt.state.lib.archive() && !rt.state.lib.running);
        assert_eq!(rt.state.lib.downloads, target);
    }
}

#[test]
fn library_access_does_not_require_a_folder_or_start_downloads() {
    let mut state = State::default();
    sample(&mut state);
    state.lib.remove(&state.lib.roots.first().unwrap().clone());
    state.recent.clear();
    state.lib.connect_library();
    let mut rt = Runtime::new(state, ui::view, FULL, Env::default());
    tap(&mut rt, "browse-library");
    assert!(rt.find("login").is_none());
    assert!(rt.find("choose-downloads").is_none());
    assert_eq!(rt.state.lib.library, Some(LibraryMode::OnDemand));
    assert!(rt.state.lib.downloads.is_none() && !rt.state.lib.running);
    rt.update(|s, _| s.browser.rows = Some(vec![]));
    tap(&mut rt, "library-folders");
    tap(&mut rt, "manage-downloads");
    assert!(rt.find("start-archive").is_none());
    let dir = PathBuf::from("/home/player/Downloads/Funkbild");
    rt.update(|s, _| s.download_target = Some(dir.clone()));
    tap(&mut rt, "save-folder");
    assert!(!rt.state.lib.has_folders());
    assert_eq!(rt.state.lib.downloads.as_ref(), Some(&dir));
    tap(&mut rt, "manage-downloads");
    tap(&mut rt, "keep-originals");
    assert!(!rt.state.lib.archive());
    tap(&mut rt, "start-archive");
    assert!(rt.state.lib.archive() && !rt.state.lib.running);
    tap(&mut rt, "connection");
    tap(&mut rt, "sync-toggle");
    assert!(rt.state.lib.running);
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    tap(&mut rt, "browse-downloads");
    tap(&mut rt, "open-folder");
    assert_eq!(rt.take_path_requests()[0].path, dir);
    tap(&mut rt, "back-folders");
    tap(&mut rt, "manage-downloads");
    tap(&mut rt, "on-demand");
    assert!(rt.state.lib.archive());
    tap(&mut rt, "stop-archive");
    assert_eq!(rt.state.lib.library, Some(LibraryMode::OnDemand));
    assert!(!rt.state.lib.running);
    assert_eq!(rt.state.lib.downloads.as_ref(), Some(&dir));
}

#[test]
fn library_search_pagination_and_deletion_follow_clip_ids() {
    let mut state = State::default();
    scenes::sample_library(&mut state);
    let sample = state.browser.rows.as_ref().unwrap()[0].clone();
    let rows = state.browser.rows.as_mut().unwrap();
    while rows.len() <= files::PAGE_SIZE {
        rows.push(downloads::Row {
            source: api::LibraryClip {
                id: uuid::Uuid::new_v4(),
                ..(*sample.source).clone()
            }
            .into(),
            copy: downloads::CopyState::New,
        });
    }
    state.browser.filter();
    let mut rt = Runtime::new(state, ui::view, FULL, Env::default());
    assert_eq!(rt.state.browser.visible().count(), files::PAGE_SIZE);
    tap(&mut rt, "next");
    assert_eq!(rt.state.browser.visible().count(), 1);
    let last = rt
        .state
        .browser
        .visible()
        .next()
        .unwrap()
        .source
        .id
        .to_string();
    tap(&mut rt, "library-clip-0");
    assert_eq!(
        rt.state.browser.playback.as_ref().unwrap().id.to_string(),
        last
    );
    assert!(rt.take_url_requests().is_empty());
    tap(&mut rt, "download-clip");
    assert!(rt.find("download-panel").is_some());
    rt.update(move |s, _| {
        s.metadata.insert(
            last,
            recent::Metadata {
                unavailable: true,
                clip: None,
            },
        );
        s.update_missing_copies();
    });
    rt.frame(0.);
    assert!(rt.state.browser.saving.is_none());
    assert!(rt.state.browser.playback.is_none());
    assert_eq!(rt.state.browser.page, 0);
    assert!(rt.find("next").is_none());
    rt.update(|s, _| {
        s.browser.query = TextEdit::new("APex");
        assert!(s.follow_library_search());
    });
    rt.frame(0.);
    assert_eq!(rt.state.browser.visible().count(), 1);
    tap(&mut rt, "library-clip-0");
    tap(&mut rt, "open-original");
    assert!(
        rt.take_path_requests()[0]
            .path
            .ends_with("Last squad standing.mp4")
    );
    tap(&mut rt, "back-library");
    assert_eq!(rt.state.browser.query.text, "APex");
    tap(&mut rt, "library-missing");
    assert!(rt.find("restore").is_none());
    rt.update(|s, _| {
        s.browser.query = TextEdit::new("");
        assert!(s.follow_library_search());
    });
    rt.frame(0.);
    tap(&mut rt, "library-clip-0");
    assert!(rt.find("restore").is_some());
}

#[test]
fn watching_editing_and_saving_are_independent_while_paused() {
    let mut state = State::default();
    sample_downloads(&mut state);
    state.lib.running = false;
    state.lib.library = Some(LibraryMode::OnDemand);
    let mut rt = Runtime::new(state, ui::view, (950., 860.), Env::default());
    tap(&mut rt, "library");
    let id = uuid::Uuid::from_u128(1);
    tap(&mut rt, "library-clip-0");
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(rt.state.browser.playback.as_ref().unwrap().id, id);
    // A runtime without a network session offers the explicit web fallback.
    tap(&mut rt, "watch");
    tap(&mut rt, "edit-clip");
    let urls = rt.take_url_requests();
    assert!(urls[0].ends_with(&format!("/games/uncategorised/clips/{id}")));
    assert!(urls[1].ends_with(&format!("/library/clips/{id}")));
    assert!(rt.state.pending_saves.is_empty());
    tap(&mut rt, "download-clip");
    assert!(rt.find("save-original").is_some());
    tap(&mut rt, "save-cut");
    assert!(matches!(
        rt.state.pending_saves.get(&id.to_string()),
        Some(api::Media::Cut(_))
    ));
    assert!(rt.find("save-original").is_none());
    tap(&mut rt, "back-library");
    assert!(rt.state.browser.playback.is_none());
    tap(&mut rt, "library-missing");
    tap(&mut rt, "library-clip-0");
    assert_eq!(rt.state.browser.visible().count(), 1);
    tap(&mut rt, "restore");
    assert!(
        rt.state
            .pending_saves
            .contains_key(&uuid::Uuid::from_u128(3).to_string())
    );
    assert!(rt.find("restore").is_none());
    assert!(!rt.state.lib.running && !rt.state.lib.archive());
    tap(&mut rt, "back-library");
    tap(&mut rt, "library-local");
    tap(&mut rt, "library-clip-0");
    assert!(rt.find("open-original").is_some() && rt.find("save-original").is_none());
}

#[test]
fn closing_tray_controls_only_dismisses_the_shared_window() {
    for escape in [false, true] {
        let mut app = App::new(AppSpec::new("Sync", FULL, State::default, ui::view)).keep_running();
        let popup = app.shared_window(State::popup_spec());
        let mut rt = app.headless_runtime(FULL, Env::default());
        scenes::sample_library(&mut rt.state);
        rt.state.popup = Some(popup);
        rt.frame(0.);
        rt.with_window("controls", |tray| {
            tray.frame(0.);
            if escape {
                tray.key(rune::KeyEvent {
                    key: rune::Key::Escape,
                    mods: Default::default(),
                });
                tray.frame(1. / 60.);
            } else {
                tap(tray, "dismiss");
            }
        })
        .unwrap();
        assert!(rt.shared_window_keys().is_empty());
        assert!(rt.state.popup.is_none());
        assert!(!rt.window_closed() && rt.state.page == Page::Library);
    }
}

#[test]
fn tray_with_library_alone_only_shows_progress_during_a_transfer() {
    let mut state = State::default();
    scenes::sample_library(&mut state);
    state.lib.remove(&state.lib.roots.first().unwrap().clone());
    state.compact = true;
    let mut rt = Runtime::new(state, ui::view, SMALL, Env::default());
    rt.frame(0.);
    assert!(rt.find("bar").is_none());
    rt.update(|s, _| {
        s.progress = Some(transfer::Progress {
            path: "highlight.mp4".into(),
            phase: transfer::Phase::Downloading(uuid::Uuid::nil()),
            done: 50,
            total: 100,
            rate: 10.,
        })
    });
    rt.frame(0.);
    assert!(rt.find("download").is_some() && rt.find("control").is_none());
    rt.update(|s, _| s.progress = None);
    rt.frame(0.);
    assert!(rt.find("bar").is_none());
}

#[test]
fn tray_approval_can_be_cancelled_without_toggling_sync() {
    for (connected, running) in [(false, false), (true, false), (true, true)] {
        let mut state = State::default();
        if connected {
            sample(&mut state);
            state.lib.running = running;
        }
        state.compact = true;
        state.sign_in = Some(api::SignIn::Approving);
        let mut rt = Runtime::new(state, ui::view, SMALL, Env::default());
        rt.frame(0.);
        assert!(rt.find("control").is_none());
        let text = labels(&rt);
        assert_eq!(
            text.iter()
                .filter(|t| *t == api::SignIn::Approving.label())
                .count(),
            1
        );
        assert!(!text.iter().any(|t| t == "Sign in to see recent clips"));
        keyboard_activate(&mut rt, "cancel-access");
        assert!(rt.state.sign_in.is_none() && rt.state.compact);
        assert_eq!(rt.state.lib.running, running);
        assert_eq!(rt.state.connected, connected);
        assert!(rt.find("control").is_some());
        if !connected {
            assert!(labels(&rt).iter().any(|t| t == "Sign in"));
        }
    }
}

#[test]
fn tray_keeps_the_full_window_button_usable_during_downloads_and_errors() {
    let mut state = State::default();
    let (_, setup) = scenes::SCENES
        .iter()
        .find(|(name, _)| *name == "downloading-tray")
        .unwrap();
    setup(&mut state);
    let mut rt = Runtime::new(state, ui::view, SMALL, Env::default());
    rt.frame(0.);
    assert!(rt.find("download").is_some() && rt.find("error").is_some());
    let elements = rt.elements();
    let [_, history_top, _, height] = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("history"))
        .unwrap()
        .rect;
    let [_, y, _, h] = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("full"))
        .unwrap()
        .rect;
    let [_, notice, _, _] = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("error"))
        .unwrap()
        .rect;
    // All three clips stay readable between the header and the notice.
    assert!(y + h <= history_top && height >= 3. * 61.);
    assert!(history_top + height <= notice);
    tap(&mut rt, "full");
    assert!(!rt.state.compact);
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn keyboard_recovery_works_while_paused_without_opening_a_link() {
    for action in ["restore", "reupload-4"] {
        let mut state = State::default();
        if action == "restore" {
            sample_downloads(&mut state);
            state.browser.scope = browser::Scope::Missing;
            state.browser.filter();
        } else {
            sample_files(&mut state);
        }
        state.navigate(Page::Library);
        state.lib.running = false;
        let mut rt = Runtime::new(state, ui::view, (950., 860.), Env::default());
        if action == "restore" {
            keyboard_activate(&mut rt, "library-clip-0");
        }
        keyboard_activate(&mut rt, action);
        assert!(rt.take_url_requests().is_empty());
        assert!(rt.take_path_requests().is_empty());
        assert!(!rt.state.lib.running);
        assert_eq!(
            rt.state
                .pending_saves
                .contains_key(&uuid::Uuid::from_u128(3).to_string()),
            action == "restore"
        );
        assert_eq!(rt.state.reuploads.contains("4"), action == "reupload-4");
    }
}

#[test]
fn long_folder_titles_leave_room_for_the_pager_and_open_folder() {
    for width in [760., 950., 1440.] {
        let mut state = State::default();
        sample_files(&mut state);
        let path = state.folder.take().unwrap();
        let folder = path.with_file_name("Competitive season highlights ".repeat(6));
        let files = state.files.remove(&path).unwrap();
        state.files.insert(folder.clone(), files);
        state.folder = Some(folder.clone());
        let mut rt = Runtime::new(state, ui::view, (width, 500.), Env::default());
        rt.frame(0.);
        let elements = rt.elements();
        let bounds = |key| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        let [x, _, w, _] = bounds("open-folder");
        let [page_x, _, page_w, _] = bounds("next");
        let [left, _, content_w, _] = bounds("content");
        assert!(
            page_x + page_w < x && x + w <= left + content_w - 24.,
            "width {width}"
        );
        assert!(
            elements
                .iter()
                .any(|e| e.text.as_deref() == Some("Open folder") && !e.text_cut)
        );
        keyboard_activate(&mut rt, "open-folder");
        assert_eq!(rt.take_path_requests()[0].path, folder);
        tap(&mut rt, "open-folder");
        assert_eq!(rt.take_path_requests()[0].path, folder);
    }
}

#[test]
fn browse_recordings_open_local_and_remote_and_page_without_enabling_sync() {
    let mut state = State::default();
    sample_files(&mut state);
    let folder = state.folder.clone().unwrap();
    state.lib.running = false;
    state.lib.toggle(folder.clone());
    let mut rt = Runtime::new(
        state,
        ui::view,
        (760., 500.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    tap(&mut rt, "back-folders");
    assert!(rt.state.folder.is_none());
    tap(&mut rt, "browse-2");
    assert_eq!(rt.state.folder.as_ref(), Some(&folder));
    assert_eq!(rt.state.visible_files().len(), files::PAGE_SIZE);
    let info = labels(&rt);
    assert!(rt.find("upload-2").is_some() && rt.find("upload-0").is_none());
    assert!(info.iter().any(|t| t == "No longer on Funkbild"));
    tap(&mut rt, "file-0");
    assert!(rt.take_path_requests().is_empty());
    assert_eq!(
        rt.state.local_player.as_ref().unwrap().path,
        rt.state.visible_files()[0].path
    );
    tap(&mut rt, "open-recording");
    tap(&mut rt, "ancestor-0");
    assert!(rt.state.local_player.is_none());
    assert_eq!(
        rt.take_path_requests()[0].path,
        rt.state.visible_files()[0].path
    );
    assert!(rt.take_url_requests().is_empty());
    tap(&mut rt, "remote-0");
    assert_eq!(
        rt.take_url_requests(),
        ["https://funkbild.example/games/uncategorised/clips/0"]
    );
    assert!(rt.take_path_requests().is_empty());
    tap(&mut rt, "open-folder");
    assert_eq!(rt.take_path_requests()[0].path, folder);
    assert!(rt.find("remote-1").is_none());
    assert!(rt.find("reupload-0").is_none());
    assert!(rt.find("remote-2").is_none());
    assert!(rt.find("reupload-2").is_none());
    tap(&mut rt, "next");
    assert_eq!(rt.state.visible_files().len(), 16);
    assert!(rt.find("next").is_none());
    tap(&mut rt, "prev");
    assert_eq!(rt.state.file_page, 0);
    tap(&mut rt, "reupload-1");
    assert!(rt.state.reuploads.contains("4"));
    assert!(rt.find("reupload-1").is_none());
    assert!(!rt.state.lib.running && !rt.state.lib.active(&folder));
    tap(&mut rt, "library");
    assert!(rt.state.folder.is_none());
    assert!(rt.find("reupload-4").is_none());
}

#[test]
fn recent_reupload_requires_a_matching_file_and_a_connection() {
    let mut state = State::default();
    sample_files(&mut state);
    let folder = state.folder.clone().unwrap();
    state.navigate(Page::Library);
    let mut rt = Runtime::new(
        state,
        ui::view,
        FULL,
        Env {
            system_dark: false,
            scale: 1.,
        },
    );
    rt.frame(0.);
    assert!(rt.find("reupload-4").is_some());
    rt.update(|s, _| s.connected = false);
    rt.frame(0.);
    assert!(rt.find("reupload-4").is_none());
    rt.update(move |s, _| {
        s.connected = true;
        s.files.get_mut(&folder).unwrap()[1].remote = None;
    });
    rt.frame(0.);
    assert!(rt.find("reupload-4").is_none());
}

#[test]
fn folders_and_tray_share_state() {
    let mut s = State::default();
    sample(&mut s);
    let mut rt = Runtime::new(
        s,
        ui::view,
        FULL,
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    tap(&mut rt, "toggle-1");
    assert!(!rt.state.lib.rules[&rt.state.lib.roots.first().unwrap().join("Apex Legends")].enabled);
    tap(&mut rt, "game-2");
    assert!(rt.state.picker.is_some());
    tap(&mut rt, "unlink");
    assert!(
        rt.state.lib.rules[&rt.state.lib.roots.first().unwrap().join("Counter-Strike 2")]
            .game
            .is_none()
    );
    rt.update(|s, _| s.show_popup(None));
    rt.frame(1. / 60.);
    assert!(rt.state.compact);
    assert!(rt.find("dismiss").is_some());
    tap(&mut rt, "control");
    assert!(!rt.state.lib.running);
    tap(&mut rt, "full");
    assert!(!rt.state.compact);
    tap(&mut rt, "library");
    assert!(rt.find("clip-0").is_some());
    tap(&mut rt, "connection");
    assert!(rt.find("disconnect").is_some());
    assert!(rt.find("open-server").is_some());
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    rt.frame(1. / 60.);
    assert!(!rt.state.account_open);
    assert!(rt.find("clip-0").is_some());
}

#[test]
fn paused_folders_problems_and_queued_restores_stay_visible() {
    let mut state = State::default();
    sample_downloads(&mut state);
    let mut rt = Runtime::new(state, ui::view, (760., 500.), Env::default());
    tap(&mut rt, "library");
    tap(&mut rt, "library-missing");
    tap(&mut rt, "library-clip-0");
    scroll_to(&mut rt, "restore");
    tap(&mut rt, "restore");
    assert!(rt.find("restore").is_none());
    assert!(labels(&rt).iter().any(|label| label == "Queued"));
    tap(&mut rt, "folders");
    assert!(!labels(&rt).iter().any(|t| t == "Paused"));
    tap(&mut rt, "pause-0");
    assert!(labels(&rt).iter().any(|t| t == "Paused"));
    scroll_to(&mut rt, "game-2");
    tap(&mut rt, "game-2");
    tap(&mut rt, "back");
    assert!(rt.state.picker.is_none() && rt.find("pause-0").is_some());
    rt.update(|s, _| {
        s.error = "Sync stopped.".into();
        s.compact = true;
    });
    rt.frame(1. / 60.);
    assert!(rt.find("error").is_some());
    assert!(labels(&rt).iter().any(|t| t == "Sync stopped."));
}

#[test]
fn welcome_stays_centered_and_inside_small_windows() {
    for (width, height) in [MIN, (380., 420.), (500., 480.), (627., 687.), (760., 500.)] {
        let mut rt = Runtime::new(State::default(), ui::view, (width, height), Env::default());
        rt.frame(0.);
        let elements = rt.elements();
        let rect = |key| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("Missing {key} at {width}x{height}"))
                .rect
        };
        let [bar_x, bar_y, bar_w, bar_h] = rect("toolbar");
        let [x, y, w, h] = rect("welcome");
        let left = x;
        let right = width - (x + w);
        assert!(bar_x >= 0. && bar_x + bar_w <= width + 0.5);
        assert!(
            left >= 15. && right >= 15. && (left - right).abs() <= 1.5,
            "Off-center welcome at {width}x{height}: rect={:?}",
            [x, y, w, h]
        );
        assert!(
            y >= bar_y + bar_h - 0.5,
            "Welcome overlaps header at {width}x{height}: card y={y}, header bottom={}",
            bar_y + bar_h
        );
        assert!(
            y + h <= height + 0.5,
            "Welcome overflows bottom at {width}x{height}: bottom={}",
            y + h
        );
    }
}

fn bounds(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("Missing {key}"))
        .rect
}

#[test]
fn idle_sync_lives_in_the_account_menu_at_every_window_size() {
    for size in [MIN, (740., 500.), (1600., 820.)] {
        let mut state = State::default();
        sample(&mut state);
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        assert_eq!(bounds(&rt, "toolbar")[2], size.0);
        let [profile, _, pw, _] = bounds(&rt, "connection");
        assert!(profile + pw >= size.0 - 32.);
        let [_, y, _, height] = bounds(&rt, "content");
        assert!((y + height - size.1).abs() <= 1.);
        assert!(rt.find("bar").is_none() && rt.find("sync-toggle").is_none());
        tap(&mut rt, "connection");
        tap(&mut rt, "sync-toggle");
        assert!(!rt.state.lib.running);
        assert!(rt.state.account_open && rt.find("bar").is_none());
        keyboard_activate(&mut rt, "sync-toggle");
        assert!(rt.state.lib.running);
    }
}

#[test]
fn transfer_bar_disappears_after_uploads_and_downloads() {
    for (scene, transfer) in [("upload", "upload"), ("downloading", "download")] {
        let mut state = State::default();
        let (_, setup) = scenes::SCENES
            .iter()
            .find(|(name, _)| *name == scene)
            .unwrap();
        setup(&mut state);
        let mut rt = Runtime::new(state, ui::view, FULL, Env::default());
        rt.frame(0.);
        assert!(rt.find("bar").is_some() && rt.find(transfer).is_some());
        assert!(rt.find("control").is_none());
        rt.update(|s, _| s.progress = None);
        rt.frame(1. / 60.);
        assert!(rt.find("bar").is_none());
    }
}

#[test]
fn library_grid_opens_a_full_width_player_and_returns_to_the_same_page() {
    for size in [
        MIN,
        (680., 500.),
        (760., 500.),
        (1136., 748.),
        (1600., 820.),
    ] {
        let mut state = State::default();
        scenes::sample_library(&mut state);
        // A shared clip also needs room for Copy link.
        let first = &mut state.browser.rows.as_mut().unwrap()[0];
        std::sync::Arc::make_mut(&mut first.source).clip.privacy = recent::Privacy::Unlisted;
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        let [x, top, w, h] = bounds(&rt, "library-search");
        let [left, y, width, tall] = bounds(&rt, "library-clip-0");
        let [next, y2, _, _] = bounds(&rt, "library-clip-1");
        assert!(top + h <= y && x + w <= size.0 && left >= 0.);
        assert!(rt.find("watch").is_none());
        if size == MIN {
            assert!(y2 >= y + tall);
        } else {
            assert!(next >= left + width && (y2 - y).abs() <= 1.);
        }
        tap(&mut rt, "library-clip-0");
        assert!(rt.find("library-clip-0").is_none());
        let [px, _, pw, _] = bounds(&rt, "watch");
        assert!((px - left).abs() <= 1. && pw >= width - 1.);
        let [dx, dy, dw, dh] = bounds(&rt, "download-clip");
        let [copy, _, cw, _] = bounds(&rt, "library-copy");
        assert!(copy + cw < dx, "{size:?}");
        let [_, cy, _, ch] = bounds(&rt, "content");
        assert!((dx + dw - px - pw).abs() <= 1., "{size:?}");
        assert!(dy + dh <= cy + ch + 1., "{size:?}");
        tap(&mut rt, "back-library");
        assert!(rt.find("library-clip-0").is_some() && rt.state.browser.playback.is_none());
    }
}

#[test]
fn empty_clip_views_show_the_icon_above_the_title() {
    for (scene, size) in [
        ("no-clips", FULL),
        ("no-clips", MIN),
        ("empty-library", MIN),
        ("no-clips-tray", SMALL),
    ] {
        let mut state = State::default();
        let (_, setup) = scenes::SCENES
            .iter()
            .find(|(name, _)| *name == scene)
            .unwrap();
        setup(&mut state);
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        let [x, y, w, h] = bounds(&rt, "intro-icon");
        let [_, title, _, _] = bounds(&rt, "intro-title");
        assert!(
            w > 0. && h > 0. && (x + w / 2. - size.0 / 2.).abs() <= 1.,
            "{scene}"
        );
        assert!(y >= ui::HEADER && y + h < title, "{scene}");
    }
}

#[test]
fn library_opens_without_another_sign_in() {
    for size in [MIN, (620., 440.), (760., 500.), FULL, (1440., 820.)] {
        let mut state = State::default();
        scenes::sample_library(&mut state);
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        assert!(rt.find("library-clip-0").is_some());
        assert!(!labels(&rt).iter().any(|t| t == "Sign in"));
    }
}

#[test]
fn activity_waits_for_history_before_showing_filters() {
    let mut state = State::default();
    sample(&mut state);
    state.page = Page::Activity;
    let mut rt = Runtime::new(state, ui::view, MIN, Env::default());
    rt.frame(0.);
    assert!(labels(&rt).iter().any(|t| t == "No transfers yet"));
    assert!(rt.find("activity-search").is_none() && rt.find("tab-failed").is_none());
    let mut history = State::default();
    sample_activity(&mut history);
    rt.update(|s, _| s.activity = history.activity);
    tap(&mut rt, "tab-failed");
    assert!(rt.find("activity-search").is_some());
}

#[test]
fn narrow_windows_keep_controls_in_bounds_and_non_overlapping() {
    for (width, height) in [MIN, (500., 480.), (627., 687.)] {
        // Folders view: header, heading actions, and stacked/compact folder controls.
        let mut state = State::default();
        sample(&mut state);
        let mut rt = Runtime::new(state, ui::view, (width, height), Env::default());
        rt.frame(0.);
        let [cx, _, cw, _] = bounds(&rt, "connection");
        let [rx, _, rw, _] = bounds(&rt, "activity-page");
        assert!(
            rx + rw <= cx + 0.5 && cx + cw <= width + 0.5,
            "Header overflow at {width}x{height}: activity={:?}, connection={:?}",
            [rx, rw],
            [cx, cw]
        );
        let [px, _, pw, _] = bounds(&rt, "pause-0");
        let [rmx, _, rmw, _] = bounds(&rt, "remove-0");
        assert!(
            px + pw <= rmx + 0.5 && rmx + rmw <= width + 0.5,
            "Folder heading overflow at {width}x{height}"
        );
        let [bx, by, bw, bh] = bounds(&rt, "browse-2");
        let [gx, gy, gw, _] = bounds(&rt, "game-2");
        let [tx, _, tw, _] = bounds(&rt, "toggle-2");
        assert!(
            bx + bw <= tx + 0.5 && gx + gw <= tx + 0.5 && tx + tw <= width + 0.5,
            "Folder row overflow at {width}x{height}"
        );
        if width < 500. {
            assert!(
                gy >= by + bh - 0.5,
                "Stacked game row overlaps folder row at {width}x{height}"
            );
        } else {
            assert!(
                bx + bw <= gx + 0.5,
                "Folder overlaps game column at {width}x{height}"
            );
        }
        scroll_to(&mut rt, "toggle-1");
        tap(&mut rt, "toggle-1");
        assert!(
            !rt.state.lib.rules[&rt.state.lib.roots.first().unwrap().join("Apex Legends")].enabled,
            "Toggle failed at {width}x{height}"
        );

        // Recordings view: title, action slot, and header stay inside bounds.
        let mut files_state = State::default();
        sample_files(&mut files_state);
        let mut rt = Runtime::new(files_state, ui::view, (width, height), Env::default());
        rt.frame(0.);
        let [fx, fy, fw, fh] = bounds(&rt, "file-0");
        let [remx, remy, remw, _] = bounds(&rt, "remote-0");
        assert!(
            fw >= 200.
                && fx + fw <= width
                && remx >= 0.
                && remx + remw <= width
                && remy >= fy + fh - 1.,
            "Recording card at {width}"
        );
        let [ox, _, ow, _] = bounds(&rt, "open-folder");
        let [nx, _, nw, _] = bounds(&rt, "next");
        assert!(
            nx + nw <= ox + 0.5 && ox + ow <= width + 0.5,
            "Recordings header overflow at {width}x{height}"
        );

        // Activity: names stay readable next to the row's actions.
        let mut activity_state = State::default();
        sample_activity(&mut activity_state);
        let mut rt = Runtime::new(activity_state, ui::view, (width, height), Env::default());
        rt.frame(0.);
        let [navx, _, navw, _] = bounds(&rt, "activity-page");
        let [accx, _, accw, _] = bounds(&rt, "connection");
        assert!(
            navx + navw <= accx + 0.5 && accx + accw <= width + 0.5,
            "Header overflow on Activity at {width}x{height}"
        );
        rt.update(|s, _| s.navigate(Page::Folders));
        rt.frame(1. / 60.);
        let [navx, _, navw, _] = bounds(&rt, "activity-page");
        let [accx, _, accw, _] = bounds(&rt, "connection");
        assert!(
            navx + navw <= accx + 0.5 && accw >= 70. && accx + accw <= width + 0.5,
            "Failures crowd the header at {width}x{height}: {accw}"
        );
        assert_eq!(rt.find("review").is_some(), width < 600.);
        assert_eq!(labels(&rt).iter().any(|t| t == "2 failed"), width >= 600.);
        rt.update(|s, _| s.navigate(Page::Activity));
        rt.frame(1. / 60.);
        assert!(rt.find("review").is_none());
        assert!(!labels(&rt).iter().any(|t| t == "2 failed"));
        for key in ["tab-done", "activity-search", "retry-all", "retry-0"] {
            let [x, _, w, _] = bounds(&rt, key);
            assert!(
                x >= 0. && x + w <= width + 0.5,
                "{key} overflows at {width}x{height}"
            );
        }
        let [skip, _, _, _] = bounds(&rt, "skip-0");
        let name = rt
            .elements()
            .into_iter()
            .find(|e| {
                e.text
                    .as_deref()
                    .is_some_and(|t| t.starts_with("Not enough space"))
            })
            .unwrap();
        assert!(
            name.rect[2] >= 110. && name.rect[0] + name.rect[2] <= skip + 0.5,
            "Cramped activity row at {width}x{height}: {:?}, {skip}",
            name.rect
        );

        // Library list and detail take turns on smaller screens.
        let mut dl_state = State::default();
        scenes::sample_library(&mut dl_state);
        let mut rt = Runtime::new(dl_state, ui::view, (width, height), Env::default());
        rt.frame(0.);
        for key in [
            "library-search",
            "library-local",
            "library-missing",
            "library-clip-0",
        ] {
            let [x, _, w, _] = bounds(&rt, key);
            assert!(
                x >= 0. && w > 0. && x + w <= width + 0.5,
                "{key} at {width}"
            );
        }
        tap(&mut rt, "library-clip-0");
        scroll_to(&mut rt, "download-clip");
        tap(&mut rt, "download-clip");
        for key in ["watch", "edit-clip", "save-cut", "save-original"] {
            let [x, _, w, _] = bounds(&rt, key);
            assert!(
                x >= 0. && w > 0. && x + w <= width + 0.5,
                "{key} at {width}"
            );
        }
        rt.key(rune::KeyEvent {
            key: rune::Key::Escape,
            mods: Default::default(),
        });
        rt.frame(1. / 60.);
        tap(&mut rt, "back-library");
        assert!(rt.find("library-clip-0").is_some());
    }
}

#[test]
fn row_text_stays_clear_of_the_hover_edge() {
    type Setup = fn(&mut State);
    let views: [(Setup, &str); 5] = [
        (sample_activity, "tab-"),
        (sample_activity, "activity-file-"),
        (sample, "browse-"),
        (sample, "game-"),
        (sample_files, "remote-"),
    ];
    for width in [360., 500., 627., 760., 1440.] {
        for (setup, prefix) in views {
            let mut state = State::default();
            setup(&mut state);
            // Tall enough that no row is scrolled behind the bar.
            let mut rt = Runtime::new(state, ui::view, (width, 2400.), Env::default());
            rt.frame(0.);
            let elements = rt.elements();
            let mut checked = 0;
            for row in elements
                .iter()
                .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with(prefix)))
            {
                let [x, y, w, h] = row.rect;
                for text in elements.iter().filter(|e| e.text.is_some()) {
                    let [tx, ty, tw, th] = text.rect;
                    let (cx, cy) = (tx + tw / 2., ty + th / 2.);
                    if cx < x || cx > x + w || cy < y || cy > y + h {
                        continue;
                    }
                    assert!(
                        tx >= x + 9.5 && tx + tw <= x + w - 9.5,
                        "{:?} touches the edge of {:?} at {width}",
                        text.text,
                        row.key
                    );
                    checked += 1;
                }
            }
            assert!(checked > 0, "No {prefix} rows at {width}");
        }
    }
}

#[test]
fn activity_rows_offer_what_each_transfer_still_allows() {
    let mut state = State::default();
    sample_activity(&mut state);
    let mut rt = Runtime::new(state, ui::view, (950., 1200.), Env::default());
    rt.frame(0.);
    let visible = labels(&rt);
    for status in ["Uploading", "Queued", "Failed", "Skipped", "Published"] {
        assert!(visible.iter().any(|t| t == status), "Missing {status}");
    }
    assert!(visible.iter().any(|t| t.starts_with("Not enough space")));
    let outcome = |rt: &Runtime<State>, i: usize| rt.state.activity[i].outcome.clone();

    // Stop leaves the row readable while the current part finishes.
    tap(&mut rt, "skip-2");
    assert_eq!(outcome(&rt, 2), Outcome::Skipped);
    assert!(labels(&rt).iter().any(|t| t == "Stopping"));
    tap(&mut rt, "skip-3");
    assert_eq!(outcome(&rt, 3), Outcome::Skipped);
    tap(&mut rt, "retry-3");
    assert_eq!(outcome(&rt, 3), Outcome::Queued(None));

    tap(&mut rt, "tab-failed");
    assert_eq!(rt.state.visible_activity().0.len(), 2);
    tap(&mut rt, "retry-all");
    assert_eq!(rt.state.failures(), 0);
    assert!(labels(&rt).iter().any(|t| t == "No failed transfers"));
    assert!(rt.find("retry-all").is_none());
    assert!(rt.take_url_requests().is_empty() && rt.take_path_requests().is_empty());

    rt.update(|s, _| {
        s.show_tab(Tab::All);
        s.filter.query = TextEdit::new("ELDEN");
    });
    rt.frame(1. / 60.);
    assert!(rt.state.follow_search() && !rt.state.follow_search());
    assert!(rt.state.visible_activity().0.iter().all(|e| {
        e.path.to_string_lossy().contains("Elden") || e.remote.as_ref().is_some_and(|r| r.id == "2")
    }));
    // Nothing on this page can act for someone who is signed out.
    rt.update(|s, _| {
        s.connected = false;
        s.filter.query = TextEdit::new("");
    });
    rt.frame(1. / 60.);
    assert!(rt.find("skip-0").is_none() && rt.find("retry-0").is_none());
}

#[test]
fn only_links_that_work_for_others_can_be_copied() {
    // Clip 0 is public and clip 3 unlisted. The rest are private or gone.
    for (page, size, compact) in [
        (Page::Activity, (950., 1400.), false),
        (Page::Library, (950., 1400.), false),
        (Page::Library, SMALL, true),
    ] {
        let mut state = State::default();
        sample_activity(&mut state);
        state.page = page;
        state.compact = compact;
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        rt.frame(0.);
        let copies: Vec<_> = rt
            .elements()
            .into_iter()
            .filter_map(|e| e.key.filter(|k| k.starts_with("copy-")))
            .collect();
        assert_eq!(copies.len(), if compact { 1 } else { 2 }, "{copies:?}");
        let key = copies[0].to_string();
        tap(&mut rt, &key);
        let copied = rt.take_copy_request().expect("Nothing copied");
        assert!(
            copied.content().text().ends_with("/clips/0"),
            "Copied {copied:?}"
        );
        assert_eq!(rt.state.copied.as_deref(), Some("0"));
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn older_recordings_upload_one_by_one_or_together_after_a_confirmation() {
    let mut state = State::default();
    sample_files(&mut state);
    state.lib.running = false;
    let mut rt = Runtime::new(state, ui::view, (760., 500.), Env::default());
    rt.frame(0.);
    let left = rt.state.left_here().len();
    assert_eq!(left, 33);
    tap(&mut rt, "upload-2");
    assert!(rt.find("upload-2").is_none());
    assert_eq!(rt.state.left_here().len(), left - 1);
    tap(&mut rt, "upload-all");
    assert!(labels(&rt).iter().any(|t| t == "Upload 32 recordings?"));
    tap(&mut rt, "keep-local");
    assert_eq!(rt.state.left_here().len(), left - 1);
    tap(&mut rt, "upload-all");
    tap(&mut rt, "confirm-upload-all");
    assert!(rt.state.left_here().is_empty() && !rt.state.uploading_all);
    assert!(rt.find("upload-all").is_none());
    assert_eq!(rt.state.activity.len(), left);
    assert!(!rt.state.lib.running);
}

#[test]
fn failures_lead_from_the_header_and_tray_to_their_reasons() {
    let mut state = State::default();
    sample_activity(&mut state);
    state.navigate(Page::Folders);
    state.compact = true;
    state.progress = None;
    let mut rt = Runtime::new(state, ui::view, SMALL, Env::default());
    rt.frame(0.);
    assert!(labels(&rt).iter().any(|t| t == "2 transfers failed"));
    tap(&mut rt, "review");
    assert!(!rt.state.compact && rt.state.page == Page::Activity);
    assert!(rt.state.filter.tab == Tab::Failed);
    assert_eq!(rt.state.visible_activity().0.len(), 2);
}

#[test]
fn breadcrumbs_stay_inside_the_recording_root_and_preserve_upload_rules() {
    for size in [MIN, FULL] {
        let mut state = State::default();
        sample_files(&mut state);
        let folder = state.folder.clone().unwrap();
        let root = state.lib.roots.first().unwrap().clone();
        let child = folder.join("Overtime");
        state.folders.insert(child.clone(), 0);
        let mut rt = Runtime::new(state, ui::view, size, Env::default());
        tap(&mut rt, "child-0");
        assert_eq!(rt.state.folder.as_ref(), Some(&child));
        tap(&mut rt, "ancestor-0");
        assert_eq!(rt.state.folder.as_ref(), Some(&folder));
        tap(&mut rt, "ancestor-0");
        assert_eq!(rt.state.folder.as_ref(), Some(&root));
        assert!(rt.find("ancestor-0").is_none());
        tap(&mut rt, "child-1");
        assert_eq!(rt.state.folder.as_ref(), Some(&folder));
        assert!(rt.state.lib.active(&folder) && !rt.state.lib.active(&child));
        tap(&mut rt, "back-folders");
        assert!(rt.state.folder.is_none());
    }
}

#[cfg(target_os = "macos")]
#[test]
fn library_uses_server_placeholders_and_game_logos_until_images_decode() {
    let mut s = State::default();
    scenes::sample_library(&mut s);
    let hash = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";
    let clip = &mut std::sync::Arc::make_mut(&mut s.browser.rows.as_mut().unwrap()[0].source).clip;
    clip.thumb_blur_hash = Some(hash.into());
    clip.game_ref = Some(
        serde_json::from_value(serde_json::json!({
            "name":"Arena","slug":"arena","iconUrl":null,"logoUrl":"/api/v1/assets/games/arena.png"
        }))
        .unwrap(),
    );
    assert_eq!(
        clip.game_ref.as_ref().unwrap().artwork().unwrap(),
        "/api/v1/assets/games/arena.png"
    );
    s.track_posters();
    assert_eq!(
        s.browser.placeholders[hash].as_ref().unwrap().size(),
        (24, 14)
    );
    let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
    let icon = cache.load(include_bytes!("../assets/tray-32.png").as_slice());
    icon.wait().unwrap();
    s.browser.icons.insert("arena".into(), icon);
    assert!(s.browser.poll_artwork());
    assert!(!s.browser.poll_artwork());
    s.navigate(Page::Folders);
    assert!(s.browser.placeholders.is_empty());
}

#[test]
fn rune_plays_seeks_and_stops_a_library_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=160x90:r=10:d=4",
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-movflags",
                "+faststart"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let stream =
        rune::MediaStream::from_bytes(std::fs::read(path).unwrap().into(), "video/mp4", "mp4");
    let player = rune::Player::stream(stream);
    let mut state = State::default();
    scenes::sample_library(&mut state);
    let mut rt = Runtime::new(state, ui::view, FULL, Env::default());
    tap(&mut rt, "library-clip-0");
    rt.update(|s, _| {
        let playback = s.browser.playback.as_mut().unwrap();
        playback.failed = false;
        playback.player = Some(player.clone());
        player.play();
    });
    for _ in 0..5 {
        rt.frame(0.1);
    }
    assert!(
        player.time() > 0. && player.duration().is_some(),
        "{:?}",
        player.state()
    );
    tap(&mut rt, "play-pause");
    assert!(!player.is_playing());
    tap(&mut rt, "seek");
    rt.frame(0.);
    assert!((player.time() - 2.).abs() < 0.15, "{}", player.time());
    tap(&mut rt, "mute");
    assert!(!player.muted());
    tap(&mut rt, "volume");
    assert!((player.volume() - 0.5).abs() < 0.03);
    tap(&mut rt, "speed");
    assert!(bounds(&rt, "playback-options")[3] >= 220.);
    tap(&mut rt, "speed-1.5");
    assert!(rt.find("playback-menu").is_none());
    assert_eq!(player.rate(), 1.5);
    assert!(!player.is_playing());
    tap(&mut rt, "quality");
    tap(&mut rt, "quality-1");
    assert!(rt.find("playback-menu").is_none());
    tap(&mut rt, "expand-video");
    assert!(rt.find("edit-clip").is_none());
    let press = |rt: &mut Runtime<State>, key| {
        rt.update(|s, tx| {
            assert!(s.player_key(
                &rune::KeyEvent {
                    key,
                    mods: Default::default()
                },
                tx
            ));
        });
        rt.frame(0.);
    };
    press(&mut rt, rune::Key::Escape);
    assert!(rt.find("edit-clip").is_some());
    press(&mut rt, rune::Key::Left);
    assert!(player.time() < 0.15);
    press(&mut rt, rune::Key::Text(" ".into()));
    assert!(player.is_playing());
    press(&mut rt, rune::Key::Escape);
    assert!(rt.find("library-clip-0").is_some());
    assert!(!player.is_playing());
    assert!(rt.take_url_requests().is_empty());

    let mut state = State::default();
    scenes::sample_library(&mut state);
    let mut rt = Runtime::new(state, ui::view, MIN, Env::default());
    tap(&mut rt, "library-clip-0");
    rt.update(|s, _| {
        let p = s.browser.playback.as_mut().unwrap();
        p.failed = false;
        p.player = Some(player.clone());
    });
    for _ in 0..5 {
        rt.frame(0.1);
    }
    let [x, _, w, _] = bounds(&rt, "expand-video");
    assert!(x + w <= MIN.0, "{x} + {w}");
    tap(&mut rt, "quality");
    tap(&mut rt, "quality-2");
    let playback = rt.state.browser.playback.as_ref().unwrap();
    let tier = playback.rendition.as_ref().unwrap();
    assert_eq!(tier.name, "480p");
    assert_eq!(tier.version, "sample480");
    assert!(rt.state.browser.player_menu.is_none());
}
