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
    let initial = paint(&state);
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
    focus(&mut state, "a");
    press(&mut state, KeyCode::Char(' '));
    assert!(paint(&state).contains("selected: 1 file, 3 B · uncommitted: 1 file"));
    press(&mut state, KeyCode::Enter);
    assert!(paint(&state).contains("[ Commit ]   [ Back ]"));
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
