use super::{CommitDiffMode, CommitScreenState};
use crate::commands::tg_i18n::UiLang;

#[test]
fn g2a_frozen_commit_w2_diff_mode_and_keybar_phrasing() {
    let state = CommitScreenState::default();
    assert_eq!(state.diff_mode(), CommitDiffMode::Unified);
    assert!(
        state
            .ctrl_z_hint(UiLang::En)
            .contains("Undo last operation")
    );
    assert!(state.ctrl_z_hint(UiLang::Ru).contains("Отменить операцию"));
}

use super::tests::{fixture, git, key, render};
use super::{Command, CommitFocus, Mutation, Overlay, Reply, execute, load};
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{fs, path::Path};
use vibe_wt::git_client::{ChangelistStore, DiffLineKind, RemoteAheadBehind};

fn draw_diff(state: &CommitScreenState, width: u16) -> String {
    let area = Rect::new(0, 0, width, 24);
    let mut buffer = Buffer::empty(area);
    state.draw_diff(area, &mut buffer, &Theme::default(), UiLang::En, false);
    buffer_text(&buffer, area)
}
fn buffer_text(buffer: &Buffer, area: Rect) -> String {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}
fn select(state: &mut CommitScreenState, path: &str) {
    state.collapsed.clear();
    state.cursor = state
        .rows()
        .iter()
        .position(|r| r.path.as_deref() == Some(path))
        .unwrap();
    let Reply::Diff(_, _, diff) = execute(
        state.root.as_deref().unwrap(),
        Command::LoadDiff {
            rel_path: path.into(),
            reveal_secrets: false,
        },
    )
    .unwrap() else {
        panic!()
    };
    state.diff = Some(diff);
    state.diff_path = Some(path.into());
}

