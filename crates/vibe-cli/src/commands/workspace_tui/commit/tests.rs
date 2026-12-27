#![deny(unsafe_code)]
use super::{CommitFocus, CommitGrouping, CommitScreenState};
use crate::commands::tg_i18n::UiLang;

#[test]
fn g1b_frozen_commit_screen_types_and_ctrl_z_hint_exist() {
    let state = CommitScreenState::default();
    assert_eq!(state.focus(), CommitFocus::Tree);
    assert_eq!(state.grouping(), CommitGrouping::Directory);
    let tree_hint = state.ctrl_z_hint(UiLang::En);
    assert!(tree_hint.contains("Undo"));
}

use super::super::{Purpose, Screen, WorkspaceApp, shell};
use super::*;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{collections::BTreeMap, fs, process::Command as Process};
use vibe_wt::git_client::ChangelistStore;

pub(super) fn git(root: &Path, args: &[&str]) -> String {
    let out = Process::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().into()
}
pub(super) fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-qb", "main"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@example.invalid"]);
    git(root, &["config", "commit.gpgsign", "false"]);
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("a.txt"), "base\n").unwrap();
    fs::write(root.join("src/auth.rs"), "base\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "initial"]);
    fs::write(root.join("a.txt"), "staged\n").unwrap();
    git(root, &["add", "a.txt"]);
    fs::write(root.join("a.txt"), "working\n").unwrap();
    fs::write(root.join("src/auth.rs"), "modified\n").unwrap();
    fs::write(root.join("new.txt"), "new\n").unwrap();
    fs::write(root.join(".env.local"), "TOKEN=never-show-this\n").unwrap();
    vibe_wt::config::save_git_settings(&root.join(".git"), Some(CommitMode::Changelists)).unwrap();
    dir
}
pub(super) fn render(
    state: &CommitScreenState,
    lang: UiLang,
    width: u16,
    height: u16,
    key: &str,
) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    state.draw(area, &mut buffer, &Theme::default(), lang, key);
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}
fn event(code: K, modifiers: M) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}
pub(super) fn key(state: &mut CommitScreenState, code: K, modifiers: M) -> CommitAction {
    state.handle(&event(code, modifiers), false, UiLang::En)
}
fn screen_key(app: &mut WorkspaceApp, code: K, modifiers: M) {
    let _ = shell::handle(&event(code, modifiers), app).unwrap();
}
fn compact(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn metadata(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn scan(root: &Path, dir: &Path, map: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            let relative = p.strip_prefix(root).unwrap().to_owned();
            if p.is_dir() {
                map.insert(relative, vec![]);
                scan(root, &p, map);
            } else {
                map.insert(relative, fs::read(p).unwrap());
            }
        }
    }
    let mut map = BTreeMap::new();
    scan(root, root, &mut map);
    map
}
#[test]
fn g1b_commit_screen_renders_en_and_ru_with_changelists_collapsed_unversioned_and_mm() {
    let dir = fixture();
    let store = ChangelistStore::new(dir.path().join(".git"));
    let auth = store.create("wt0", "Auth").unwrap();
    store
        .move_paths("wt0", &auth.id, &["src/auth.rs".into()])
        .unwrap();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    for (lang, warning) in [
        (
            UiLang::En,
            "Partially staged outside vwt. Unrelated staged edits are preserved; conflicting edits block the commit.",
        ),
        (
            UiLang::Ru,
            "Часть изменений проиндексирована вне vwt. Коммит сохранит другие правки в индексе и остановится при конфликте.",
        ),
    ] {
        let text = render(&state, lang, 120, 36, "Ctrl+S");
        assert!(text.contains("wt0 : main"), "{text}");
        assert!(text.contains("Auth"), "{text}");
        assert!(text.contains(lang.tr("Changes", "Изменения")), "{text}");
        assert!(
            text.contains(lang.tr("▸ Untracked", "▸ Неотслеживаемые")),
            "{text}"
        );
        assert!(!text.contains("new.txt") && !text.contains(".env.local"));
        let diff_text = text
            .lines()
            .map(|line| line.chars().skip(46).take(73).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(compact(&diff_text).contains(warning), "{text}");
        assert!(!text.contains("MM: "), "{text}");
        assert!(
            text.contains(lang.tr("Untracked (2)", "Неотслеживаемые (2)")),
            "{text}"
        );
        if lang == UiLang::Ru {
            for forbidden in [
                "Commit selected",
                "Untracked",
                "Changes",
                "Select files",
                "Default",
            ] {
                assert!(!text.contains(forbidden), "{text}");
            }
        }
    }
    for (n, expected) in [
        (1, "1 файл"),
        (2, "2 файла"),
        (5, "5 файлов"),
        (11, "11 файлов"),
        (21, "21 файл"),
    ] {
        assert_eq!(
            super::super::changes::plural_files_for(n, UiLang::Ru),
            expected
        );
    }
    state.collapsed.remove("untracked");
    state.cursor = state
        .rows()
        .iter()
        .position(|r| r.path.as_deref() == Some(".env.local"))
        .unwrap();
    let Reply::Diff(_, _, diff) = execute(
        dir.path(),
        Command::LoadDiff {
            rel_path: ".env.local".into(),
            reveal_secrets: false,
        },
    )
    .unwrap() else {
        panic!()
    };
    assert!(diff.is_secret_masked);
    state.diff = Some(diff);
    state.diff_path = Some(".env.local".into());
    assert!(!render(&state, UiLang::En, 120, 36, "Ctrl+S").contains("never-show-this"));
}
#[test]
fn g1b_commit_narrow_layout_and_dynamic_ctrl_z_hint_and_keyprobe_button() {
    let dir = fixture();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    let text = render(&state, UiLang::En, 60, 24, "Ctrl+S");
    assert!(
        text.contains("Tab: switch slot") && !text.contains("HEAD..Worktree"),
        "{text}"
    );
    assert!(text.contains("Ctrl+Z: Undo last operation"));
    key(&mut state, K::Char('k'), M::CONTROL);
    key(&mut state, K::Char('ж'), M::NONE);
    key(&mut state, K::Enter, M::NONE);
    state.handle(&Event::Paste("body\nlast".into()), false, UiLang::En);
    assert_eq!(state.message.text(), "ж\nbody\nlast");
    key(&mut state, K::Char('z'), M::CONTROL);
    assert_eq!(state.message.text(), "ж\n");
    key(&mut state, K::Char('z'), M::CONTROL);
    assert_eq!(state.message.text(), "ж");
    let text = render(&state, UiLang::En, 60, 24, "Ctrl+Enter");
    assert!(text.contains("Ctrl+Z: Undo typing") && text.contains("[ Commit (Ctrl+Enter) ]"));
    assert!(render(&state, UiLang::En, 60, 24, "Ctrl+S").contains("[ Commit (Ctrl+S) ]"));
    let mut app = WorkspaceApp::new(Screen::Commit, None, dir.path().into(), None, true);
    app.ctrl_enter_confirmed = true;
    assert_eq!(app.commit_submit_key_label(), "Ctrl+Enter");
    for ch in ['3', '?'] {
        key(&mut state, K::Char(ch), M::NONE);
    }
    assert!(state.message.text().contains("3?"));
    assert!(state.captures());
}
#[test]
fn g1b_ctrl_k_cross_tab_return_stack_and_f4_files_roundtrip() {
    let dir = fixture();
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, dir.path().into(), None, true);
    app.lang = UiLang::En;
    screen_key(&mut app, K::Char('k'), M::CONTROL);
    assert_eq!(app.active, Screen::Commit);
    screen_key(&mut app, K::Char('k'), M::CONTROL);
    assert_eq!(app.commit.focus(), CommitFocus::Message);
    assert!(app.commit.captures());
    for ch in ['3', '?'] {
        screen_key(&mut app, K::Char(ch), M::NONE);
    }
    assert_eq!(app.active, Screen::Commit);
    assert!(!app.help.open);
    screen_key(&mut app, K::Esc, M::NONE);
    screen_key(&mut app, K::Backspace, M::ALT);
    assert_eq!(app.active, Screen::Worktrees);
    screen_key(&mut app, K::Char('k'), M::CONTROL);
    app.commit.load_sync_for_test(dir.path());
    app.commit.filter = "a.txt".into();
    screen_key(&mut app, K::F(4), M::NONE);
    assert_eq!(app.active, Screen::Files);
    assert_eq!(app.active_files_cwd(), dir.path());
    screen_key(&mut app, K::Backspace, M::ALT);
    assert_eq!(app.active, Screen::Commit);
    assert_eq!(app.commit.worktree_root(), Some(dir.path()));
    assert_eq!(app.commit.filter, "a.txt");
    screen_key(&mut app, K::F(9), M::NONE);
    assert_eq!(app.active, Screen::Commit);
    assert!(matches!(app.commit.overlay, Some(Overlay::Menu(_))));
}
#[test]
fn g1b_commit_draw_uses_in_memory_state_and_load_snapshot_is_readonly_and_selector_blocks_mutations()
 {
    let dir = fixture();
    let before = metadata(&dir.path().join(".git"));
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    assert_eq!(before, metadata(&dir.path().join(".git")));
    for name in [
        "shelves.lock",
        "shelves",
        "changelists.json",
        "changelists.lock",
        "logs/commands.jsonl",
    ] {
        assert!(!dir.path().join(".git/vwt").join(name).exists());
    }
    let rendered = render(&state, UiLang::En, 120, 36, "Ctrl+S");
    state.root = Some(dir.path().join("does-not-exist"));
    assert_eq!(rendered, render(&state, UiLang::En, 120, 36, "Ctrl+S"));
    for forbidden in ["std::fs", "std::process", "RepoContext"] {
        assert!(!include_str!("render.rs").contains(forbidden));
    }
    state.root = Some(dir.path().into());
    for (code, modifiers) in [
        (K::Char('s'), M::CONTROL),
        (K::F(7), M::NONE),
        (K::F(6), M::NONE),
        (K::Char('z'), M::CONTROL),
    ] {
        assert!(matches!(
            state.handle(&event(code, modifiers), true, UiLang::En),
            CommitAction::Handled
        ));
        assert!(state.notice.as_deref().unwrap().contains("inspection only"));
        assert!(!state.busy);
    }
    for operation in [
        Mutation::Create("blocked".into()),
        Mutation::Continue,
        Mutation::Abort,
    ] {
        state.mutate(operation, true, UiLang::En);
    }
    assert_eq!(before, metadata(&dir.path().join(".git")));
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, dir.path().into(), None, true);
    app.purpose = Purpose::SelectWorktree {
        originating_common: dir.path().join(".git"),
        selected: None,
    };
    app.active = Screen::Commit;
    app.lang = UiLang::En;
    app.commit.load_sync_for_test(dir.path());
    for (code, modifiers) in [
        (K::Char('s'), M::CONTROL),
        (K::F(7), M::NONE),
        (K::Char('z'), M::CONTROL),
    ] {
        app.flash = None;
        screen_key(&mut app, code, modifiers);
        assert!(app.flash.is_some());
        assert!(!app.commit.busy);
    }
    assert_eq!(before, metadata(&dir.path().join(".git")));
}
#[test]
fn g1b_exact_modifiers_groups_properties_and_background_commit() {
    let dir = fixture();
    git(dir.path(), &["add", "a.txt"]);
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    for (code, modifiers) in [
        (K::F(6), M::SHIFT),
        (K::F(7), M::SHIFT),
        (K::F(9), M::ALT),
        (K::Char('g'), M::ALT),
    ] {
        key(&mut state, code, modifiers);
        assert!(state.overlay.is_none());
        assert_eq!(state.grouping(), CommitGrouping::Directory);
    }
    key(&mut state, K::Char('i'), M::NONE);
    assert!(matches!(state.overlay, Some(Overlay::Properties(_))));
    assert!(render(&state, UiLang::En, 120, 36, "Ctrl+S").contains("Properties"));
    key(&mut state, K::Esc, M::NONE);
    state.cursor = 0;
    key(&mut state, K::Char(' '), M::NONE);
    assert_eq!(
        state
            .selection
            .resolve_selected_paths(&state.all_paths())
            .len(),
        2
    );
    key(&mut state, K::Char(' '), M::NONE);
    assert!(
        state
            .selection
            .resolve_selected_paths(&state.all_paths())
            .is_empty()
    );
    for expected in [
        CommitGrouping::Flat,
        CommitGrouping::Module,
        CommitGrouping::Directory,
    ] {
        key(&mut state, K::Char('g'), M::NONE);
        assert_eq!(state.grouping(), expected);
    }
    state.selection.select_all(&["a.txt".into()]);
    state.focus_message();
    state.handle(&Event::Paste("subject\n\nbody".into()), false, UiLang::En);
    key(&mut state, K::Char('s'), M::CONTROL);
    assert!(state.busy);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while state.busy && std::time::Instant::now() < deadline {
        state.poll();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!state.busy, "worker did not finish");
    assert_eq!(
        git(dir.path(), &["log", "-1", "--format=%B"]),
        "subject\n\nbody"
    );
    assert_eq!(git(dir.path(), &["show", "HEAD:a.txt"]), "working");
    assert!(git(dir.path(), &["status", "--porcelain"]).contains("src/auth.rs"));
}

