specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::shelf::{
    GitStashEntry, SelectiveShelfReport, ShelveSelectedOptions, UnshelveSelectedOptions,
    apply_git_stash, drop_git_stash_with_backup, list_git_stashes, preview_git_stash_diff,
    shelve_selected, unshelve_selected,
};

#[test]
fn g3a_frozen_selective_shelf_and_stash_exports_exist() {
    let opts = ShelveSelectedOptions::default();
    assert!(!opts.dry_run);
    let _ = (
        std::any::type_name::<SelectiveShelfReport>(),
        std::any::type_name::<UnshelveSelectedOptions>(),
        std::any::type_name::<GitStashEntry>(),
        shelve_selected as fn(&_, &_, &_, &_) -> _,
        unshelve_selected as fn(&_, &str, &_) -> _,
        list_git_stashes as fn(&_) -> _,
        preview_git_stash_diff as fn(&_, usize) -> _,
        apply_git_stash as fn(&_, usize, bool, bool) -> _,
        drop_git_stash_with_backup as fn(&_, usize, bool) -> _,
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{
    ShelfRestoreOutcome, ShelfStore,
    git_client::*,
    shelf::{delete_shelf_safe, inspect_shelf_preview},
};
fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn put(p: &Path, name: &str, data: impl AsRef<[u8]>) {
    fs::write(p.join(name), data).unwrap();
}
fn fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-qb", "main"]);
    git(d.path(), &["config", "user.name", "Tester"]);
    git(d.path(), &["config", "user.email", "test@example.invalid"]);
    git(d.path(), &["config", "core.autocrlf", "false"]);
    put(d.path(), "a.txt", "one\n2\n3\n4\n5\n6\n7\n8\n9\nten\n");
    put(d.path(), "b.txt", "base b\n");
    git(d.path(), &["add", "."]);
    git(d.path(), &["commit", "-qm", "base"]);
    d
}
fn bytes(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut result = BTreeMap::new();
    for e in fs::read_dir(p).unwrap() {
        let p = e.unwrap().path();
        let m = fs::symlink_metadata(&p).unwrap();
        if m.is_symlink() {
            result.insert(
                p.clone(),
                fs::read_link(&p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            );
        } else if m.is_dir() {
            result.insert(p.clone(), vec![]);
            result.extend(bytes(&p));
        } else {
            result.insert(p.clone(), fs::read(&p).unwrap());
        }
    }
    result
}
fn selection(paths: &[&str]) -> (SelectionSet, Vec<String>) {
    let paths = paths.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    let mut s = SelectionSet::default();
    s.select_all(&paths);
    (s, paths)
}
#[test]
fn g3a_shelve_selected_whole_and_partial_hunk_preserves_unselected_and_unshelve_subset() {
    let d = fixture();
    let p = d.path();
    let common = p.join(".git");
    let changed = "ONE\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n";
    put(p, "a.txt", changed);
    put(p, "b.txt", "dirty b\n");
    put(p, "u.txt", "untracked\n");
    git(p, &["add", "b.txt"]);
    let staged_b = git(p, &["rev-parse", ":b.txt"]);
    let (mut sel, known) = selection(&["u.txt", "a.txt", "b.txt"]);
    sel.clear_all();
    sel.toggle_path("u.txt", false, &known);
    sel.select_hunk(
        "a.txt",
        HunkSelection {
            hunk_index: 0,
            lines: None,
        },
    );
    let before = bytes(&common);
    let report = shelve_selected(
        p,
        &sel,
        &known,
        &ShelveSelectedOptions {
            dry_run: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(before, bytes(&common));
    assert!(!common.join("vwt").exists());
    assert_eq!(report.partial_paths, ["a.txt"]);
    assert_eq!(report.hunk_details["a.txt"], "1 of 2 hunks");
    assert_eq!(report.shelved_paths, ["a.txt", "u.txt"]);
    let report = shelve_selected(
        p,
        &sel,
        &known,
        &ShelveSelectedOptions {
            title: Some("selected work".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let id = report.shelf_id.unwrap();
    assert_eq!(
        fs::read_to_string(p.join("a.txt")).unwrap(),
        "one\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n"
    );
    assert_eq!(fs::read(p.join("b.txt")).unwrap(), b"dirty b\n");
    assert!(!p.join("u.txt").exists());
    assert_eq!(staged_b, git(p, &["rev-parse", ":b.txt"]));
    let before = bytes(&common);
    let preview = inspect_shelf_preview(&common, &id).unwrap();
    assert_eq!(preview.len(), 2);
    assert!(
        preview
            .iter()
            .any(|e| e.rel_path == "a.txt" && e.diff_text.contains("+ONE"))
    );
    assert_eq!(before, bytes(&common));
    let opts = UnshelveSelectedOptions {
        paths: Some(vec!["a.txt".into()]),
        ..Default::default()
    };
    let before = bytes(p);
    assert!(
        unshelve_selected(
            p,
            &id,
            &UnshelveSelectedOptions {
                dry_run: true,
                ..opts.clone()
            }
        )
        .unwrap()
        .is_applied()
    );
    assert_eq!(before, bytes(p));
    assert!(unshelve_selected(p, &id, &opts).unwrap().is_applied());
    assert_eq!(fs::read(p.join("a.txt")).unwrap(), changed.as_bytes());
    assert_eq!(fs::read(p.join("b.txt")).unwrap(), b"dirty b\n");
    assert_eq!(staged_b, git(p, &["rev-parse", ":b.txt"]));
    let residual = ShelfStore::new(&common).read_manifest(&id).unwrap();
    assert!(residual.working_entries.is_empty());
    assert!(residual.partial_hunk_notes.is_empty());
    assert_eq!(residual.untracked_entries[0].path, "u.txt");
    assert!(
        unshelve_selected(p, &id, &UnshelveSelectedOptions::default())
            .unwrap()
            .is_applied()
    );
    assert_eq!(fs::read(p.join("u.txt")).unwrap(), b"untracked\n");
    assert!(!common.join("vwt/shelves").join(&id).exists());
    sel.clear_all();
    sel.select_hunk(
        "a.txt",
        HunkSelection {
            hunk_index: 0,
            lines: None,
        },
    );
    let id = shelve_selected(p, &sel, &known, &ShelveSelectedOptions::default())
        .unwrap()
        .shelf_id
        .unwrap();
    put(p, "a.txt", "CONFLICT\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n");
    let before_file = fs::read(p.join("a.txt")).unwrap();
    let before_shelf = bytes(&common.join("vwt/shelves"));
    let index = fs::read(common.join("index")).unwrap();
    assert!(matches!(
        unshelve_selected(p, &id, &UnshelveSelectedOptions::default()).unwrap(),
        ShelfRestoreOutcome::Conflicted { .. }
    ));
    assert_eq!(before_file, fs::read(p.join("a.txt")).unwrap());
    assert_eq!(before_shelf, bytes(&common.join("vwt/shelves")));
    assert_eq!(index, fs::read(common.join("index")).unwrap());
}
#[test]
fn g3a_git_stash_list_preview_apply_and_drop_with_backup_ref() {
    let d = fixture();
    let p = d.path();
    let common = p.join(".git");
    assert!(list_git_stashes(p).unwrap().is_empty());
    put(p, "b.txt", "legacy\n");
    git(p, &["stash", "push", "-m", "legacy wip"]);
    let oid = git(p, &["rev-parse", "stash@{0}"]);
    let before = bytes(&common);
    let stashes = list_git_stashes(p).unwrap();
    assert_eq!(
        stashes,
        vec![GitStashEntry {
            index: 0,
            selector: "stash@{0}".into(),
            oid: oid.clone(),
            branch: Some("main".into()),
            message: "On main: legacy wip".into()
        }]
    );
    assert!(preview_git_stash_diff(p, 0).unwrap().contains("+legacy"));
    assert_eq!(drop_git_stash_with_backup(p, 0, true).unwrap(), oid);
    assert!(apply_git_stash(p, 0, true, true).unwrap().contains(&oid));
    assert_eq!(before, bytes(&common));
    assert!(!common.join("vwt").exists());
    let backup = drop_git_stash_with_backup(p, 0, false).unwrap();
    assert!(backup.starts_with("refs/vwt/backup/"));
    assert_eq!(git(p, &["rev-parse", &backup]), oid);
    git(p, &["cat-file", "-e", &backup]);
    assert!(list_git_stashes(p).unwrap().is_empty());
    put(p, "b.txt", "pop me\n");
    git(p, &["stash", "push", "-m", "pop"]);
    let oid = git(p, &["rev-parse", "stash@{0}"]);
    let result = apply_git_stash(p, 0, true, false).unwrap();
    assert!(result.contains("refs/vwt/backup/"));
    assert_eq!(fs::read(p.join("b.txt")).unwrap(), b"pop me\n");
    assert!(list_git_stashes(p).unwrap().is_empty());
    assert!(
        git(
            p,
            &["for-each-ref", "--format=%(objectname)", "refs/vwt/backup/"]
        )
        .lines()
        .any(|l| l == oid)
    );
    git(p, &["stash", "push", "-m", "conflict"]);
    let oid = git(p, &["rev-parse", "stash@{0}"]);
    put(p, "b.txt", "different committed\n");
    git(p, &["add", "b.txt"]);
    git(p, &["commit", "-qm", "diverge"]);
    assert!(apply_git_stash(p, 0, true, false).is_err());
    assert_eq!(git(p, &["rev-parse", "stash@{0}"]), oid);
    assert!(
        git(
            p,
            &["for-each-ref", "--format=%(objectname)", "refs/vwt/backup/"]
        )
        .lines()
        .any(|l| l == oid)
    );
}
#[test]
fn g3a_whole_layers_changelists_validation_and_secret_preview() {
    let d = fixture();
    let p = d.path();
    let common = p.join(".git");
    let store = ChangelistStore::new(&common);
    let list = store.create("wt0", "selected").unwrap();
    store
        .move_paths("wt0", &list.id, &["a.txt".into(), "b.txt".into()])
        .unwrap();
    put(p, "a.txt", "staged a\n");
    git(p, &["add", "a.txt"]);
    put(p, "a.txt", "working a\n");
    put(p, "b.txt", "other staged\n");
    git(p, &["add", "b.txt"]);
    put(p, ".env", "SECRET_DO_NOT_RENDER=value\n");
    let (sel, paths) = selection(&["a.txt", ".env"]);
    let id = shelve_selected(p, &sel, &paths, &ShelveSelectedOptions::default())
        .unwrap()
        .shelf_id
        .unwrap();
    assert_eq!(
        git(p, &["show", ":a.txt"]),
        "one\n2\n3\n4\n5\n6\n7\n8\n9\nten"
    );
    let manifest = ShelfStore::new(&common).read_manifest(&id).unwrap();
    assert!(
        manifest
            .changelists
            .unwrap()
            .lists
            .iter()
            .all(|l| !l.paths.contains(&"b.txt".into()))
    );
    let before = bytes(&common);
    let preview = inspect_shelf_preview(&common, &id).unwrap();
    assert!(
        preview
            .iter()
            .find(|p| p.rel_path == ".env")
            .unwrap()
            .diff_text
            .contains("[protected]")
    );
    assert!(!format!("{preview:?}").contains("SECRET_DO_NOT_RENDER"));
    delete_shelf_safe(p, &id, true).unwrap();
    assert_eq!(before, bytes(&common));
    assert!(
        unshelve_selected(
            p,
            &id,
            &UnshelveSelectedOptions {
                paths: Some(vec!["missing".into()]),
                ..Default::default()
            }
        )
        .is_err()
    );
    let other = store.create("wt0", "destination").unwrap();
    store
        .move_paths("wt0", &other.id, &["b.txt".into()])
        .unwrap();
    assert!(
        unshelve_selected(p, &id, &UnshelveSelectedOptions::default())
            .unwrap()
            .is_applied()
    );
    assert_eq!(git(p, &["show", ":a.txt"]), "staged a");
    assert_eq!(fs::read(p.join("a.txt")).unwrap(), b"working a\n");
    assert_eq!(git(p, &["show", ":b.txt"]), "other staged");
    let layout = store.read_place("wt0").unwrap();
    assert!(
        layout
            .lists
            .iter()
            .find(|l| l.id == other.id)
            .unwrap()
            .paths
            .contains(&"b.txt".into())
    );
    assert!(
        layout
            .lists
            .iter()
            .find(|l| l.id == list.id)
            .unwrap()
            .paths
            .contains(&"a.txt".into())
    );
}

#[test]
fn g3a_rename_delete_binary_and_keep_local_roundtrip() {
    let d = fixture();
    let p = d.path();
    let common = p.join(".git");
    git(p, &["mv", "a.txt", "renamed.txt"]);
    fs::remove_file(p.join("b.txt")).unwrap();
    put(p, "binary", b"a\0b");
    let (sel, paths) = selection(&["renamed.txt", "b.txt", "binary"]);
    let id = shelve_selected(
        p,
        &sel,
        &paths,
        &ShelveSelectedOptions {
            keep_local: true,
            ..Default::default()
        },
    )
    .unwrap()
    .shelf_id
    .unwrap();
    assert!(p.join("renamed.txt").exists());
    assert!(!p.join("a.txt").exists());
    assert!(!p.join("b.txt").exists());
    assert!(
        inspect_shelf_preview(&common, &id)
            .unwrap()
            .iter()
            .any(|e| e.rel_path == "binary" && e.diff_text == "[binary]")
    );
    delete_shelf_safe(p, &id, false).unwrap();
    let id = shelve_selected(p, &sel, &paths, &ShelveSelectedOptions::default())
        .unwrap()
        .shelf_id
        .unwrap();
    assert!(p.join("a.txt").exists());
    assert!(p.join("b.txt").exists());
    assert!(!p.join("renamed.txt").exists());
    assert!(!p.join("binary").exists());
    assert!(
        unshelve_selected(
            p,
            &id,
            &UnshelveSelectedOptions {
                keep_shelf: true,
                ..Default::default()
            }
        )
        .unwrap()
        .is_applied()
    );
    assert!(p.join("renamed.txt").exists());
    assert!(!p.join("a.txt").exists());
    assert!(!p.join("b.txt").exists());
    assert_eq!(fs::read(p.join("binary")).unwrap(), b"a\0b");
    assert!(ShelfStore::new(&common).read_manifest(&id).is_ok());
}

#[test]
fn g3a_readonly_rejects_invalid_partial_and_unmerged_destination() {
    let d = fixture();
    let p = d.path();
    let common = p.join(".git");
    let known = vec!["a.txt".into(), "untracked".into()];
    let mut sel = SelectionSet::default();
    sel.select_hunk(
        "a.txt",
        HunkSelection {
            hunk_index: 0,
            lines: None,
        },
    );
    put(p, "a.txt", b"binary\0content");
    let before = bytes(p);
    assert!(
        shelve_selected(
            p,
            &sel,
            &known,
            &ShelveSelectedOptions {
                dry_run: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert_eq!(before, bytes(p));
    fs::remove_file(p.join("a.txt")).unwrap();
    let before = bytes(p);
    assert!(
        shelve_selected(
            p,
            &sel,
            &known,
            &ShelveSelectedOptions {
                dry_run: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert_eq!(before, bytes(p));
    put(p, "untracked", "new\n");
    sel.clear_all();
    sel.select_hunk(
        "untracked",
        HunkSelection {
            hunk_index: 0,
            lines: None,
        },
    );
    assert!(
        shelve_selected(
            p,
            &sel,
            &known,
            &ShelveSelectedOptions {
                dry_run: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    git(p, &["restore", "a.txt"]);
    put(p, "a.txt", "saved a\n");
    let (sel, paths) = selection(&["a.txt"]);
    let id = shelve_selected(p, &sel, &paths, &ShelveSelectedOptions::default())
        .unwrap()
        .shelf_id
        .unwrap();
    git(p, &["checkout", "-qb", "other"]);
    put(p, "a.txt", "other branch\n");
    git(p, &["add", "a.txt"]);
    git(p, &["commit", "-qm", "other"]);
    git(p, &["checkout", "-q", "main"]);
    put(p, "a.txt", "main branch\n");
    git(p, &["add", "a.txt"]);
    git(p, &["commit", "-qm", "main"]);
    assert!(
        !Command::new("git")
            .current_dir(p)
            .args(["merge", "other"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let before = bytes(p);
    assert!(
        unshelve_selected(
            p,
            &id,
            &UnshelveSelectedOptions {
                dry_run: true,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert_eq!(before, bytes(p));
    let index = fs::read(common.join("index")).unwrap();
    let shelf = bytes(&common.join("vwt/shelves"));
    assert!(unshelve_selected(p, &id, &UnshelveSelectedOptions::default()).is_err());
    assert_eq!(index, fs::read(common.join("index")).unwrap());
    assert_eq!(shelf, bytes(&common.join("vwt/shelves")));
}
