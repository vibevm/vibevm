#![deny(unsafe_code)]
use super::torrent_actions::{Modal, Mutation};
use super::*;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use vibe_registry::spot::torrent::config::{TorrentCatalogEntry, TorrentRole, TorrentStore};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn entry(store: &TorrentStore, hash: &str) -> TorrentCatalogEntry {
    TorrentCatalogEntry {
        info_hash: hash.into(),
        name: "Torrent demo".into(),
        repo_name: Some("torrent-repo".into()),
        repo_id: None,
        package_coord: Some("org.demo/package@1.0.0".into()),
        encrypted: true,
        payload_sha256: "b".repeat(64),
        content_sha256: None,
        total_bytes: 42,
        trackers: vec!["http://127.0.0.1:7070/announce".into()],
        magnet_uri: format!("magnet:?xt=urn:btih:{hash}"),
        torrent_file_path: store.metainfo_path(hash).unwrap(),
        payload_dir: store.payload_dir(hash).unwrap(),
        payload_filename: "payload.bin".into(),
        paused: false,
        role: TorrentRole::Seed,
        created_at_unix: 0,
    }
}
fn fixture() -> (tempfile::TempDir, TgState) {
    let dir = tempfile::tempdir().unwrap();
    let store = TorrentStore::open(dir.path()).unwrap();
    let mut state = TgState::default();
    state
        .snapshot
        .torrent
        .entries
        .push(entry(&store, &"a".repeat(40)));
    state.snapshot.torrent.total_bytes = 42;
    (dir, state)
}
fn provider(state: &mut TgState) {
    state.selected = state
        .rows()
        .iter()
        .position(|r| *r == Row::Provider(TransportKind::Torrent))
        .unwrap();
}
fn rendered(state: &TgState, lang: UiLang) -> (String, HitMap) {
    let area = Rect::new(0, 0, 180, 40);
    let mut buffer = Buffer::empty(area);
    let mut hits = HitMap::default();
    state.draw_with_hits(area, &mut buffer, &Theme::default(), lang, &mut hits);
    (
        buffer
            .content
            .chunks(180)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n"),
        hits,
    )
}
#[test]
fn torrent_provider_is_independent_and_filters_exact_metadata() {
    let (_dir, mut state) = fixture();
    state.provider_collapsed = true;
    assert_eq!(state.rows().len(), 4);
    provider(&mut state);
    state.fold(None);
    assert_eq!(state.rows().len(), 3);
    assert!(state.provider_collapsed && state.torrent_collapsed);
    for query in ["DEMO", "org.demo", "torrent-repo", "aaaa"] {
        state.filter = query.into();
        assert!(state.rows().contains(&Row::TorrentItem(0)));
    }
    state.filter = "absent".into();
    assert!(!state.rows().contains(&Row::TorrentItem(0)));
}
#[test]
fn torrent_shortcuts_never_open_telegram_actions() {
    let (_dir, mut state) = fixture();
    provider(&mut state);
    for (code, expected) in [
        ('d', Mutation::ToggleDht),
        ('u', Mutation::ToggleUtp),
        ('U', Mutation::ToggleUpnp),
    ] {
        assert!(
            matches!(state.handle(key(KeyCode::Char(code)), UiLang::En), Outcome::Action(actions::PendingAction::Torrent(m)) if m == expected)
        );
    }
    for code in ['l', 'S', 'D', 'K', 'X', 'm', 'P', 'C', 'a'] {
        assert!(matches!(
            state.handle(key(KeyCode::Char(code)), UiLang::En),
            Outcome::None
        ));
        assert!(!state.overlay.active());
    }
    state.handle(key(KeyCode::Char('t')), UiLang::Ru);
    assert!(state.captures_keys());
    for c in "https://tracker.example/announce".chars() {
        state.handle(key(KeyCode::Char(c)), UiLang::Ru);
    }
    assert!(
        matches!(state.handle(key(KeyCode::Enter), UiLang::Ru), Outcome::Action(actions::PendingAction::Torrent(Mutation::AddTracker(t))) if t == "https://tracker.example/announce")
    );
    assert!(!state.captures_keys());
}
#[test]
fn torrent_remove_defaults_no_and_pins_hash_across_selection_change() {
    let (_dir, mut state) = fixture();
    assert!(state.select_torrent(&"a".repeat(40)));
    state.handle(key(KeyCode::Char('x')), UiLang::En);
    assert!(matches!(state.torrent_modal, Modal::Remove { .. }));
    assert!(state.captures_keys());
    assert!(matches!(
        state.handle(key(KeyCode::Enter), UiLang::En),
        Outcome::None
    ));
    assert!(!state.captures_keys());
    state.handle(key(KeyCode::Char('x')), UiLang::En);
    state.selected = 0;
    state.handle(key(KeyCode::Left), UiLang::En);
    assert!(
        matches!(state.handle(key(KeyCode::Enter), UiLang::En), Outcome::Action(actions::PendingAction::Torrent(Mutation::Remove { hash, confirmed: true })) if hash == "a".repeat(40))
    );
}
#[test]
fn torrent_pause_share_and_search_capture_exact_target() {
    let (_dir, mut state) = fixture();
    state.torrent_collapsed = true;
    state.filter = "missing".into();
    assert!(state.select_torrent(&"a".repeat(40)));
    assert_eq!(state.selected_node(), Some(Row::TorrentItem(0)));
    assert!(state.filter.is_empty() && !state.torrent_collapsed);
    let entries = state.torrent_search_entries();
    assert_eq!(entries[0].0, "Torrent demo");
    assert!(entries[0].1.contains(&"a".repeat(40)));
    assert!(!state.select_torrent(&"f".repeat(40)));
    assert!(
        matches!(state.handle(key(KeyCode::Char('p')), UiLang::En), Outcome::Action(actions::PendingAction::Torrent(Mutation::Pause { hash, paused: true })) if hash == "a".repeat(40))
    );
    state.handle(key(KeyCode::Char('s')), UiLang::En);
    assert!(state.share.is_some() && state.captures_keys());
    for code in [KeyCode::Char('4'), KeyCode::F(1), KeyCode::Char('x')] {
        state.handle(key(code), UiLang::En);
    }
    assert!(state.share.is_some() && !state.overlay.active());
    state.handle(key(KeyCode::Esc), UiLang::En);
    assert!(!state.captures_keys());
}
#[test]
fn torrent_render_and_mouse_chips_follow_provider_not_telegram() {
    let (_dir, mut state) = fixture();
    provider(&mut state);
    let (image, hits) = rendered(&state, UiLang::En);
    for text in [
        "Telegram",
        "BitTorrent",
        "Seeder stopped",
        "DHT",
        "uTP",
        "UPnP",
        "Keep seeding",
        "add tracker",
    ] {
        assert!(image.contains(text), "missing {text}: {image}");
    }
    assert!(!image.contains("Daemon & Cache"));
    let mut found = false;
    for y in 0..40 {
        for x in 0..180 {
            if hits.hit(x, y) == Some(HitTarget::Key(KeyCode::Char('d'), KeyModifiers::NONE)) {
                found = true;
            }
        }
    }
    assert!(found);
    let index = state
        .rows()
        .iter()
        .position(|r| *r == Row::TorrentItem(0))
        .unwrap();
    assert!(state.mouse_select(0, index));
    let (image, _) = rendered(&state, UiLang::En);
    for text in [
        "Torrent package",
        "Encrypted VBSP",
        "org.demo/package@1.0.0",
        "InfoHash",
        "pause/resume",
        "magnet:?xt",
    ] {
        assert!(image.contains(text), "missing {text}: {image}");
    }
    let (image, _) = rendered(&state, UiLang::Ru);
    assert!(image.contains("Торрент-пакет") && image.contains("поделиться magnet"));
    assert!(!state.loading && state.refreshed.is_none());
}
#[test]
fn torrent_mouse_remove_requires_current_prompt_and_retains_pinned_hash() {
    let (_dir, mut state) = fixture();
    let hash = "a".repeat(40);
    state.select_torrent(&hash);
    state.handle(key(KeyCode::Char('x')), UiLang::En);
    let (_, hits) = rendered(&state, UiLang::En);
    let mut prompt = None;
    for y in 0..40 {
        for x in 0..180 {
            if let Some(HitTarget::Danger {
                prompt: id,
                approve: true,
            }) = hits.hit(x, y)
            {
                prompt = Some(id);
            }
        }
    }
    let prompt = prompt.unwrap();
    state.selected = 0;
    assert!(
        matches!(state.mouse_danger(prompt, true), Some(actions::PendingAction::Torrent(Mutation::Remove { hash: target, confirmed: true })) if target == hash)
    );
    state.select_torrent(&hash);
    state.handle(key(KeyCode::Char('x')), UiLang::En);
    assert!(state.mouse_danger(prompt, true).is_none());
    assert!(state.captures_keys());
    assert!(!state.mouse_select(0, 0));
    state.handle(key(KeyCode::Esc), UiLang::En);
}
#[test]
fn torrent_f1_search_finds_name_and_hash_and_returns_exact_target() {
    use crate::commands::workspace_tui::{
        Screen,
        search_everywhere::{Category, Item, SearchOutcome, SearchState, Target},
    };
    let (_dir, state) = fixture();
    for query in ["Torrent demo", "aaaaaa"] {
        let mut search = SearchState::default();
        let items = state
            .torrent_search_entries()
            .into_iter()
            .map(|(title, subtitle, info_hash)| Item {
                title,
                subtitle,
                aliases: vec![info_hash.clone()],
                category: Category::Telegram,
                target: Target::Torrent { info_hash },
            })
            .collect();
        search.open(Screen::Network, false, items);
        for c in query.chars() {
            search.handle(key(KeyCode::Char(c)));
        }
        assert_eq!(search.matches.len(), 1);
        assert_eq!(
            search.handle(key(KeyCode::Enter)),
            SearchOutcome::Selected {
                activation: crate::commands::workspace_tui::search_everywhere::Activation::Primary,
                target: Target::Torrent {
                    info_hash: "a".repeat(40)
                }
            }
        );
    }
}
#[test]
fn torrent_settings_and_pause_mutations_persist_without_network() {
    let (dir, state) = fixture();
    let store = TorrentStore::open(dir.path()).unwrap();
    store
        .upsert_entry(state.snapshot.torrent.entries[0].clone())
        .unwrap();
    for m in [
        Mutation::ToggleDht,
        Mutation::ToggleUtp,
        Mutation::ToggleUpnp,
        Mutation::AddTracker("udp://tracker.example:80/announce".into()),
    ] {
        torrent_actions::apply(&store, &m).unwrap();
    }
    let settings = store.load_settings().unwrap();
    assert!(!settings.dht_enabled && !settings.utp_enabled && settings.upnp_enabled);
    assert_eq!(settings.default_trackers.len(), 1);
    let hash = "a".repeat(40);
    torrent_actions::apply(
        &store,
        &Mutation::Pause {
            hash: hash.clone(),
            paused: true,
        },
    )
    .unwrap();
    assert!(store.get_entry(&hash).unwrap().unwrap().paused);
    assert!(
        torrent_actions::apply(
            &store,
            &Mutation::Remove {
                hash: hash.clone(),
                confirmed: false
            }
        )
        .is_err()
    );
    assert!(store.get_entry(&hash).unwrap().is_some());
    torrent_actions::apply(
        &store,
        &Mutation::Remove {
            hash: hash.clone(),
            confirmed: true,
        },
    )
    .unwrap();
    assert!(store.get_entry(&hash).unwrap().is_none());
}
