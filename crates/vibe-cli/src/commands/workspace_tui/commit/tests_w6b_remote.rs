#![deny(unsafe_code)]
use super::CommitScreenState;

#[test]
fn step0_api_surface_witness() {
    let _set: fn(&mut CommitScreenState, bool) = CommitScreenState::set_ctrl_shift_k;
}

use super::tests::{fixture, git, key, render};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use std::{
    fs,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use vibe_wt::family::FamilyStore;

fn setup() -> (TempDir, TempDir, CommitScreenState) {
    let local = fixture();
    let root = local.path();
    git(root, &["restore", "--staged", "--worktree", "."]);
    fs::remove_file(root.join("new.txt")).unwrap();
    fs::remove_file(root.join(".env.local")).unwrap();
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-qb", "main"]);
    git(
        root,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    git(root, &["push", "-u", "origin", "main"]);
    fs::write(root.join("a.txt"), "local\n").unwrap();
    let mut s = CommitScreenState::default();
    s.load_sync_for_test(root);
    (local, bare, s)
}
fn advance(bare: &Path) -> String {
    let other = tempfile::tempdir().unwrap();
    let p = other.path();
    git(p, &["clone", "-q", bare.to_str().unwrap(), "."]);
    fs::write(p.join("a.txt"), "external\n").unwrap();
    git(
        p,
        &[
            "-c",
            "user.name=Other",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-am",
            "external",
        ],
    );
    git(p, &["push", "origin", "main"]);
    head(p)
}
fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}
fn observed(root: &Path, oid: &str) {
    assert_eq!(git(root, &["rev-parse", "refs/remotes/origin/main"]), oid);
    let family = FamilyStore::new(&root.join(".git")).read().unwrap();
    assert!(
        family
            .branches
            .values()
            .filter_map(|b| b.remote_cache.as_ref())
            .any(
                |c| c.tracking_ref.as_deref() == Some("refs/remotes/origin/main")
                    && c.remote_oid.as_deref() == Some(oid)
            ),
        "{family:?}"
    );
}
fn wait(s: &mut CommitScreenState, done: impl Fn(&CommitScreenState) -> bool) {
    let start = Instant::now();
    while !done(s) {
        s.poll();
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}\n{}",
            s.notice,
            view(s)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn idle(s: &mut CommitScreenState) {
    wait(s, |s| !s.busy);
}
fn view(s: &CommitScreenState) -> String {
    render(s, UiLang::En, 180, 40, "Ctrl+Enter")
}
fn press(s: &mut CommitScreenState, k: K) {
    key(s, k, M::NONE);
}
fn menu(s: &mut CommitScreenState, index: usize) {
    let at = s.menu_indices().iter().position(|i| *i == index).unwrap();
    press(s, K::F(2));
    for _ in 0..at {
        press(s, K::Down);
    }
    assert!(matches!(s.overlay, Some(Overlay::Menu(i)) if i == index));
    press(s, K::Enter);
}
fn prepare(s: &mut CommitScreenState, msg: &str) {
    s.selection.select_all(&["a.txt".into()]);
    s.message.insert(msg);
    s.focus = CommitFocus::Buttons;
}
fn shortcut(s: &mut CommitScreenState) {
    key(s, K::Char('K'), M::CONTROL | M::SHIFT);
}

#[test]
fn message_deletes_line_before_escape_then_commit_and_push() {
    let (local, bare, mut s) = setup();
    let initial = head(local.path());
    prepare(&mut s, "subject\nremove\nkeep");
    s.focus = CommitFocus::Message;
    press(&mut s, K::Up);
    shortcut(&mut s);
    assert_eq!(s.message.text(), "subject\nkeep");
    assert!(!s.push_after_commit && s.overlay.is_none());
    assert_eq!(head(local.path()), initial);
    for lang in [UiLang::En, UiLang::Ru] {
        let hint = render(&s, lang, 80, 24, "Ctrl+S");
        assert!(hint.contains("Ctrl+S/Ctrl+Enter") && hint.contains("Ctrl+Shift+K"));
    }
    press(&mut s, K::Esc);
    assert_eq!(s.focus, CommitFocus::Tree);
    shortcut(&mut s);
    idle(&mut s);
    assert_ne!(head(local.path()), initial);
    assert_eq!(head(bare.path()), initial);
    assert_focus(&s, "[ Cancel ]");
}

#[test]
fn commit_and_push_button_flow_opens_preview_and_pushes() {
    let (local, bare, mut s) = setup();
    let root = local.path();
    let narrow = render(&s, UiLang::En, 60, 24, "Ctrl+Enter");
    for text in [
        "[ ] Amend (Alt+M)",
        "[ Commit (Ctrl+Enter) ]",
        "[ Commit and Push ]",
    ] {
        assert!(narrow.contains(text), "{narrow}");
    }
    assert!(!view(&s).contains("Ctrl+Shift+K"));
    s.set_ctrl_shift_k(true);
    assert!(view(&s).contains("[ Commit and Push ] (Ctrl+Shift+K)"));
    prepare(&mut s, "button flow");
    press(&mut s, K::Right);
    press(&mut s, K::Enter);
    idle(&mut s);
    let commit = head(root);
    assert_ne!(commit, head(bare.path()));
    let screen = view(&s);
    assert_focus(&s, "[ Cancel ]");
    for label in [
        "Push · origin/main",
        "button flow",
        "[ Cancel ]    [ Push ]",
        &commit[..7],
    ] {
        assert!(screen.contains(label), "{screen}");
    }
    assert!(!s.push_after_commit);
    press(&mut s, K::Right);
    assert_focus(&s, "[ Push ]");
    press(&mut s, K::Enter);
    idle(&mut s);
    assert_eq!(head(bare.path()), commit, "{:?}", s.notice);
    observed(root, &commit);
    fs::write(root.join("a.txt"), "another\n").unwrap();
    s.load_sync_for_test(root);
    prepare(&mut s, "ordinary");
    press(&mut s, K::Left);
    press(&mut s, K::Enter);
    idle(&mut s);
    assert!(s.overlay.is_none(), "{:?}", s.notice);
    assert_ne!(head(root), commit);
    assert_eq!(head(bare.path()), commit);
}

#[test]
fn commit_and_push_hook_failure_explicitly_states_nothing_was_pushed() {
    let (local, bare, mut s) = setup();
    let root = local.path();
    let initial = head(root);
    let hook = root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\necho rejection-marker >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    prepare(&mut s, "preserved");
    shortcut(&mut s);
    idle(&mut s);
    assert!(s.hook_output_open().unwrap().contains("rejection-marker"));
    assert!(!s.push_after_commit);
    assert_eq!(s.message.text(), "preserved");
    assert_eq!(s.selection.resolve_selected_paths(&s.all_paths()).len(), 1);
    assert_eq!(head(root), initial);
    assert_eq!(head(bare.path()), initial);
    assert!(s.notice.as_deref().unwrap().contains("Nothing was pushed."));
    assert!(
        view(&s)
            .lines()
            .any(|line| line.contains("Neither commit nor push ran.") && line.contains("│"))
    );
    assert!(
        render(&s, UiLang::Ru, 180, 40, "Ctrl+Enter").contains("Коммит и отправка не выполнены.")
    );
    fs::remove_file(hook).unwrap();
    press(&mut s, K::Esc);
    assert!(view(&s).contains("Nothing was pushed."));
    assert!(render(&s, UiLang::Ru, 180, 40, "Ctrl+Enter").contains("Отправка не выполнялась."));
    key(&mut s, K::Char('m'), M::ALT);
    wait(&mut s, |s| s.amend_preview.is_some());
    for cancel in [K::Esc, K::Enter] {
        shortcut(&mut s);
        assert!(matches!(s.overlay, Some(Overlay::DangerConfirm(_))));
        assert!(s.push_after_commit);
        press(&mut s, cancel);
        assert!(!s.push_after_commit);
    }
    key(&mut s, K::Char('m'), M::ALT);
    press(&mut s, K::Enter);
    idle(&mut s);
    assert!(s.overlay.is_none());
    assert_ne!(head(root), initial);
    assert_eq!(head(bare.path()), initial);
}

#[test]
fn normal_push_defaults_to_cancel_and_force_push_lists_lost_commits() {
    let (local, bare, mut s) = setup();
    let root = local.path();
    let original = head(root);
    git(root, &["commit", "-am", "normal"]);
    menu(&mut s, 21);
    idle(&mut s);
    assert_focus(&s, "[ Cancel ]");
    assert!(view(&s).contains("[ Push ]"));
    press(&mut s, K::Esc);
    git(root, &["reset", "--soft", &original]);
    git(root, &["commit", "--amend", "-am", "replacement"]);
    let amended = head(root);
    fs::write(root.join("a.txt"), "next").unwrap();
    fs::write(root.join("src/auth.rs"), "next").unwrap();
    s.load_sync_for_test(root);
    key(&mut s, K::Char('J'), M::SHIFT);
    let second = s.cursor;
    key(&mut s, K::Char('K'), M::SHIFT);
    assert!(s.cursor < second);
    key(&mut s, K::Char('k'), M::CONTROL);
    assert_eq!(s.focus, CommitFocus::Message);
    press(&mut s, K::Esc);
    shortcut(&mut s);
    idle(&mut s);
    assert!(matches!(s.overlay, Some(Overlay::PushPreview(_))));
    press(&mut s, K::Enter);
    assert!(s.overlay.is_none());
    menu(&mut s, 21);
    idle(&mut s);
    let Some(Overlay::PushPreview(m)) = &mut s.overlay else {
        panic!("{:?}", s.notice)
    };
    m.preview.remote_url = "https://user:secret@exam\nple.org/path?token=hidden#fragment".into();
    let text = view(&s);
    assert_focus(&s, "[ Cancel ]");
    for label in [
        "DANGER ZONE · Force push with lease",
        &format!(
            "1 commit on origin will be lost: {} initial",
            &original[..7]
        ),
        "https://example.org/path",
        "[ ] I understand this rewrites remote history",
        "[ Cancel ]    [ Force push ]",
        "[ Cancel ]",
    ] {
        assert!(text.contains(label), "{text}");
    }
    for secret in [
        "secret",
        "hidden",
        "fragment",
        "Expected remote commit:",
        &original,
    ] {
        assert!(!text.contains(secret));
    }
    press(&mut s, K::Right);
    assert_focus(&s, "[ Cancel ]");
    let advanced = advance(bare.path());
    press(&mut s, K::Char(' '));
    press(&mut s, K::Right);
    press(&mut s, K::Enter);
    assert!(s.remote_active);
    idle(&mut s);
    assert!(
        s.notice.as_deref().unwrap().contains("Stale lease"),
        "{:?}",
        s.notice
    );
    assert_eq!(head(root), amended);
    assert_eq!(head(bare.path()), advanced);
}

#[test]
fn fetch_pull_conflict_and_esc_cancel_retry() {
    let (local, bare, mut s) = setup();
    let root = local.path();
    git(root, &["commit", "-am", "mine"]);
    let advanced = advance(bare.path());
    let reads = s.cancel.clone();
    menu(&mut s, 18);
    let cancelled = s.remote_cancel.clone();
    press(&mut s, K::Esc);
    assert!(cancelled.load(Ordering::Acquire));
    assert!(!reads.load(Ordering::Acquire));
    assert_eq!(s.notice.as_deref(), Some("Cancelling remote operation…"));
    idle(&mut s);
    assert!(!s.remote_active);
    assert!(!s.cancel.load(Ordering::Acquire));
    menu(&mut s, 18);
    assert!(!Arc::ptr_eq(&cancelled, &s.remote_cancel));
    assert!(!s.remote_cancel.load(Ordering::Acquire));
    idle(&mut s);
    assert_eq!(s.notice.as_deref(), Some("Fetched origin"));
    observed(root, &advanced);
    menu(&mut s, 19);
    idle(&mut s);
    assert!(
        s.notice.as_deref().unwrap().starts_with("Pull stopped"),
        "{:?}",
        s.notice
    );
    wait(&mut s, |s| {
        s.snapshot
            .as_ref()
            .is_some_and(|snap| conflict_paths(&snap.repo).contains("a.txt"))
    });
    let text = view(&s);
    assert!(
        text.contains("Conflicts") && text.contains("a.txt"),
        "{text}"
    );
}

#[test]
fn wt0_place_label_replaces_default_main_branch_label_while_keeping_custom_labels() {
    let (local, _bare, mut s) = setup();
    let root = local.path();
    menu(&mut s, 18);
    idle(&mut s);
    let family = FamilyStore::new(&root.join(".git")).read().unwrap();
    assert_eq!(family.places["wt0"].label, "main");
    git(root, &["switch", "-c", "feat/sync"]);
    s.load_sync_for_test(root);
    assert_eq!(s.snapshot.as_ref().unwrap().place_label, "wt0");
    assert!(view(&s).contains("wt0 : feat/sync"));
    assert!(!view(&s).contains("main : feat/sync"));
    s.snapshot.as_mut().unwrap().place_label = "Auth worktree".into();
    assert!(view(&s).contains("Auth worktree : feat/sync"));
}

#[test]
fn commit_and_push_buttons_dimmed_and_disabled_during_conflicts() {
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let (local, bare, mut s) = setup();
    git(local.path(), &["commit", "-am", "mine"]);
    advance(bare.path());
    menu(&mut s, 19);
    idle(&mut s);
    wait(&mut s, |s| s.conflict_active());
    prepare(&mut s, "blocked");
    let theme = Theme::default();
    let area = Rect::new(0, 0, 180, 40);
    let mut buffer = Buffer::empty(area);
    s.draw(area, &mut buffer, &theme, UiLang::En, "Ctrl+Enter");
    let text = view(&s);
    for label in ["[ Commit (", "[ Commit and Push ]"] {
        let (y, row) = text
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains(label))
            .unwrap();
        let x = row.split_once(label).unwrap().0.chars().count();
        assert_eq!(Some(buffer[(x as u16, y as u16)].fg), theme.dim().fg);
        assert_eq!(
            s.disabled_reason(UiLang::En),
            Some("Resolve conflicts before committing")
        );
        press(&mut s, K::Enter);
        assert!(!s.busy);
        s.snapshot.as_mut().unwrap().repo.conflicts.in_progress = None;
        press(&mut s, K::Right);
    }
}

#[test]
fn remote_diagnostics_are_actionable_and_do_not_echo_credentials() {
    for (reason, hint) in [
        ("authentication failed", "ssh-agent"),
        ("Permission denied", "credential helper"),
        ("offline", "Offline"),
        ("non-fast-forward", "Pull first, then push"),
        ("timed out", "unreachable"),
        ("repository not found", "Repository not found"),
    ] {
        let message = remote_modal::remote_reason(&format!("{reason}: https://secret@host"));
        assert!(message.contains(hint) && !message.contains("secret"));
    }
}

#[test]
fn step0_wave6c_commit_closing_witness() {
    let _msg: fn(&str, super::UiLang) -> String = super::modals::commit_hook_no_push_status;
}

fn assert_focus(s: &CommitScreenState, label: &str) {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let area = Rect::new(0, 0, 180, 40);
    for tier in [Tier::T0, Tier::T3] {
        let mut buf = Buffer::empty(area);
        s.draw_overlay(
            area,
            &mut buf,
            &Theme::new(PaletteName::RosePine, tier),
            UiLang::En,
        );
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(label));
        assert_eq!(text.contains(&format!("> {label}")), tier == Tier::T0);
    }
}
