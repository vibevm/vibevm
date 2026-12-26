#![deny(unsafe_code)]
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use vibe_mux::{
    model::MuxState,
    protocol::{PaneId, SessionId, Size, WindowId},
};
use vibemux::services::{
    clipboard::ClipboardShelf, launcher::*, notifications::Notifications, sessions::*, settings::*,
};

// effect-witness: vibemux.grids
// effect-witness: vibemux.trusted_repos
#[test]
fn grid_round_trip_and_revocation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let root = dir.path();
    std::fs::create_dir(root.join(".git")).unwrap();
    let layers = root.join(".vibevm");
    std::fs::create_dir(&layers).unwrap();
    let mut shared = VibemuxSettings::load_user("").unwrap();
    shared
        .put_grid(
            "dev".into(),
            Grid {
                start_cmd: Some("repo-command".into()),
                ..Default::default()
            },
        )
        .unwrap();
    shared.save(&layers.join("settings.toml")).unwrap();
    let mut prefs = VibemuxSettings::load_for_dir("[other]\nkey=42", root).unwrap();
    assert_eq!(prefs.start_cmd("dev"), None);
    prefs
        .put_grid(
            "dev".into(),
            Grid {
                start_cmd: Some("personal".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(prefs.start_cmd("dev"), Some("personal"));
    prefs.set_repository_trust(true).unwrap();
    assert_eq!(prefs.start_cmd("dev"), Some("repo-command"));
    prefs.save(&path).unwrap();
    let saved = std::fs::read_to_string(path).unwrap();
    assert!(
        saved.contains("[vibemux.grids.dev]")
            && saved.contains("[other]")
            && !saved.contains("repo-command")
    );
    let mut reloaded = VibemuxSettings::load_for_dir(&saved, &layers).unwrap();
    assert_eq!(reloaded.start_cmd("dev"), Some("repo-command"));
    reloaded.set_repository_trust(false).unwrap();
    assert_eq!(reloaded.start_cmd("dev"), Some("personal"));
    reloaded.remove_grid("dev").unwrap();
    assert_eq!(reloaded.start_cmd("dev"), None);
}
#[test]
fn away_and_alerts() {
    let id = SessionId(1);
    let win = WindowId(3);
    let size = Size { cols: 80, rows: 24 };
    let mut sessions = Sessions::default();
    let exit = |n| Exit {
        pane: PaneId(n),
        code: Some(0),
    };
    sessions.exited(id, exit(0));
    sessions.detach(id, size);
    for n in 1..=40 {
        sessions.exited(id, exit(n));
    }
    let welcome = sessions.attach(id, Size { cols: 90, ..size }).unwrap();
    assert_eq!(welcome.total_exits, 40);
    assert_eq!(welcome.recent_exits.len(), MAX_EXITS);
    assert_eq!(welcome.recent_exits.last().unwrap().pane, PaneId(40));
    assert!(welcome.summary().contains("adapted"));
    assert!(sessions.attach(id, size).is_none());
    sessions.detach(id, size);
    assert!(sessions.attach(id, size).unwrap().recent_exits.is_empty());
    let mut alerts = Notifications::default();
    alerts.bell(id, win);
    alerts.activity(id, win);
    assert_eq!(alerts.pending(SessionId(2), win).bells, 0);
    assert!(alerts.pending(id, win).activity);
    assert_eq!(alerts.acknowledge(id, win).bells, 1);
    assert!(!alerts.pending(id, win).activity);
    let mut mux = MuxState::default();
    let mut shelf = ClipboardShelf(&mut mux);
    shelf.put("copy".into(), vec![1, 0, 255]);
    assert_eq!(shelf.get("copy"), Some(&[1, 0, 255][..]));
    assert!(shelf.remove("copy").is_some());
    assert!(mux.paste_buffers.is_empty());
}
fn refresh(service: &mut LauncherService) {
    let start = Instant::now();
    while !service.poll_refresh() {
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::yield_now();
    }
}
#[test]
fn stale_gallery_never_waits_for_discovery() {
    let (started, waiting) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let mut round = 0;
    let mut service = LauncherService::new(Default::default(), Default::default(), move || {
        round += 1;
        if round == 2 {
            started.send(()).unwrap();
            gate.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        [true, false]
            .into_iter()
            .map(|terminal| Entry {
                key: format!("{terminal}"),
                name: round.to_string(),
                terminal,
                favorite: !terminal,
                last_started: None,
                target: Target::Installed,
            })
            .collect()
    });
    service.open_launch_gallery();
    refresh(&mut service);
    service.open_launch_gallery();
    waiting.recv_timeout(Duration::from_secs(3)).unwrap();
    let start = Instant::now();
    let stale = service.open_launch_gallery();
    assert!(start.elapsed() < Duration::from_millis(10));
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].name, "1");
    release.send(()).unwrap();
    refresh(&mut service);
    assert_eq!(service.rows()[0].name, "2");
    service.toggle_show_all();
    assert_eq!(service.rows().len(), 2);
    assert!(service.rows()[0].favorite);
}
