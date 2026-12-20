#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_wt::git_client::{
    hunk_key::{Layer, SelectionKey},
    *,
};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn write(dir: &Path, edits: &[usize], prefix: &str) {
    let text = (1..=90)
        .map(|i| {
            if edits.contains(&i) {
                format!("edit {i} // edited\n")
            } else {
                format!("line {i}\n")
            }
        })
        .collect::<String>();
    fs::write(dir.join("a.rs"), format!("{prefix}{text}")).unwrap();
}
fn fixture() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let p = temp.path();
    git(p, &["init", "-b", "main"]);
    git(p, &["config", "user.name", "Test"]);
    git(p, &["config", "user.email", "test@example.org"]);
    write(p, &[], "");
    git(p, &["add", "a.rs"]);
    git(p, &["commit", "-m", "base"]);
    temp
}
fn refresh(p: &Path) -> PlaceChangelists {
    reanchor_place(p, &ChangelistStore::new(p.join(".git")), "wt0")
        .unwrap()
        .place
}
fn owner(view: &PlaceChangelists, line: u64) -> &str {
    &view
        .lists
        .iter()
        .find(|l| l.hunks.iter().any(|k| k.old_start0 + 1 == line))
        .unwrap()
        .id
}
fn docs(p: &Path) -> String {
    let store = ChangelistStore::new(p.join(".git"));
    let id = store.create("wt0", "Docs").unwrap().id;
    let view = refresh(p);
    let key = view
        .anchors
        .iter()
        .find(|a| a.key.old_start0 == 39)
        .unwrap()
        .key
        .clone();
    store.move_hunks("wt0", &id, &[key]).unwrap();
    id
}
#[test]
fn partial_commit_then_new_hunk_splits_into_active() {
    let dir = fixture();
    let p = dir.path();
    write(p, &[12, 40], "");
    let id = docs(p);
    let mut selection = SelectionSet::default();
    selection.select_hunk(
        "a.rs",
        HunkSelection {
            hunk_index: 0,
            lines: None,
        },
    );
    commit_selected_changes_ext(
        p,
        &selection,
        &["a.rs".into()],
        &SelectiveCommitOptions::new("first edit"),
    )
    .unwrap();
    let after = ChangelistStore::new(p.join(".git"))
        .read_place("wt0")
        .unwrap();
    assert_eq!(after.anchors.len(), 1);
    assert_eq!(owner(&after, 40), id);
    assert!(after.notices.is_empty());
    write(p, &[12, 40, 70], "");
    let view = refresh(p);
    assert_eq!(owner(&view, 70), "default");
    assert_eq!(owner(&view, 40), id);
}
#[test]
fn external_edit_keeps_owner_clears_marks_and_clean_breaks_ancestry() {
    let dir = fixture();
    let p = dir.path();
    write(p, &[40], "");
    let id = docs(p);
    let store = ChangelistStore::new(p.join(".git"));
    let mut view = refresh(p);
    let key = view.anchors[0].key.clone();
    view.selection.included.push(
        SelectionKey::from_lines(
            key,
            Layer::HeadWork,
            0o100644,
            &fs::read(p.join("a.rs")).unwrap(),
            [],
        )
        .unwrap(),
    );
    let rev = store
        .set_selection_checked("wt0", view.revision, view.selection)
        .unwrap();
    assert_eq!(rev, view.revision + 1);
    assert!(
        store
            .set_selection_checked("wt0", view.revision, Selection::default())
            .is_err()
    );
    git(p, &["add", "a.rs"]);
    assert_eq!(refresh(p).selection.included.len(), 1);
    let text = fs::read_to_string(p.join("a.rs"))
        .unwrap()
        .replace("edit 40", "rewritten");
    fs::write(p.join("a.rs"), format!("insert\n{text}")).unwrap();
    let view = refresh(p);
    assert_eq!(owner(&view, 40), id);
    assert!(view.selection.included.is_empty());
    git(p, &["restore", "--staged", "a.rs"]);
    write(p, &[], "");
    assert!(refresh(p).anchors.is_empty());
    write(p, &[40], "");
    assert_eq!(owner(&refresh(p), 40), "default");
}
#[test]
fn exact_commit_deletes_only_newly_empty_unprotected_lists() {
    let dir = fixture();
    let p = dir.path();
    write(p, &[12, 40, 70], "");
    let id = docs(p);
    let store = ChangelistStore::new(p.join(".git"));
    let active = store.create("wt0", "Active").unwrap().id;
    let saved = store.create("wt0", "Saved").unwrap().id;
    let empty = store.create("wt0", "Empty").unwrap().id;
    let mut view = refresh(p);
    for (line, list) in [(12, &active), (70, &saved)] {
        let key = view
            .anchors
            .iter()
            .find(|a| a.key.old_start0 + 1 == line)
            .unwrap()
            .key
            .clone();
        store.move_hunks("wt0", list, &[key]).unwrap();
    }
    view = refresh(p);
    view.active_id = active.clone();
    view.lists
        .iter_mut()
        .find(|l| l.id == saved)
        .unwrap()
        .comment = "keep".into();
    store.restore_place_snapshot("wt0", &view.into()).unwrap();
    git(p, &["add", "a.rs"]);
    commit(
        p,
        &SelectionSet::default(),
        &[],
        &CommitOptions::new("all edits"),
    )
    .unwrap();
    let after = store.read_place("wt0").unwrap();
    assert!(!after.lists.iter().any(|l| l.id == id));
    for name in [&active, &saved, &empty, DEFAULT_CHANGELIST_ID] {
        assert!(after.lists.iter().any(|l| l.id == name));
    }
}
#[test]
fn active_shelf_keeps_inactive_list() {
    let dir = fixture();
    let p = dir.path();
    write(p, &[40], "");
    let id = docs(p);
    let repo = vibe_wt::RepoContext::discover(p).unwrap();
    let shelves = vibe_wt::shelf::ShelfStore::new(&repo.git_common_dir);
    let saved = shelves
        .shelve_worktree(&repo, p, "main", Some("wt0"), false)
        .unwrap()
        .unwrap();
    assert!(saved.changelists.unwrap().lists.iter().any(|l| l.id == id));
    git(p, &["add", "a.rs"]);
    commit(
        p,
        &SelectionSet::default(),
        &[],
        &CommitOptions::new("saved"),
    )
    .unwrap();
    let view = refresh(p);
    assert!(view.lists.iter().any(|l| l.id == id && l.hunks.is_empty()));
}
fn pull(touching: bool) {
    let dir = fixture();
    let p = dir.path();
    let upstream = tempfile::tempdir().unwrap();
    let u = upstream.path();
    git(u, &["clone", p.to_str().unwrap(), "."]);
    write(u, &[], if touching { "" } else { "upstream\n" });
    if touching {
        write(u, &[38], "");
    }
    git(
        u,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-am",
            "upstream",
        ],
    );
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["clone", "--bare", u.to_str().unwrap(), "."]);
    write(p, &[40], "");
    let id = docs(p);
    // Native pull requires clean tracked files. Exercise external autostash + final refresh.
    git(
        p,
        &[
            "pull",
            "--ff-only",
            "--autostash",
            bare.path().to_str().unwrap(),
            "main",
        ],
    );
    let view = refresh(p);
    if touching {
        assert_eq!(owner(&view, 40), "default");
        assert!(
            view.notices
                .iter()
                .any(|n| n.contains("Docs → Changes (base changed)"))
        );
        assert_eq!(refresh(p).notices, view.notices);
    } else {
        assert_eq!(owner(&view, 41), id);
        assert!(view.notices.is_empty());
    }
}
#[test]
fn disjoint_pull_maps_prefix() {
    pull(false)
}
#[test]
fn nearby_pull_changes_context_and_notifies() {
    pull(true)
}
#[test]
fn unique_rename_preserves_owner() {
    let dir = fixture();
    let p = dir.path();
    write(p, &[40], "");
    let id = docs(p);
    git(p, &["mv", "a.rs", "b.rs"]);
    git(p, &["commit", "-m", "rename"]);
    let view = refresh(p);
    assert_eq!(owner(&view, 40), id);
    assert_eq!(view.anchors[0].key.path, b"b.rs");
}
