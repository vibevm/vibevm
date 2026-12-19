#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{ChangesMode, ChangesOverlayAction, ChangesProviderState};

#[test]
fn p4b1_changes_provider_exports_exist() {
    let _ = (
        std::any::type_name::<ChangesProviderState>(),
        std::any::type_name::<ChangesMode>(),
        std::any::type_name::<ChangesOverlayAction>(),
    );
}

use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{RepoContext, git_client::CheckState};

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.name", "Test User"]);
    git(
        dir.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    fs::write(dir.path().join(".gitignore"), "target/\n").unwrap();
    git(dir.path(), &["add", ".gitignore"]);
    git(dir.path(), &["commit", "-qm", "Initial"]);
    dir
}
fn carry(root: &Path) -> ChangesProviderState {
    ChangesProviderState::for_carry(
        &RepoContext::discover(root).unwrap(),
        root,
        None,
        "source".into(),
        "target".into(),
    )
    .unwrap()
}
fn press(state: &mut ChangesProviderState, code: KeyCode) -> ChangesOverlayAction {
    state.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn focus(state: &mut ChangesProviderState, path: &str) {
    state.cursor = state
        .visible_rows()
        .iter()
        .position(|&i| state.rows[i].rel_path == path)
        .unwrap();
}
fn paint(state: &ChangesProviderState) -> String {
    paint_at(state, 180, 32)
}
fn paint_at(state: &ChangesProviderState, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    state.draw(area, &mut buffer, &Theme::default(), UiLang::En);
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}
fn folder_state(state: &ChangesProviderState) -> CheckState {
    state
        .selection
        .state_for_with_leaves("notes", true, &state.leaf_paths)
}

#[test]
fn p4b1_carry_mode_defaults_unchecked_supports_tristate_folder_and_collapsed_caches() {
    let dir = repo();
    let root = dir.path();
    fs::create_dir(root.join("notes")).unwrap();
    fs::create_dir(root.join("target")).unwrap();
    for (path, text) in [
        (".env.local", "SECRET_TOKEN=xyz-999"),
        ("notes/findings.md", "aaa"),
        ("notes/plan.md", "bbbb"),
        ("notes/scratch.txt", "cc"),
        ("target/debug.bin", "cache"),
    ] {
        fs::write(root.join(path), text).unwrap();
    }
    let mut state = carry(root);
    assert_eq!(state.selected_summary(), (0, 0, 5, 34));
    assert!(state.selected_carry_paths().is_empty());
    assert!(state.collapsed_dirs.contains("target"));
    let initial = paint_at(&state, 120, 30);
    assert!(initial.contains("[ ]"));
    assert!(!initial.contains("[x]"));
    assert!(initial.contains("▸ target/"));
    assert!(initial.contains("build cache · not carried by default · removed with the worktree"));
    focus(&mut state, "notes");
    press(&mut state, KeyCode::Char(' '));
    assert_eq!(folder_state(&state), CheckState::Checked);
    assert!(
        paint(&state)
            .lines()
            .any(|l| l.contains("[x] ▾ notes/") && l.contains("3 of 3"))
    );
    focus(&mut state, "notes/scratch.txt");
    press(&mut state, KeyCode::Insert);
    assert_eq!(folder_state(&state), CheckState::Partial);
    assert_eq!(state.selected_summary(), (2, 7, 3, 27));
    let painted = paint(&state);
    assert!(
        painted
            .lines()
            .any(|l| l.contains("[-] ▾ notes/") && l.contains("2 of 3"))
    );
    assert!(painted.contains("carried: 2 files, 7 B · left behind: 3 files, 27 B (to trash)"));
    focus(&mut state, "target");
    press(&mut state, KeyCode::Char(' '));
    assert!(
        state
            .error
            .as_deref()
            .unwrap()
            .contains("cache excluded from file carry")
    );
    assert!(!state.leaf_paths.contains(&"target".into()));
    let ChangesOverlayAction::ConfirmedCarry(paths) = press(&mut state, KeyCode::Enter) else {
        panic!("expected carry confirmation");
    };
    assert_eq!(
        paths,
        vec![
            PathBuf::from("notes/findings.md"),
            PathBuf::from("notes/plan.md")
        ]
    );
    assert!(paths.iter().all(|p| root.join(p).is_file()));
    press(&mut state, KeyCode::Char('a'));
    assert_eq!(state.selected_summary(), (4, 29, 1, 5));
    assert!(
        !state
            .selected_carry_paths()
            .contains(&PathBuf::from("target"))
    );
    press(&mut state, KeyCode::Char('n'));
    assert_eq!(state.selected_summary(), (0, 0, 5, 34));
}

#[test]
fn p4b1_diff_preview_masks_env_secrets_by_default_and_reveals_on_r() {
    let dir = repo();
    fs::write(dir.path().join(".env.local"), "SECRET_TOKEN=xyz-999").unwrap();
    let mut state = carry(dir.path());
    assert!(!state.reveal_secrets);
    focus(&mut state, ".env.local");
    press(&mut state, KeyCode::Char('d'));
    assert!(state.diff_preview.as_ref().unwrap().is_secret_masked);
    let masked = paint(&state);
    assert!(masked.contains("Hidden: the file name matches .env* · r: reveal"));
    assert!(!masked.contains("xyz-999"));
    assert_eq!(masked.matches("Hidden:").count(), 1);
    assert!(!masked.contains("Protected content") && !masked.contains("Content hidden"));
    press(&mut state, KeyCode::Char('r'));
    state.poll_diff_ready_for_test();
    assert!(state.reveal_secrets);
    assert!(paint(&state).contains("xyz-999"));
    assert!(matches!(
        press(&mut state, KeyCode::Esc),
        ChangesOverlayAction::Continue
    ));
    assert!(state.diff_preview.is_none());
    press(&mut state, KeyCode::Char('d'));
    assert!(!state.reveal_secrets);
    assert!(!paint(&state).contains("xyz-999"));
}

#[test]
fn p4b1_commit_selected_mode_commits_only_selected_preserving_unselected_edits() {
    let dir = repo();
    let root = dir.path();
    for name in ["a.txt", "b.txt"] {
        fs::write(root.join(name), "old").unwrap();
    }
    git(root, &["add", "a.txt", "b.txt"]);
    git(root, &["commit", "-qm", "Tracked files"]);
    fs::write(root.join("a.txt"), "staged").unwrap();
    git(root, &["add", "a.txt"]);
    fs::write(root.join("b.txt"), "modified").unwrap();
    fs::write(root.join("c.txt"), "untracked").unwrap();
    fs::create_dir(root.join("target")).unwrap();
    fs::write(root.join("target/cache"), "cache").unwrap();
    let mut state = ChangesProviderState::for_commit(root).unwrap();
    assert_eq!(state.selected_summary().0, 0);
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        state.error.as_deref(),
        Some("Select at least one file to commit")
    );
    focus(&mut state, "c.txt");
    press(&mut state, KeyCode::Char(' '));
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.commit_message.as_deref(), Some(""));
    press(&mut state, KeyCode::Enter);
    assert!(
        state
            .error
            .as_deref()
            .unwrap()
            .contains("must not be empty")
    );
    for c in "Add selected C".chars() {
        press(&mut state, KeyCode::Char(c));
    }
    assert!(paint(&state).contains("Commit message: Add selected C_"));
    let ChangesOverlayAction::Committed(report) = press(&mut state, KeyCode::Enter) else {
        panic!("commit failed: {:?}", state.error);
    };
    assert_eq!(report.committed_paths, vec!["c.txt"]);
    let status = git(root, &["status", "--porcelain"]);
    assert!(status.contains("M  a.txt"), "{status}");
    assert!(status.contains(" M b.txt"), "{status}");
    assert!(!status.contains("c.txt"));
    assert_eq!(git(root, &["show", "HEAD:a.txt"]), "old");
    assert_eq!(git(root, &["show", "HEAD:b.txt"]), "old");
    assert_eq!(git(root, &["show", "HEAD:c.txt"]), "untracked");
}

