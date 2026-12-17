#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::{tests_views::*, *};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use std::{path::Path, process::Command, time::Instant};
fn shell_key(a: &mut WorkspaceApp, k: K) -> Control<AppEvent> {
    shell::handle(&Event::Key(KeyEvent::new(k, KeyModifiers::NONE)), a).unwrap()
}
fn embedded() -> WorkspaceApp {
    let mut a = app(3, true);
    a.worktree_prefs.right_pane_visible = true;
    draw(&mut a, 100, 30);
    let _ = shell_key(&mut a, K::Tab);
    assert!(a.embedded_focused());
    a
}
#[test]
fn wtw2_embedded_owner_f4_and_modal_capture() {
    let mut a = embedded();
    let mut prefs = a.editor_prefs;
    prefs.prefer_external = true;
    a.set_editor_prefs_for_test(prefs);
    a.embedded_files.visible_probe_requests(&mut a.prober);
    let path = a.embedded_files.root(0).join("file");
    a.embedded_files.apply_probe_updates(
        ProbeOwner::EmbeddedLeft,
        Update::Files(vec![(path.clone(), false)], false),
    );
    a.embedded_files
        .apply_probe_updates(ProbeOwner::FilesLeft, Update::Files(Vec::new(), false));
    assert!(matches!(shell_key(&mut a, K::F(4)), Control::Quit));
    assert!(matches!(a.foreground.take(),Some(ForegroundRequest::Editor(p)) if p==path));
    assert_eq!(a.active, Screen::Worktrees);
    let _ = shell_key(&mut a, K::F(7));
    assert!(a.embedded_files.captures());
    let _ = shell_key(&mut a, K::Char('3'));
    let _ = shell::handle(&Event::Paste("д9".into()), &mut a).unwrap();
    let _ = shell::handle(
        &Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 0,
            modifiers: KeyModifiers::NONE,
        }),
        &mut a,
    )
    .unwrap();
    assert_eq!(a.active, Screen::Worktrees);
    assert!(a.embedded_focused());
    assert!(a.embedded_files.captures());
    let _ = shell_key(&mut a, K::Esc);
    let _ = shell_key(&mut a, K::F(8));
    assert!(a.embedded_files.captures());
}
#[test]
fn wtw2_compare_refusal_parent_and_busy_receiver() {
    let mut a = embedded();
    let _ = shell_key(&mut a, K::Tab);
    let _ = shell_key(&mut a, K::Char('F'));
    assert_eq!(a.active, Screen::Worktrees);
    assert!(a.flash.is_some());
    a.worktrees.select(1);
    let (tx, rx) = std::sync::mpsc::channel();
    a.files.hold_test_op(rx);
    let _ = shell_key(&mut a, K::Char('F'));
    assert_eq!(a.active, Screen::Worktrees);
    assert!(a.files.is_busy());
    tx.send(Ok("retained".into())).unwrap();
    a.probe_tick();
    assert_eq!(a.files.status, "retained");
    let _ = shell_key(&mut a, K::Char('F'));
    assert_eq!(a.active, Screen::Files);
    assert_eq!(a.files.root(1), a.worktrees.model.nodes[0].key.path);
    assert_eq!(a.files.root(0), a.worktrees.model.nodes[1].key.path);
}
// Exercise actual L1 configuration in child processes. Never change the parent test runner's environment.
#[test]
fn wtw2_toolbar_and_preferences_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "wtw2_preferences_child_writable",
        "wtw2_preferences_child_unwritable",
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", name, "--nocapture"])
            .current_dir(tmp.path())
            .env("HOME", tmp.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
#[test]
#[ignore = "invoked with disposable L1 by roundtrip witness"]
fn wtw2_preferences_child_writable() {
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, ".".into(), None, true);
    settings_screen::activate(&mut a).unwrap();
    let initial = a.worktree_prefs.color_heuristic;
    a.toggle_worktree_pref('c');
    assert_eq!(a.color_policy.color_heuristic, !initial);
    assert_eq!(
        WorkspaceApp::new(Screen::Worktrees, None, ".".into(), None, true)
            .worktree_prefs
            .color_heuristic,
        !initial
    );
    a.active = Screen::Settings;
    let mut pages = Vec::new();
    for row in 0..150 {
        let s = a.settings.as_mut().unwrap();
        if !s.mouse_select(0, row) {
            break;
        }
        s.preview_leaf();
        pages.push(s.open_page.clone());
        if s.open_page
            .as_ref()
            .is_some_and(|id| id.contains("worktrees"))
        {
            break;
        }
    }
    assert!(
        pages
            .last()
            .is_some_and(|p| p.as_ref().is_some_and(|p| p.contains("worktrees"))),
        "{pages:?}"
    );
    let settings = a.settings.as_mut().unwrap();
    settings.form_focused = true;
    let _ = settings.mouse_field(0, None);
    if !settings.has_unsaved_changes() {
        let _ = shell_key(&mut a, K::Char(' '));
    }
    assert!(a.settings.as_ref().unwrap().has_unsaved_changes());
    a.toggle_worktree_pref('z');
    assert!(a.settings.as_ref().unwrap().has_unsaved_changes());
    let save = Event::Key(KeyEvent::new(K::Char('s'), KeyModifiers::CONTROL));
    let _ = settings_screen::handle(&save, &mut a).unwrap();
    assert!(!a.settings.as_ref().unwrap().has_unsaved_changes());
    assert_eq!(a.color_policy.color_heuristic, initial);
}
#[test]
#[ignore = "invoked with deliberately unusable L1 by roundtrip witness"]
fn wtw2_preferences_child_unwritable() {
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, ".".into(), None, true);
    let l1 = crate::commands::prefs::load(&a.root).unwrap().paths.l1;
    // An obstructed atomic-write destination is unwritable even for a privileged test runner.
    let _block = tempfile::Builder::new()
        .prefix(l1.file_name().unwrap())
        .rand_bytes(0)
        .tempdir_in(l1.parent().unwrap())
        .unwrap();
    let before = a.worktree_prefs;
    a.toggle_worktree_pref('c');
    assert_eq!(a.worktree_prefs, before);
    assert!(a.flash.is_some());
}
fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Tests",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}
#[test]
fn wtw2_live_detached_corrupt_family_and_delete_guard() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    let leaf = tmp.path().join("leaf");
    git(tmp.path(), &["init", "-q", "main"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "test"]);
    git(
        &root,
        &["worktree", "add", "-q", "--detach", leaf.to_str().unwrap()],
    );
    let store = root.join(".git/vwt");
    let _store = tempfile::Builder::new()
        .prefix("vwt")
        .rand_bytes(0)
        .tempdir_in(root.join(".git"))
        .unwrap();
    let mut invalid = tempfile::NamedTempFile::new_in(&store).unwrap();
    invalid.write_all(b"{invalid").unwrap();
    invalid.persist(store.join("family.json")).unwrap();
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    a.worktree_prefs.right_pane_visible = true;
    assert!(a.refresh_worktrees(None));
    let start = Instant::now();
    while a.worktrees.model.nodes.len() != 2 {
        assert!(start.elapsed() < Duration::from_secs(8));
        a.probe_tick();
        std::thread::yield_now();
    }
    assert!(
        a.worktrees
            .model
            .nodes
            .iter()
            .any(|n| n.label.contains("detached @"))
    );
    assert_eq!(a.worktrees.model.compare_target(&leaf).unwrap(), root);
    assert!(a.worktrees.model.warning.is_some());
    // One stale family member and a live orphan cannot authorize a comparison.
    let orphan = serde_json::json!({"id":"wt1","parent_id":"wt0","git_id":"worktrees/leaf","path":leaf,"branch":"feature","created_from_oid":"0000000000000000000000000000000000000001","transfer_mode":"discovered","rainbow_slot":1,"reparented_from":null,"created_at_ms":1});
    let mut stale = orphan.clone();
    stale["id"] = "wt0".into();
    stale["git_id"] = "primary".into();
    stale["transfer_mode"] = "root".into();
    stale["rainbow_slot"] = 0.into();
    stale["path"] = tmp
        .path()
        .join("missing")
        .to_string_lossy()
        .to_string()
        .into();
    stale["parent_id"] = serde_json::Value::Null;
    let doc = serde_json::json!({"schema":1,"revision":1,"prev_sha256":null,"next_id":2,"nodes":{"wt1":orphan,"wt0":stale},"pending":{}});
    let mut f = tempfile::NamedTempFile::new_in(&store).unwrap();
    serde_json::to_writer(&mut f, &doc).unwrap();
    f.persist(store.join("family.json")).unwrap();
    assert!(a.refresh_worktrees(None));
    let start = Instant::now();
    while !a
        .worktrees
        .model
        .nodes
        .iter()
        .any(|n| n.key.family_id.as_deref() == Some("wt1"))
    {
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{:?}",
            a.worktrees.model.warning
        );
        a.probe_tick();
        std::thread::yield_now();
    }
    assert_eq!(a.worktrees.model.nodes.len(), 2);
    assert_eq!(a.worktrees.model.roots.len(), 2);
    assert_eq!(a.worktrees.model.compare_target(&leaf).unwrap(), root);
    // Browse the common parent in SinglePane and select a live linked worktree (not the widget root).
    draw(&mut a, 100, 30);
    let _ = shell_key(&mut a, K::Tab);
    let _ = shell_key(&mut a, K::Backspace);
    a.embedded_files.visible_probe_requests(&mut a.prober);
    a.embedded_files.apply_probe_updates(
        ProbeOwner::EmbeddedLeft,
        Update::Files(vec![(leaf.clone(), true)], false),
    );
    let _ = shell_key(&mut a, K::F(8));
    assert!(a.embedded_files.captures());
    let _ = shell_key(&mut a, K::Left);
    let _ = shell_key(&mut a, K::Enter);
    assert!(
        a.embedded_files.is_busy(),
        "delete request should reach live guard"
    );
    let start = Instant::now();
    while a.embedded_files.is_busy() {
        assert!(start.elapsed() < Duration::from_secs(8));
        a.embedded_files.tick();
    }
    assert!(leaf.join(".git").is_file());
    assert!(!a.embedded_files.status.is_empty());
}