impl CommitScreenState {
    #[cfg(test)]
    pub(crate) fn load_sync_for_test(&mut self, root: &Path) {
        self.root = Some(root.into());
        self.collapsed = ["untracked".into(), "shelves".into()].into();
        self.snapshot = Some(load(root).unwrap());
        self.cursor = self
            .rows()
            .iter()
            .position(|r| r.path.is_some())
            .unwrap_or(0);
        if let Some(path) = self.current_path() {
            if let Reply::Diff(_, _, diff) = execute(
                root,
                Command::LoadDiff {
                    rel_path: path.clone(),
                    reveal_secrets: false,
                },
            )
            .unwrap()
            {
                self.diff = Some(diff);
                self.diff_path = Some(path);
            }
        }
    }
}

#[test]
fn g1b_unregistered_linked_worktree_has_separate_changelists() {
    let dir = fixture();
    let primary = dir.path();
    let linked = tempfile::tempdir().unwrap();
    git(
        primary,
        &[
            "worktree",
            "add",
            "-qb",
            "linked",
            linked.path().to_str().unwrap(),
        ],
    );
    let store = ChangelistStore::new(primary.join(".git"));
    store.create("wt0", "Primary only").unwrap();
    let before = metadata(&primary.join(".git"));
    let snapshot = load(linked.path()).unwrap();
    assert_ne!(snapshot.place_id, "wt0");
    assert!(
        snapshot
            .lists
            .lists
            .iter()
            .all(|l| l.name != "Primary only")
    );
    assert_eq!(before, metadata(&primary.join(".git")));
    store.create(&snapshot.place_id, "Linked only").unwrap();
    assert!(
        load(linked.path())
            .unwrap()
            .lists
            .lists
            .iter()
            .any(|l| l.name == "Linked only")
    );
    assert!(
        load(primary)
            .unwrap()
            .lists
            .lists
            .iter()
            .all(|l| l.name != "Linked only")
    );
}