#[test]
fn navigation_filter_release_events_and_small_buffers_are_bounded() {
    let dir = repo();
    fs::create_dir(dir.path().join("notes")).unwrap();
    fs::write(dir.path().join("notes/a"), "a").unwrap();
    fs::write(dir.path().join("z"), "z").unwrap();
    let mut state = carry(dir.path());
    focus(&mut state, "notes");
    press(&mut state, KeyCode::Left);
    assert_eq!(state.visible_rows().len(), 2);
    press(&mut state, KeyCode::Right);
    assert_eq!(state.visible_rows().len(), 3);
    let mut release = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
    release.kind = KeyEventKind::Release;
    state.handle_key(release);
    assert_eq!(state.selected_summary().0, 0);
    press(&mut state, KeyCode::Char('/'));
    for c in "notes/a".chars() {
        press(&mut state, KeyCode::Char(c));
    }
    assert_eq!(state.visible_rows().len(), 2);
    press(&mut state, KeyCode::Enter);
    assert!(!state.filter_active);
    press(&mut state, KeyCode::Char('/'));
    press(&mut state, KeyCode::Esc);
    assert!(state.filter.is_empty());
    for width in 0..8 {
        for height in 0..8 {
            paint_at(&state, width, height);
        }
    }
    assert!(matches!(
        press(&mut state, KeyCode::Esc),
        ChangesOverlayAction::Cancelled
    ));
}