#[test]
fn g2a_remarks_1_to_9_en_and_ru_rendering() {
    let dir = fixture();
    let root = dir.path();
    git(root, &["mv", "src/auth.rs", "src/new.rs"]);
    // Keep rename content identical to HEAD for deterministic rename detection.
    fs::write(root.join("src/new.rs"), "base\n").unwrap();
    git(root, &["add", "src/new.rs"]);
    fs::write(root.join("src/added.rs"), "added\n").unwrap();
    git(root, &["add", "src/added.rs"]);
    let store = ChangelistStore::new(root.join(".git"));
    let auth = store.create("wt0", "Auth").unwrap();
    store
        .move_paths(
            "wt0",
            &auth.id,
            &["src/new.rs".into(), "src/added.rs".into()],
        )
        .unwrap();
    store
        .move_paths(
            "wt0",
            vibe_wt::git_client::DEFAULT_CHANGELIST_ID,
            &["a.txt".into()],
        )
        .unwrap();
    store.set_active("wt0", &auth.id).unwrap();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(root);
    select(&mut state, "a.txt");
    state.collapsed.insert("untracked".into());
    let snapshot = state.snapshot.as_mut().unwrap();
    snapshot.place_id = "wt1".into();
    snapshot.place_label.clear();
    snapshot.repo.branch = Some("feat/auth".into());
    snapshot.merge_target = Some("refs/heads/main".into());
    snapshot.target_counts = Some((2, 1));
    snapshot.remote = Some(RemoteAheadBehind {
        tracking_ref: "refs/remotes/origin/feat/auth".into(),
        ahead: 1,
        behind: 0,
    });
    let theme = Theme::default();
    for lang in [UiLang::En, UiLang::Ru] {
        let text = render(&state, lang, 120, 36, "Ctrl+S");
        for expected in [
            "M a.txt",
            "A added.rs",
            "R auth.rs → new.rs",
            lang.tr("Auth · active (2 files)", "Auth · активный (2 файла)"),
            lang.tr("Changes (1 file)", "Изменения (1 файл)"),
            lang.tr("HEAD → working files", "HEAD → рабочие файлы"),
            lang.tr("Undo last operation", "Отменить операцию"),
        ] {
            assert!(text.contains(expected), "missing {expected}: {text}");
        }
        for metadata in ["diff --git", "index ", "--- a/", "+++ b/"] {
            assert!(!text.contains(metadata), "{text}");
        }
        assert!(text.contains("   1 "), "{text}");
        assert!(text.contains("▾") && text.contains("▸"));
        assert!(!text.contains('*'));
        let shelf = text
            .lines()
            .find(|line| line.contains(lang.tr("Shelf (0)", "Полка (0)")))
            .unwrap();
        assert!(!shelf.contains('▸') && !shelf.contains('>'));
        assert!(text.contains(lang.tr(
            "into main: 2 ahead, 1 behind · origin: 1 to push, 0 to pull",
            "в main: 2 впереди, 1 позади · origin: 1 к отправке, 0 к получению"
        )));
        assert!(
            state
                .context_line(60, &theme, lang)
                .contains("→ main ↑2 ↓1 ☁ ↑1 ↓0")
        );
        if lang == UiLang::Ru {
            assert!(text.contains("Пробел: отметить"));
        }
        state.focus_message();
        assert!(
            render(&state, lang, 120, 36, "Ctrl+S")
                .contains(lang.tr("Undo typing", "Отменить ввод"))
        );
        state.focus = CommitFocus::Tree;
    }
    let area = Rect::new(0, 0, 120, 36);
    let mut buffer = Buffer::empty(area);
    state.draw(
        area,
        &mut buffer,
        &Theme::new(PaletteName::RosePine, Tier::T0),
        UiLang::En,
        "Ctrl+S",
    );
    let ascii = buffer_text(&buffer, area);
    assert!(ascii.contains("v Changes") && ascii.contains("> Unversioned"));
    assert!(ascii.contains("R auth.rs -> new.rs") && ascii.contains("HEAD -> working files"));
    let long = "a_very_long_filename_that_requires_truncation.rs";
    let snapshot = state.snapshot.as_mut().unwrap();
    snapshot
        .repo
        .changes
        .entries
        .iter_mut()
        .find(|e| e.rel_path == "a.txt")
        .unwrap()
        .rel_path = long.into();
    for list in &mut snapshot.lists.lists {
        for path in &mut list.paths {
            if path == "a.txt" {
                *path = long.into();
            }
        }
    }
    let narrow = render(&state, UiLang::En, 80, 24, "Ctrl+S");
    let row = narrow.lines().find(|line| line.contains("a_very")).unwrap();
    assert!(
        row.contains("… [P]") && narrow.contains("[P] Partly staged outside vwt"),
        "{narrow}"
    );
    assert_eq!(state.message_height(34), 7);
    state.message.set_lines(vec!["body".into(); 30]);
    assert_eq!(state.message_height(34), 11);
    assert!(state.message_height(20) >= 7);
}

