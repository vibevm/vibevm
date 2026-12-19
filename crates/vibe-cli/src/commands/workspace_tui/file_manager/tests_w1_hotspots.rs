#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::Theme;
use crate::commands::workspace_tui::{commit::CommitScreenState, log::LogScreenState};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};

#[test]
fn w1_files_sync_slots_does_not_reclone_rows_on_nav_or_tick() {
    let dir = tempfile::tempdir().unwrap();
    let left_root = dir.path().join("left");
    let right_root = dir.path().join("right");
    std::fs::create_dir_all(&left_root).unwrap();
    std::fs::create_dir_all(&right_root).unwrap();

    let mut files = FileManagerWidget::new(
        FileManagerMode::DualPane,
        left_root.clone(),
        Some(right_root.clone()),
    )
    .with_probe_owner(ProbeOwner::FilesLeft, Some(ProbeOwner::FilesRight));
    files.mark_panes_ready_for_test();

    let left_entries: Vec<(PathBuf, bool)> = (0..500)
        .map(|i| (left_root.join(format!("l{i:04}.txt")), false))
        .collect();
    let right_entries: Vec<(PathBuf, bool)> = (0..500)
        .map(|i| (right_root.join(format!("r{i:04}.txt")), false))
        .collect();
    files.apply_probe_updates(ProbeOwner::FilesLeft, Update::Files(left_entries, false));
    files.apply_probe_updates(ProbeOwner::FilesRight, Update::Files(right_entries, false));
    files.sync_slots();

    assert_eq!(files.panes[0].rows.len(), 500);
    assert_eq!(files.panes[1].rows.len(), 500);
    let after_load = files.column_cache_writes_for_test();
    assert_eq!(after_load, 2, "initial load must populate each root once");

    let mut cache = DirMetaCache::default();
    let down = Event::Key(KeyEvent::new(K::Down, M::NONE));
    for _ in 0..10 {
        let _ = files.handle(&down, &mut cache);
        let _ = files.tick();
    }
    assert_eq!(
        files.column_cache_writes_for_test(),
        after_load,
        "nav keys and idle ticks must perform zero column_cache reclones"
    );
}

#[test]
fn w1_viewer_uses_precomputed_line_starts_and_diff_viewer_supports_paging() {
    let mut text = String::new();
    for i in 1..=2500 {
        text.push_str(&format!("line-{i:04}-payload\n"));
    }
    let mut viewer = viewer::Viewer::from_bytes("big.txt".into(), text.into_bytes());
    assert_eq!(
        viewer.line_starts_len_for_test(),
        2500,
        "expected exact 2500 precomputed line_starts without phantom trailing row"
    );
    viewer.scroll_by(2000);
    let area = Rect::new(0, 0, 80, 20);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    viewer.draw(
        area,
        &mut buf,
        &Theme::default(),
        &mut hits,
        UiLang::En,
        &Default::default(),
        None,
    );
    let rendered: String = (0..20)
        .flat_map(|y| (0..80).map(move |x| (x, y)))
        .map(|(x, y)| buf[(x, y)].symbol())
        .collect();
    assert!(
        rendered.contains("line-2001-payload"),
        "scrolled viewer must render line 2001 via O(1) line_starts"
    );

    let dir = tempfile::tempdir().unwrap();
    let left = dir.path().join("a.txt");
    let right = dir.path().join("b.txt");
    let a: String = (0..200).map(|i| format!("row-{i:03}-old\n")).collect();
    let b: String = (0..200).map(|i| format!("row-{i:03}-new\n")).collect();
    std::fs::write(&left, a).unwrap();
    std::fs::write(&right, b).unwrap();
    let mut diff = viewer::viewer_diff::DiffViewer::open(&left, &right).unwrap();
    diff.draw(area, &mut buf, &Theme::default(), &mut hits, UiLang::En);
    assert_eq!(diff.top_for_test(), 0);
    let _ = diff.handle_key(KeyEvent::new(K::PageDown, M::NONE));
    assert!(
        diff.top_for_test() > 1,
        "DiffViewer PageDown must advance by a page, got top={}",
        diff.top_for_test()
    );
    let _ = diff.handle_key(KeyEvent::new(K::PageUp, M::NONE));
    assert_eq!(
        diff.top_for_test(),
        0,
        "DiffViewer PageUp must return to top"
    );
}

#[test]
fn w1_commit_and_log_render_caches_hit_on_repeated_draws() {
    let area = Rect::new(0, 0, 140, 36);
    let mut buf = Buffer::empty(area);
    let theme = Theme::default();

    let mut commit = CommitScreenState::default();
    commit.seed_for_cache_test();
    commit.draw(
        area,
        &mut buf,
        &theme,
        crate::commands::tg_i18n::UiLang::En,
        "Ctrl+Enter",
    );
    commit.draw(
        area,
        &mut buf,
        &theme,
        crate::commands::tg_i18n::UiLang::En,
        "Ctrl+Enter",
    );
    assert!(
        commit.cache_hits_for_test() > 0,
        "repeated Commit draw must hit rows/diff projection cache"
    );

    let mut log = LogScreenState::default();
    log.seed_for_cache_test();
    log.draw(area, &mut buf, &theme, crate::commands::tg_i18n::UiLang::En);
    log.draw(area, &mut buf, &theme, crate::commands::tg_i18n::UiLang::En);
    assert!(
        log.cache_hits_for_test() > 0,
        "repeated Log draw must hit branch/badge projection cache"
    );
}