#[cfg(unix)]
#[test]
fn carry_revalidates_leaf_and_ancestor_links_at_confirmation() {
    use std::os::unix::fs::symlink;
    let dir = repo();
    fs::create_dir(dir.path().join("notes")).unwrap();
    fs::write(dir.path().join("notes/file"), "safe").unwrap();
    symlink("notes/file", dir.path().join("link")).unwrap();
    let mut state = carry(dir.path());
    press(&mut state, KeyCode::Char('a'));
    assert_eq!(
        state.selected_carry_paths(),
        vec![PathBuf::from("notes/file")]
    );
    fs::rename(dir.path().join("notes"), dir.path().join("moved")).unwrap();
    symlink("moved", dir.path().join("notes")).unwrap();
    assert!(state.selected_carry_paths().is_empty());
}

#[test]
fn polish_headers_singular_summaries_and_action_buttons() {
    let dir = repo();
    fs::write(dir.path().join("a"), "aaa").unwrap();
    fs::write(dir.path().join("b"), "bbb").unwrap();
    let mut state = carry(dir.path());
    assert!(state.branch.is_none());
    let view = paint(&state);
    assert!(
        view.lines()
            .any(|l| l.contains("File") && l.contains("Status") && l.contains("Size"))
    );
    assert!(view.contains("[ Carry none ]"));
    focus(&mut state, "a");
    press(&mut state, KeyCode::Char(' '));
    let view = paint(&state);
    assert!(view.contains("carried: 1 file, 3 B · left behind: 1 file, 3 B"));
    assert!(view.contains("[ Carry 1 file ]"));
    let mut state = ChangesProviderState::for_commit(dir.path()).unwrap();
    let branch = git(dir.path(), &["branch", "--show-current"]);
    assert_eq!(state.branch.as_deref(), Some(branch.trim()));
    assert!(paint(&state).contains(&format!("Commit selected changes · {}", branch.trim())));
    assert!(paint(&state).contains("[ Next: message ]"));
    assert!(paint_at(&state, 120, 30).contains("Enter: next · Esc: cancel"));
    focus(&mut state, "a");
    press(&mut state, KeyCode::Char(' '));
    assert!(paint(&state).contains("selected: 1 file, 3 B · uncommitted: 1 file"));
    press(&mut state, KeyCode::Enter);
    assert!(paint(&state).contains("[ Commit ]   [ Back ]"));
    let step_two = paint_at(&state, 120, 30);
    assert!(step_two.contains("Commit message:"));
    assert!(step_two.contains("Type message · Enter: commit · Esc: back"));
    assert!(!step_two.contains("Enter: next") && !step_two.contains("Enter: confirm"));
    state.branch = None;
    assert!(!paint(&state).contains("Commit selected changes ·"));
}
#[test]
fn key_file_mask_has_one_plain_notice() {
    let dir = repo();
    fs::write(dir.path().join("private.pem"), "PRIVATE KEY").unwrap();
    let mut state = carry(dir.path());
    focus(&mut state, "private.pem");
    press(&mut state, KeyCode::Char('d'));
    let view = paint(&state);
    assert!(
        view.contains("Hidden: protected secret or key file · r: reveal"),
        "{view}"
    );
    assert_eq!(view.matches("Hidden:").count(), 1);
    assert!(!view.contains("Protected content") && !view.contains("Content hidden"));
}