#[test]
fn g2a_side_by_side_diff_threshold_72_and_hunk_file_nav() {
    let dir = fixture();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    state.focus = CommitFocus::Diff;
    let diff = state.diff.as_mut().unwrap();
    let mut hunk = diff.hunks.last().unwrap().clone();
    hunk.header = "@@ -10,1 +10,1 @@".into();
    hunk.lines.retain(|l| l.kind != DiffLineKind::Header);
    diff.hunks.push(hunk);
    key(&mut state, K::Char('v'), M::NONE);
    assert_eq!(state.diff_mode(), CommitDiffMode::SideBySide);
    assert!(draw_diff(&state, 71).contains("Unified (narrow <72)"));
    let wide = draw_diff(&state, 72);
    assert!(
        !wide.contains("narrow <72") && wide.contains(" │ "),
        "{wide}"
    );
    let (_, jumps) = state.diff_rows(72, &Theme::default(), UiLang::En);
    assert!(jumps.len() >= 2);
    for (code, modifiers, expected) in [
        (K::Char(']'), M::NONE, jumps[0]),
        (K::F(7), M::NONE, jumps[1]),
        (K::F(7), M::SHIFT, jumps[0]),
    ] {
        key(&mut state, code, modifiers);
        assert_eq!(state.diff_scroll, expected);
    }
    state.diff_scroll = jumps[1];
    key(&mut state, K::Char('['), M::NONE);
    assert_eq!(state.diff_scroll, jumps[0]);
    let old = state.current_path();
    key(&mut state, K::Char('J'), M::SHIFT);
    assert_ne!(state.current_path(), old);
    assert_eq!(state.focus(), CommitFocus::Diff);
    key(&mut state, K::Char('K'), M::SHIFT);
    assert_eq!(state.current_path(), old);
    key(&mut state, K::Down, M::ALT);
    assert_ne!(state.current_path(), old);
    key(&mut state, K::Up, M::ALT);
    assert_eq!(state.current_path(), old);
    state.focus = CommitFocus::Tree;
    key(&mut state, K::F(7), M::NONE);
    assert!(matches!(state.overlay, Some(Overlay::New(_))));
    state.overlay = None;
    select(&mut state, "a.txt");
    let diff = state.diff.as_mut().unwrap();
    let line = diff
        .hunks
        .iter_mut()
        .flat_map(|h| &mut h.lines)
        .find(|l| l.kind == DiffLineKind::Added)
        .unwrap();
    line.text = "+++ ordinary code".into();
    state.diff_mode = CommitDiffMode::Unified;
    assert!(draw_diff(&state, 72).contains("+++ ordinary code"));
}

