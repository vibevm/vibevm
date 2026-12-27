#![deny(unsafe_code)]
use super::{
    tests::{git, key, render},
    tests_w2b::{deliver, harness, next, select},
    *,
};
use crate::commands::tree::tui::theme::PaletteName;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use std::fs;
const FILE: &str = "src/route.rs";
const OLD: &str = "pub fn route(path: &str) -> Response {\n    let method = request_method();\n    match path {\n        \"/api/route\" => dispatch(method, path, Policy::Legacy),\n        \"/health\" => ok(),\n        _ => not_found(),\n    }\n}\n\npub fn timeout() -> u32 {\n    10\n}\n";
fn fixture() -> (tempfile::TempDir, CommitScreenState, Receiver<Job>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspace");
    fs::create_dir_all(root.join("src")).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@example.invalid"],
        &["config", "commit.gpgsign", "false"],
    ] {
        git(&root, args);
    }
    fs::write(root.join(FILE), OLD).unwrap();
    git(&root, &["add", FILE]);
    git(&root, &["commit", "-qm", "base"]);
    fs::write(
        root.join(FILE),
        OLD.replace("Legacy", "Strict").replace("10", "30"),
    )
    .unwrap();
    vibe_wt::config::save_git_settings(&root.join(".git"), Some(CommitMode::Changelists)).unwrap();
    let (mut s, rx) = harness(&root);
    select(&mut s, FILE, None);
    s.focus = CommitFocus::Diff;
    s.history_env = Some(vibe_wt::WtEnv::empty());
    (dir, s, rx)
}
fn drain(s: &mut CommitScreenState, rx: &Receiver<Job>) {
    deliver(s, next(rx)).unwrap();
    while let Ok(job) = rx.try_recv() {
        deliver(s, job).unwrap();
    }
}
fn disable(s: &mut CommitScreenState) {
    let p = s.root.as_ref().unwrap().join(".git/disabled.toml");
    fs::write(&p, "[history]\nenabled = false\n").unwrap();
    s.history_env.as_mut().unwrap().config_path = Some(p);
}
#[test]
fn b316_only_hunk_boxes_change_at_nonzero_scroll() {
    let (_dir, mut s, _) = fixture();
    let area = Rect::new(0, 0, 75, 12);
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let theme = Theme::new(PaletteName::MisanthropicDark, tier);
        let draw = |s: &CommitScreenState| {
            let mut b = Buffer::empty(area);
            s.draw_diff(area, &mut b, &theme, UiLang::En, false);
            b
        };
        let v = s.diff.as_mut().unwrap().view.get_mut();
        v.detach_selection_overlay();
        v.end();
        let before = draw(&s);
        let pos = |s: &CommitScreenState| {
            let v = s.diff.as_ref().unwrap().view.borrow();
            (v.cursor, v.scroll, v.projection.rows.clone())
        };
        let start = pos(&s);
        assert!(start.1 > 0);
        select(&mut s, FILE, None);
        let after = draw(&s);
        assert_eq!(pos(&s), start);
        let changes: Vec<_> = area
            .positions()
            .filter(|&p| before[p] != after[p])
            .collect();
        assert_eq!(changes.len(), 2);
        assert_eq!(after[changes[0]].symbol(), "[");
        assert_eq!(after[changes[1]].symbol(), "]");
        assert_eq!(changes[0].y, changes[1].y);
    }
}
#[test]
fn zoom_and_refusal_use_inner_width() {
    let (_dir, mut s, _) = fixture();
    let _ = render(&s, UiLang::En, 120, 36, "Ctrl+S");
    key(&mut s, K::Char('v'), M::NONE);
    assert!(s.narrow_notice.as_deref().unwrap().contains("f —"));
    key(&mut s, K::Char('f'), M::NONE);
    let _ = render(&s, UiLang::En, 120, 36, "Ctrl+S");
    assert!(render(&s, UiLang::Ru, 120, 36, "Ctrl+S").contains("f: обычный вид"));
    assert_eq!(s.diff_width.get(), 120);
    assert_eq!(
        s.diff.as_ref().unwrap().view.borrow().layout,
        dv::DiffLayout::SideBySideFull
    );
    key(&mut s, K::Esc, M::NONE);
    assert!(!s.zoom);
}
#[test]
fn disabled_history_refuses_unconfirmed_revert() {
    let (_dir, mut s, rx) = fixture();
    disable(&mut s);
    let path = s.root.as_ref().unwrap().join(FILE);
    let before = fs::read(&path).unwrap();
    key(&mut s, K::Char(']'), M::NONE);
    key(&mut s, K::Char('u'), M::NONE);
    drain(&mut s, &rx);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(matches!(&s.overlay,Some(Overlay::DangerConfirm(c)) if !c.confirm_focused));
    let text = render(&s, UiLang::Ru, 120, 36, "Ctrl+S");
    assert!(
        text.contains("Отменить откат будет нельзя: локальная история выключена"),
        "{text}"
    );
    key(&mut s, K::Enter, M::NONE);
    assert!(s.overlay.is_none());
    assert_eq!(fs::read(&path).unwrap(), before);
    key(&mut s, K::Char('u'), M::NONE);
    drain(&mut s, &rx);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    drain(&mut s, &rx);
    assert_eq!(fs::read_to_string(path).unwrap(), OLD.replace("10", "30"));
    assert!(s.last_revert_receipt.is_none());
}
#[test]
fn failed_store_refuses_revert() {
    let (_dir, mut s, rx) = fixture();
    let root = s.root.as_ref().unwrap();
    let path = root.join(FILE);
    fs::create_dir_all(root.join(".git/vwt")).unwrap();
    fs::write(root.join(".git/vwt/history"), "blocked").unwrap();
    let before = fs::read(&path).unwrap();
    key(&mut s, K::Char(']'), M::NONE);
    key(&mut s, K::Char('u'), M::NONE);
    drain(&mut s, &rx);
    assert_eq!(fs::read(path).unwrap(), before);
    assert!(matches!(s.overlay, Some(Overlay::RevertError(_))));
    let text = render(&s, UiLang::Ru, 120, 36, "Ctrl+S");
    assert!(!text.contains("spec://"));
    for label in [
        "Откат отменён",
        "права на запись",
        "место на диске",
        "[ Закрыть ]",
        "Enter, Esc: закрыть",
    ] {
        assert!(text.contains(label), "{text}");
    }
}
#[test]
fn reversible_hunk_and_instant_undo() {
    let (_dir, mut s, rx) = fixture();
    let path = s.root.as_ref().unwrap().join(FILE);
    let before = fs::read(&path).unwrap();
    key(&mut s, K::Char(']'), M::NONE);
    key(&mut s, K::Char('u'), M::NONE);
    assert!(s.overlay.is_none());
    drain(&mut s, &rx);
    assert_eq!(fs::read_to_string(&path).unwrap(), OLD.replace("10", "30"));
    assert!(s.last_revert_receipt.is_some());
    key(&mut s, K::Char('z'), M::CONTROL);
    drain(&mut s, &rx);
    assert_eq!(fs::read(path).unwrap(), before);
    assert!(s.last_revert_receipt.is_none());
}