#[test]
fn diff_columns_keep_cell_gaps_ellipsis_and_right_aligned_sizes() {
    let dir = repo();
    let root = dir.path();
    fs::create_dir(root.join("notes")).unwrap();
    fs::create_dir(root.join("target")).unwrap();
    for (name, bytes) in [
        (".env.local", 7),
        ("notes/findings.md", 32),
        ("notes/plan.md", 7),
        ("notes/scratch.txt", 32),
        ("target/cache", 71),
    ] {
        fs::write(root.join(name), "x".repeat(bytes)).unwrap();
    }
    let mut state = carry(root);
    focus(&mut state, ".env.local");
    press(&mut state, KeyCode::Char('d'));
    state
        .rows
        .iter_mut()
        .find(|r| r.name == "plan.md")
        .unwrap()
        .status_tag = "changed".into();
    let view = paint_at(&state, 120, 30);
    // At 120 columns, the tree occupies cells 1..60; Size ends at cell 59.
    let tree: Vec<String> = view
        .lines()
        .skip(1)
        .take(state.rows.len() + 1)
        .map(|line| line.chars().skip(1).take(59).collect())
        .collect();
    assert!(tree[0].ends_with("    Size"), "{view}");
    for (line, row) in tree.iter().skip(1).zip(&state.rows) {
        let cells: Vec<_> = line.chars().collect();
        assert_eq!(cells[18], ' ', "File/Status gap: {line}");
        assert_eq!(cells[50], ' ', "Status/Size gap: {line}");
        assert!(
            line.ends_with(&format!("{:>8}", format!("{} B", row.size_bytes))),
            "{line}"
        );
    }
    assert!(tree.iter().any(|l| l.contains("findings.… new")), "{view}");
    assert!(
        tree.iter()
            .any(|l| l.contains("plan.md") && l.contains(" changed")),
        "{view}"
    );
    assert!(
        tree.iter()
            .any(|l| l.contains("notes/") && l.contains(" 3 files")),
        "{view}"
    );
    let cache = tree.iter().find(|l| l.contains("target/")).unwrap();
    assert!(
        cache.contains("… ") && cache.ends_with("    71 B"),
        "{cache}"
    );
    assert!(view.contains("Enter: confirm · Esc: cancel"));
    for width in 0..24 {
        for height in 0..8 {
            paint_at(&state, width, height);
        }
    }
}

#[test]
fn unicode_truncation_respects_wide_cells_and_combining_marks() {
    use super::render::truncate_cells;
    use ratatui_core::text::Line;
    for (value, width, expected) in [
        ("文件夹", 5, "文件…"),
        ("e\u{301}cole", 3, "e\u{301}c…"),
        ("e\u{301}cole", 2, "e\u{301}…"),
        ("界", 1, "…"),
        ("界", 0, ""),
        ("界", 2, "界"),
    ] {
        let text = truncate_cells(value, width);
        assert_eq!(text, expected);
        assert!(Line::raw(text).width() <= width);
    }
    let dir = repo();
    fs::write(dir.path().join("file"), "1234567").unwrap();
    let mut state = carry(dir.path());
    press(&mut state, KeyCode::Char('d'));
    state.rows[0].name = "文件e\u{301}文件文件文件文件".into();
    state.rows[0].status_tag = "changed".into();
    let area = Rect::new(0, 0, 120, 30);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    assert_eq!(buf[(18, 2)].symbol(), "…");
    assert_eq!(buf[(19, 2)].symbol(), " ");
    assert_eq!(buf[(20, 2)].symbol(), "c");
    assert_eq!(buf[(51, 2)].symbol(), " ");
    assert_eq!(buf[(57, 2)].symbol(), "7");
    assert_eq!(buf[(59, 2)].symbol(), "B");
}

#[test]
fn g1a_frozen_plural_files_for_and_key_probe_commit_submit_exist() {
    assert_eq!(super::plural_files_for(1, UiLang::Ru), "1 файл");
    assert_eq!(super::plural_files_for(2, UiLang::Ru), "2 файла");
    assert_eq!(super::plural_files_for(5, UiLang::Ru), "5 файлов");
    let probe = crate::commands::tree::tui::settings::physical_input::TerminalKeyProbe::new();
    assert_eq!(probe.preferred_commit_submit_key(), "Ctrl+S");
}

#[test]
fn g1a_russian_plural_files_covers_all_three_forms() {
    for (n, ru) in [
        (0, "файлов"),
        (1, "файл"),
        (2, "файла"),
        (4, "файла"),
        (5, "файлов"),
        (11, "файлов"),
        (12, "файлов"),
        (14, "файлов"),
        (21, "файл"),
        (22, "файла"),
        (25, "файлов"),
        (101, "файл"),
        (111, "файлов"),
    ] {
        assert_eq!(super::plural_files_for(n, UiLang::Ru), format!("{n} {ru}"));
        assert_eq!(
            super::plural_files_for(n, UiLang::En),
            format!("{n} {}", if n == 1 { "file" } else { "files" })
        );
    }
}

