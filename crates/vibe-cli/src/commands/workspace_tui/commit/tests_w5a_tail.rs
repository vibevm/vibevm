use super::conflict_resolver::ConflictResolverModal;

#[test]
fn frozen_g5a4_commit_tail_api_witness() {
    let modal = ConflictResolverModal::new(
        "assets/logo.bin".into(),
        "main".into(),
        "feat/tls".into(),
        vec![],
    )
    .with_sizes(Some(1024), Some(2048));
    assert_eq!(modal.ours_size, Some(1024));
    assert_eq!(modal.theirs_size, Some(2048));
}

use super::{
    conflict_resolver::{ResolverAction, ResolverChunkKind::*},
    tests::{git, key, render},
    tests_w3a::{chunk, press, resolver, resolver_render},
    tests_w3b::{focus, harness, menu, merge_repo, repo},
    *,
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use vibe_wt::git_client::{
    ConflictFileKind::*,
    ConflictOpKind,
    ConflictResolution::{self, *},
    ConflictSide,
};

#[test]
fn one_column_tabs_and_both() {
    let mut r = resolver(vec![chunk(0, Conflict)]);
    let draw = |r: &ConflictResolverModal| resolver_render(r, UiLang::En, 56, 24);
    assert!(draw(&r).contains("[Result*]"));
    for tab in ["[Theirs*]", "[Ours*]", "[Result*]", "[Theirs*]"] {
        press(&mut r, K::Tab, M::NONE);
        assert!(draw(&r).contains(tab));
    }
    press(&mut r, K::Char('3'), M::NONE);
    assert!(draw(&r).contains("[Theirs*]"));
    assert_eq!(
        press(&mut r, K::Enter, M::NONE),
        ResolverAction::SaveResolved(vec!["ours0".into(), "theirs0".into()])
    );
}
#[test]
fn prompts_and_short_window() {
    for kind in [OursOnly, TheirsOnly, BothSame] {
        let text = resolver_render(&resolver(vec![chunk(0, kind)]), UiLang::En, 120, 36);
        assert!(
            text.contains("1 · can be merged automatically (A)")
                && !text.contains("! ")
                && !text.contains("unresolved"),
            "{text}"
        );
    }
    let r = resolver(vec![chunk(0, Conflict)]);
    for width in [120, 140] {
        let text = resolver_render(&r, UiLang::En, width, 36);
        assert!(
            text.contains("! 1 · conflict")
                && text.contains("unresolved — a: ours · b: theirs · 3: both"),
            "{text}"
        );
    }
    assert!(
        resolver_render(&r, UiLang::En, 120, 10)
            .contains("Window is too small: make it at least 14 rows high · Esc: close")
    );
}
fn whole(mut r: ConflictResolverModal, a: ConflictResolution, b: ConflictResolution) -> String {
    let text = resolver_render(&r, UiLang::En, 120, 30);
    assert!(
        text.starts_with(['+', '┌'])
            && text.contains("logo.bin · ")
            && !text.contains("d: Delete file"),
        "{text}"
    );
    for (c, choice) in [('a', a), ('b', b)] {
        assert_eq!(
            press(&mut r, K::Char(c), M::NONE),
            ResolverAction::ChooseWhole(choice)
        );
    }
    text
}
fn file() -> ConflictResolverModal {
    ConflictResolverModal::new("logo.bin".into(), "main".into(), "feat/tls".into(), vec![])
}
#[test]
fn modify_delete_keys_follow_kept_side() {
    let mut r = file();
    r.kind = ModifyDelete {
        kept_side: ConflictSide::Ours,
    };
    let text = whole(r, AcceptOurs, DeleteFile);
    assert!(
        text.contains("main changed this file, feat/tls deleted it")
            && text.contains("a: keep the file (main) · b: delete the file")
    );
    let mut r = file();
    r.kind = ModifyDelete {
        kept_side: ConflictSide::Theirs,
    };
    let text = whole(r, DeleteFile, AcceptTheirs);
    assert!(
        text.contains("main deleted this file, feat/tls changed it")
            && text.contains("a: delete the file · b: keep the file (feat/tls)")
    );
}
#[test]
fn binary_stage_presence_controls_actions() {
    let binary = |a, b| {
        let mut r = file().with_sizes(a, b);
        r.kind = Binary;
        r
    };
    let text = whole(binary(Some(1024), Some(2048)), AcceptOurs, AcceptTheirs);
    for part in [
        "Binary file changed on both sides — choose one version",
        "main: 1.0 KB (1024 B)",
        "feat/tls: 2.0 KB (2048 B)",
        "a: keep main · b: keep feat/tls · Esc: close",
    ] {
        assert!(text.contains(part), "{text}");
    }
    let text = whole(binary(Some(0), None), AcceptOurs, DeleteFile);
    assert!(text.contains("a: keep the file (main) · b: delete the file"));
    let text = whole(binary(None, Some(3)), DeleteFile, AcceptTheirs);
    assert!(text.contains("a: delete the file · b: keep the file (feat/tls)"));
    let text = whole(binary(None, None), AcceptOurs, AcceptTheirs);
    assert!(
        text.contains("stage presence unknown")
            && text.contains("a: apply main state · b: apply feat/tls state")
            && !text.contains("keep")
            && !text.contains("both sides")
    );
}
fn screen(s: &CommitScreenState) -> String {
    render(s, UiLang::En, 160, 38, "Ctrl+S")
}
#[test]
fn conflict_rows_are_unique_and_not_selectable() {
    let dir = merge_repo();
    let (mut s, _rx) = harness(dir.path());
    assert!(!s.all_paths().contains(&"a.txt".into()));
    assert_eq!(
        s.rows()
            .iter()
            .filter(|r| r.path.as_deref() == Some("a.txt"))
            .count(),
        1
    );
    s.snapshot.as_mut().unwrap().repo.conflicts.entries[0].rel_path = "folder/a.txt".into();
    for category in [1, 11, 8] {
        focus(&mut s, category, None);
        key(&mut s, K::Char(' '), M::NONE);
        assert!(!s.selection.is_selected("folder/a.txt"));
    }
    let text = screen(&s);
    for label in ["Conflicts (1)", "folder", "a.txt · both modified"] {
        let line = text
            .lines()
            .find(|line| line.contains(label))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(!line.contains("[ ]"));
    }
    assert!(
        !text.contains("markers")
            && !text.contains("Unversioned files (0)")
            && text.contains("Enter: resolve"),
        "{text}"
    );
}
#[test]
fn abort_merge_and_detached_rebase() {
    let dir = merge_repo();
    let (mut s, _rx) = harness(dir.path());
    s.snapshot.as_mut().unwrap().repo.conflicts.incoming_label = Some("feat/tls".into());
    menu(&mut s, 6);
    let text = screen(&s);
    for part in [
        "DANGER ZONE · Abort merge",
        "Abort the merge of feat/tls into main?",
        "main returns to ",
        "[ Abort merge ]",
        "Kept: untracked files and shelves",
        "Not reversible with Ctrl+Z / vwt undo.",
    ] {
        assert!(text.contains(part), "{text}");
    }
    let r = &mut s.snapshot.as_mut().unwrap().repo;
    r.branch = None;
    r.is_detached = true;
    r.conflicts.in_progress = Some(ConflictOpKind::Rebase);
    let text = screen(&s);
    assert!(
        text.contains("Abort the in-progress rebase?")
            && text.contains("The worktree returns to its pre-operation state.")
            && text.contains("[ Abort rebase ]")
    );
}
#[test]
fn shelf_and_stash_context_actions() {
    let dir = repo();
    let root = dir.path();
    let path = root.join("a.txt");
    std::fs::write(&path, "base\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    std::fs::write(path, "changed\n").unwrap();
    let known_paths = vec!["a.txt".to_string()];
    let mut selection = SelectionSet::default();
    selection.select_all(&known_paths);
    execute(
        root,
        Command::RunShelveSelected {
            selection,
            known_paths,
            title: Some("TLS patch".into()),
            keep_local: false,
        },
    )
    .unwrap();
    let (mut s, _rx) = harness(root);
    s.collapsed.clear();
    s.snapshot
        .as_mut()
        .unwrap()
        .stashes
        .push(vibe_wt::shelf::GitStashEntry {
            index: 0,
            selector: "stash@{0}".into(),
            oid: String::new(),
            branch: None,
            message: "work in progress".into(),
        });
    focus(&mut s, 6, None);
    key(&mut s, K::F(2), M::NONE);
    assert_eq!(s.menu_indices(), [11, 12, 17, 13]);
    let text = screen(&s);
    for part in [
        "> Unshelve",
        "Unshelve and keep on shelf",
        "Rename",
        "Delete shelf",
        "Up/Down: select · Enter: run · Esc: close",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(!text.contains("Apply stash") && !text.contains("New changelist"));
    key(&mut s, K::Esc, M::NONE);
    menu(&mut s, 17);
    assert!(screen(&s).contains("TLS patch|"));
    key(&mut s, K::Esc, M::NONE);
    menu(&mut s, 13);
    let text = screen(&s);
    assert!(
        text.contains("Delete shelf “TLS patch” (1 file)?")
            && text.contains("Permanent — cannot be undone with Ctrl+Z."),
        "{text}"
    );
    key(&mut s, K::Esc, M::NONE);
    focus(&mut s, 10, None);
    assert_eq!(s.menu_indices(), [14, 15, 16]);
    menu(&mut s, 16);
    let text = screen(&s);
    assert!(
        text.contains("Drop stash “work in progress”?")
            && text.contains("Can be restored with Ctrl+Z / vwt undo."),
        "{text}"
    );
}