#[test]
fn narrow_status_keeps_hints() {
    let (_dir, mut s, _) = fixture();
    let _ = render(&s, UiLang::En, 80, 24, "Ctrl+S");
    key(&mut s, K::Char('v'), M::NONE);
    let text = render(&s, UiLang::En, 80, 24, "Ctrl+S");
    assert!(
        text.lines()
            .next()
            .unwrap()
            .ends_with("Side-by-side does not fit: needs 80 cols, have 44. f — full screen"),
        "{text}"
    );
    assert!(text.lines().last().unwrap().contains("f: full screen"));
    s.narrow_notice = None;
    s.handle(
        &ratatui_crossterm::crossterm::event::Event::Key(
            ratatui_crossterm::crossterm::event::KeyEvent::new(K::Char('v'), M::NONE),
        ),
        false,
        UiLang::Ru,
    );
    let ru = render(&s, UiLang::Ru, 80, 24, "Ctrl+S");
    assert!(
        ru.lines()
            .next()
            .unwrap()
            .ends_with("здесь 44. f — во весь экран"),
        "{ru}"
    );
    assert!(ru.lines().next().unwrap().contains("wt0 : main  "), "{ru}");
}

#[test]
fn disabled_confirmation_rechecks_file_and_preferences() {
    for drift in [true, false] {
        let (_dir, mut s, rx) = fixture();
        disable(&mut s);
        let path = s.root.as_ref().unwrap().join(FILE);
        key(&mut s, K::Char(']'), M::NONE);
        key(&mut s, K::Char('u'), M::NONE);
        drain(&mut s, &rx);
        if drift {
            fs::write(&path, "edited meanwhile").unwrap();
        } else {
            s.history_env = Some(vibe_wt::WtEnv::empty());
        }
        let before = fs::read(&path).unwrap();
        key(&mut s, K::Right, M::NONE);
        key(&mut s, K::Enter, M::NONE);
        drain(&mut s, &rx);
        assert!(matches!(s.overlay, Some(Overlay::RevertError(_))));
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

// SET-EDITOR-DIFF-WORD-WRAP
#[test]
fn diff_wrap_from_register_shows_clipped_suffix() {
    let (dir, mut state, _rx) = fixture();
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    for enabled in [false, true] {
        fs::write(
            dir.path().join("settings.toml"),
            format!("[agents.editor]\ndiff_word_wrap={enabled}"),
        )
        .unwrap();
        state.diff.as_mut().unwrap().wrap = super::diff_data::wrap_enabled(Some(dir.path()));
        let area = Rect::new(0, 0, 45, 36);
        let mut buf = Buffer::empty(area);
        state.draw_diff(area, &mut buf, &theme, UiLang::En, false);
        let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
        assert_eq!(text.contains("Strict"), enabled, "{text}");
    }
}

#[cfg(unix)]
#[test]
fn changed_link_is_readable_without_patch_actions() {
    use std::os::unix::fs::symlink;
    let (_dir, state, _) = fixture();
    let root = state.root.clone().unwrap();
    let link = root.join("link");
    symlink(FILE, &link).unwrap();
    git(&root, &["add", "link"]);
    git(&root, &["commit", "-qm", "link"]);
    fs::remove_file(&link).unwrap();
    symlink("missing", &link).unwrap();
    let Reply::DiffAndHunks {
        diff, raw_hunks, ..
    } = diff_data::load(
        &root,
        None,
        "link".into(),
        None,
        false,
        Default::default(),
        false,
        false,
    )
    .unwrap()
    else {
        panic!()
    };
    let view = diff.view.borrow();
    let doc = view.document().unwrap();
    assert_eq!(doc.old[0].text, format!("symlink -> {FILE}"));
    assert_eq!(doc.new[0].text, "symlink -> missing");
    assert!(raw_hunks.is_empty());
}