fn paint_ru(state: &ChangesProviderState) -> String {
    let area = Rect::new(0, 0, 240, 32);
    let mut buffer = Buffer::empty(area);
    state.draw(area, &mut buffer, &Theme::default(), UiLang::Ru);
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}

#[test]
fn g1a_changes_overlay_renders_pure_russian_without_english_chrome() {
    let dir = repo();
    fs::write(dir.path().join(".env.local"), "SECRET_TOKEN=xyz-999").unwrap();
    fs::create_dir(dir.path().join("notes")).unwrap();
    fs::write(dir.path().join("notes/a"), "verbatim English content").unwrap();
    fs::create_dir(dir.path().join("target")).unwrap();
    fs::write(dir.path().join("target/cache"), "cache").unwrap();
    let check = |state: &ChangesProviderState| {
        let view = paint_ru(state);
        for absent in [
            "Carry files outside Git",
            "Commit selected changes",
            "File",
            "Status",
            "Size",
            "files",
            "Enter: commit",
            "Hidden:",
            "Worktree",
            "build cache",
            "untracked",
        ] {
            assert!(!view.contains(absent), "{absent}: {view}");
        }
        for expected in ["Файл", "Статус", "Размер"] {
            assert!(view.contains(expected), "{view}");
        }
        view
    };
    for mut state in [
        carry(dir.path()),
        ChangesProviderState::for_commit(dir.path()).unwrap(),
    ] {
        let view = check(&state);
        assert!(
            view.contains("[ Всё ]") && view.contains("[ Ничего ]") && view.contains("[ Отмена ]")
        );
        assert!(view.contains("3 файла"));
        focus(&mut state, ".env.local");
        press(&mut state, KeyCode::Char('d'));
        let view = check(&state);
        assert!(view.contains("Скрыто: имя файла соответствует .env* · r: показать"));
        assert!(!view.contains("xyz-999"));
        press(&mut state, KeyCode::Esc);
        focus(&mut state, "notes/a");
        press(&mut state, KeyCode::Char('d'));
        state.poll_diff_ready_for_test();
        let view = check(&state);
        assert!(view.contains("Рабочее дерево") && view.contains("verbatim English content"));
        press(&mut state, KeyCode::Esc);
        press(&mut state, KeyCode::Char(' '));
        assert!(check(&state).contains("1 файл"));
        if matches!(state.mode, ChangesMode::CommitSelected) {
            press(&mut state, KeyCode::Enter);
            let view = check(&state);
            assert!(view.contains("Сообщение коммита:") && view.contains("[ Коммит ]   [ Назад ]"));
            assert!(view.contains("введите сообщение · Enter: коммит · Esc: назад"));
            press(&mut state, KeyCode::Enter);
            assert!(check(&state).contains("Сообщение коммита не должно быть пустым"));
        }
    }
}

#[test]
fn g1a_key_probe_updates_app_commit_submit_key_label() {
    use crate::commands::workspace_tui::{
        Screen, WorkspaceApp, keyboard_modal::KeyboardModal, shell,
    };
    use ratatui_crossterm::crossterm::event::Event;
    let dir = repo();
    let mut app = WorkspaceApp::new(Screen::Files, None, dir.path().into(), None, true);
    app.keyboard_modal = Some(KeyboardModal::key_probe());
    assert_eq!(app.commit_submit_key_label(), "Ctrl+S");
    for (code, mods) in [
        (KeyCode::Enter, KeyModifiers::CONTROL),
        (
            KeyCode::Char('k'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        (KeyCode::Esc, KeyModifiers::NONE),
    ] {
        let _ = shell::handle(&Event::Key(KeyEvent::new(code, mods)), &mut app).unwrap();
        assert_eq!(app.commit_submit_key_label(), "Ctrl+Enter");
    }
    assert!(app.ctrl_shift_k_confirmed && app.keyboard_modal.is_none());
    app.keyboard_modal = Some(KeyboardModal::key_probe());
    let _ = shell::handle(
        &Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        &mut app,
    )
    .unwrap();
    assert!(app.ctrl_shift_k_confirmed && app.ctrl_enter_confirmed);
}