#[test]
fn g1c_visual_labels_preserve_token_text_and_clean_context() {
    let dir = fixture();
    fs::write(
        dir.path().join("src/token.rs"),
        "let token = refresh_token;\n",
    )
    .unwrap();
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(dir.path());
    state.grouping = CommitGrouping::Flat;
    state.collapsed.remove("untracked");
    state
        .message
        .set_lines(vec!["Reject expired refresh tokens.".into()]);
    let snapshot = state.snapshot.as_mut().unwrap();
    snapshot.place_id = "wt1".into();
    snapshot.repo.branch = Some("feat/auth".into());
    snapshot.place_label = "feat/auth".into();
    snapshot.merge_target = Some("refs/heads/main".into());
    let Reply::Diff(_, _, diff) = execute(
        dir.path(),
        Command::LoadDiff {
            rel_path: "src/token.rs".into(),
            reveal_secrets: false,
        },
    )
    .unwrap() else {
        panic!()
    };
    state.diff = Some(diff);
    state.diff_path = Some("src/token.rs".into());
    for lang in [UiLang::En, UiLang::Ru] {
        let text = render(&state, lang, 160, 36, "Ctrl+S");
        assert!(
            text.contains(lang.tr(
                "wt1 : feat/auth · mode: changelists · into main",
                "wt1 : feat/auth · режим: списки · в main"
            )),
            "{text}"
        );
        assert!(!text.contains("refs/heads/") && !text.contains("feat/auth : feat/auth"));
        for expected in [
            "src/token.rs",
            "Reject expired refresh tokens.",
            "let token = refresh_token;",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert!(!text.contains("[redacted]"), "{text}");
        assert!(text.contains(lang.tr("Diff · src/token.rs", "Различия · src/token.rs")));
        assert!(!text.contains("HEAD.."));
        assert_eq!(
            text.matches("src/token.rs").count(),
            2,
            "tree and title only: {text}"
        );
        let shelf = text
            .lines()
            .find(|line| line.contains(lang.tr("Shelf (0)", "Полка (0)")))
            .unwrap();
        assert!(!shelf.contains("[ ]"), "{shelf}");
        assert!(
            text.contains(lang.tr("Untracked (3)", "Неотслеживаемые (3)")),
            "{text}"
        );
        assert!(!text.contains("files 3 files") && !text.contains("файлы 3 файла"));
        assert!(
            text.contains(lang.tr("a.txt · partially staged", "a.txt · часть в индексе")),
            "{text}"
        );
        state.focus = CommitFocus::Diff;
        let narrow = render(&state, lang, 60, 24, "Ctrl+S");
        assert!(
            narrow.contains(lang.tr("Diff · src/token.rs", "Различия · src/token.rs")),
            "{narrow}"
        );
        assert!(
            narrow.contains(lang.tr("Tab: switch slot", "Tab: сменить слот")),
            "{narrow}"
        );
    }
    state.snapshot.as_mut().unwrap().place_label.clear();
    assert!(render(&state, UiLang::En, 160, 36, "Ctrl+S").contains("wt1 : feat/auth"));
    state.snapshot.as_mut().unwrap().place_label = "Auth worktree".into();
    assert!(render(&state, UiLang::En, 160, 36, "Ctrl+S").contains("Auth worktree : feat/auth"));
    state.diff = None;
    assert!(render(&state, UiLang::Ru, 60, 24, "Ctrl+S").contains("Различия · Tab: сменить слот"));
}

// witness: SET-GIT-SOURCE-CONTROL-VIEW-MODE
#[test]
fn source_control_preferences_govern_commit_rows() {
    super::super::prefs_effects_tests::World::run(|w| {
        let root = &w.0;
        git(root, &["init", "-qb", "main"]);
        git(root, &["config", "user.name", "Test"]);
        git(root, &["config", "user.email", "test@example.invalid"]);
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/auth.rs"), "base\n").unwrap();
        git(root, &["add", "src/auth.rs"]);
        git(root, &["commit", "-qm", "initial"]);
        fs::write(root.join("src/auth.rs"), "stage\n").unwrap();
        git(root, &["add", "src/auth.rs"]);
        fs::write(root.join("src/auth.rs"), "disk\n").unwrap();
        let (mut state, _rx) = tests_w3b::harness(root);
        for (mode, order, first) in [
            ("list", "changes-first", "unstaged"),
            ("tree", "staged-first", "staged"),
            ("flat", "changes-first", "unstaged"),
        ] {
            w.set("git.source_control_view_mode", mode);
            w.set("git.source_control_group_order", order);
            state.activate(root.into());
            let rows = state.rows();
            assert_eq!(rows[0].key, first);
            assert_eq!(
                rows.iter().any(|r| r.depth == 1 && r.label == "src"),
                mode == "tree"
            );
            assert_eq!(
                rows.iter().any(|r| r.label == "src/auth.rs"),
                mode != "tree"
            );
            let screen = render(&state, UiLang::En, 160, 36, "Ctrl+S");
            assert_eq!(screen.contains("src/auth.rs"), mode != "tree", "{screen}");
            assert!(screen.contains("auth.rs"), "{screen}");
        }
    });
}