fn wait(state: &mut CommitScreenState) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        state.poll();
        if !state.busy && state.pending.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("worker timeout");
}
fn ignore(root: &Path, path: &str, local_exclude: bool) -> vibe_wt::WtResult<Reply> {
    execute(
        root,
        Command::Mutate {
            place: "wt0".into(),
            operation: Mutation::AddIgnore {
                path: path.into(),
                local_exclude,
            },
        },
    )
}
#[test]
fn g2a_message_history_picker_and_f2_gitignore_actions() {
    let dir = fixture();
    let root = dir.path();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(root);
    state.focus_message();
    key(&mut state, K::Char('h'), M::ALT);
    assert!(matches!(state.overlay, Some(Overlay::History(0))));
    assert!(render(&state, UiLang::En, 120, 36, "Ctrl+S").contains("initial"));
    key(&mut state, K::Enter, M::NONE);
    assert_eq!(state.message.text(), "initial");
    key(&mut state, K::Char('z'), M::CONTROL);
    assert_eq!(state.message.text(), "");
    state.session_messages = vec!["session message".into()];
    state.snapshot = Some(load(root).unwrap());
    assert_eq!(state.history()[0], "session message");
    key(&mut state, K::Char('h'), M::ALT);
    assert!(render(&state, UiLang::Ru, 120, 36, "Ctrl+S").contains("История сообщений"));
    key(&mut state, K::Down, M::NONE);
    assert!(matches!(state.overlay, Some(Overlay::History(1))));
    key(&mut state, K::Up, M::NONE);
    assert!(matches!(state.overlay, Some(Overlay::History(0))));
    key(&mut state, K::Esc, M::NONE);
    assert!(state.overlay.is_none());
    state.focus = CommitFocus::Tree;
    select(&mut state, "new.txt");
    key(&mut state, K::Char('i'), M::NONE);
    assert!(matches!(state.overlay, Some(Overlay::Properties(_))));
    key(&mut state, K::Esc, M::NONE);
    key(&mut state, K::F(2), M::NONE);
    assert!(render(&state, UiLang::En, 120, 36, "Ctrl+S").contains("Add to .gitignore"));
    for _ in 0..6 {
        key(&mut state, K::Down, M::NONE);
    }
    assert!(matches!(state.overlay, Some(Overlay::Menu(8))));
    state.handle(
        &Event::Key(KeyEvent::new(K::Enter, M::NONE)),
        true,
        UiLang::En,
    );
    assert!(!root.join(".gitignore").exists());
    assert!(state.notice.as_deref().unwrap().contains("inspection only"));
    state.overlay = Some(Overlay::Menu(8));
    key(&mut state, K::Enter, M::NONE);
    wait(&mut state);
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).unwrap(),
        "/new.txt\n"
    );
    let literal = "!#wild*?[x] ";
    fs::write(root.join(literal), "literal").unwrap();
    ignore(root, literal, false).unwrap();
    ignore(root, literal, false).unwrap();
    let text = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert_eq!(text.matches("/\\!\\#wild\\*\\?\\[x\\]\\ ").count(), 1);
    assert_eq!(git(root, &["check-ignore", literal]), literal.trim_end());
    fs::write(root.join("exclude-me"), "local").unwrap();
    state.load_sync_for_test(root);
    select(&mut state, "exclude-me");
    key(&mut state, K::F(9), M::NONE);
    for _ in 0..7 {
        key(&mut state, K::Down, M::NONE);
    }
    assert!(matches!(state.overlay, Some(Overlay::Menu(9))));
    key(&mut state, K::Enter, M::NONE);
    wait(&mut state);
    assert!(
        fs::read_to_string(root.join(".git/info/exclude"))
            .unwrap()
            .contains("/exclude-me\n")
    );
    assert!(ignore(root, "bad\nname", false).is_err());
    assert!(ignore(root, "bad\rname", true).is_err());
    assert!(ignore(root, "../escape", false).is_err());
    let linked = tempfile::tempdir().unwrap();
    git(
        root,
        &[
            "worktree",
            "add",
            "-qb",
            "linked-w2",
            linked.path().to_str().unwrap(),
        ],
    );
    fs::write(linked.path().join("local-only"), "local").unwrap();
    ignore(linked.path(), "local-only", true).unwrap();
    assert!(
        fs::read_to_string(root.join(".git/info/exclude"))
            .unwrap()
            .contains("/local-only\n")
    );
    assert!(!linked.path().join(".gitignore").exists());
    ignore(linked.path(), "linked-only", false).unwrap();
    assert_eq!(
        fs::read_to_string(linked.path().join(".gitignore")).unwrap(),
        "/linked-only\n"
    );
    assert!(
        !fs::read_to_string(root.join(".gitignore"))
            .unwrap()
            .contains("linked-only")
    );
    let unborn = tempfile::tempdir().unwrap();
    git(unborn.path(), &["init", "-qb", "main"]);
    assert!(load(unborn.path()).unwrap().recent_messages.is_empty());
    #[cfg(unix)]
    {
        fs::remove_file(root.join(".gitignore")).unwrap();
        std::os::unix::fs::symlink(root.join("a.txt"), root.join(".gitignore")).unwrap();
        assert!(ignore(root, "blocked", false).is_err());
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "working\n");
    }
}

#[test]
fn shifted_jk_type_in_message_and_jump_in_tree() {
    let dir = fixture();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    let first = state.current_path();
    state.focus = CommitFocus::Message;
    key(&mut state, K::Char('J'), M::SHIFT);
    key(&mut state, K::Char('K'), M::SHIFT);
    assert_eq!(state.message.text(), "JK");
    state.focus = CommitFocus::Tree;
    key(&mut state, K::Char('J'), M::SHIFT);
    assert_ne!(state.current_path(), first);
    key(&mut state, K::Char('K'), M::SHIFT);
    assert_eq!(state.current_path(), first);
}

#[test]
fn backtab_wraps_focus_with_or_without_shift() {
    for mods in [M::NONE, M::SHIFT] {
        let mut state = CommitScreenState::default();
        state.focus = CommitFocus::Tree;
        key(&mut state, K::BackTab, mods);
        assert_eq!(state.focus(), CommitFocus::Buttons);
    }
}
