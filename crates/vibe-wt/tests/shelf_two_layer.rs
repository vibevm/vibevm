#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_wt::{WtError, git_client::*, shelf::*};

fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn contents(changes: &[usize]) -> String {
    (1..=50)
        .map(|i| {
            if changes.contains(&i) {
                format!("edit {i}\n")
            } else {
                format!("line {i}\n")
            }
        })
        .collect()
}
fn write(p: &Path, changes: &[usize]) {
    fs::write(p.join("file"), contents(changes)).unwrap();
}
fn init() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init", "-qb", "main"]);
    for (key, value) in [
        ("user.name", "Tester"),
        ("user.email", "tester@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(p, &["config", key, value]);
    }
    write(p, &[]);
    fs::write(p.join("other"), "base\n").unwrap();
    fs::write(p.join("doc.txt"), "base\n").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "base"]);
    d
}
fn prepare(p: &Path) {
    write(p, &[2, 22]);
    fs::write(p.join("other"), "staged\n").unwrap();
    git(p, &["add", "file", "other"]);
    write(p, &[2, 12, 22, 32]);
}
fn save(p: &Path) -> String {
    let mut s = SelectionSet::default();
    for hunk_index in [0, 1] {
        s.select_hunk(
            "file",
            HunkSelection {
                hunk_index,
                lines: None,
            },
        );
    }
    shelve_selected(p, &s, &["file".into()], &Default::default())
        .unwrap()
        .shelf_id
        .unwrap()
}
fn assert_state(p: &Path, i: &[usize], w: &[usize]) {
    assert_eq!(git(p, &["show", ":file"]), contents(i));
    assert_eq!(fs::read_to_string(p.join("file")).unwrap(), contents(w));
    assert_eq!(git(p, &["show", ":other"]), "staged\n");
}
fn manifest(p: &Path, id: &str) -> Vec<u8> {
    fs::read(
        ShelfStore::new(&p.join(".git"))
            .shelves_dir()
            .join(id)
            .join("manifest.json"),
    )
    .unwrap()
}
#[test]
fn shelf_partial_mm_roundtrip() {
    let d = init();
    let p = d.path();
    prepare(p);
    let index = git(p, &["ls-files", "--stage"]);
    let id = save(p);
    assert_state(p, &[22], &[22, 32]);
    let m: ShelfManifest = serde_json::from_slice(&manifest(p, &id)).unwrap();
    assert_eq!(m.staged_entries.len(), 1);
    assert_eq!(m.working_entries.len(), 1);
    assert!(
        unshelve_selected(p, &id, &Default::default())
            .unwrap()
            .is_applied()
    );
    assert_state(p, &[2, 22], &[2, 12, 22, 32]);
    assert_eq!(index, git(p, &["ls-files", "--stage"]));
}
#[test]
fn shelf_disjoint_staged_and_retry() {
    let d = init();
    let p = d.path();
    prepare(p);
    let id = save(p);
    write(p, &[22, 42]);
    git(p, &["add", "file"]);
    write(p, &[22, 32, 42]);
    for keep_shelf in [true, false] {
        assert!(
            unshelve_selected(
                p,
                &id,
                &UnshelveSelectedOptions {
                    keep_shelf,
                    ..Default::default()
                }
            )
            .unwrap()
            .is_applied()
        );
        assert_state(p, &[2, 22, 42], &[2, 12, 22, 32, 42]);
    }
}
#[test]
fn shelf_divergent_index_or_work_refuses_and_preserves_shelf() {
    for staged in [false, true] {
        let d = init();
        let p = d.path();
        prepare(p);
        let id = save(p);
        let before = manifest(p, &id);
        let conflict = contents(&[22, 32]).replace("line 2\n", "divergent\n");
        fs::write(p.join("file"), &conflict).unwrap();
        if staged {
            git(p, &["add", "file"]);
            write(p, &[22, 32]);
        }
        let idx = fs::read(p.join(".git/index")).unwrap();
        let w = fs::read(p.join("file")).unwrap();
        let out = unshelve_selected(p, &id, &Default::default()).unwrap();
        assert!(!out.conflicts().is_empty());
        assert_eq!(manifest(p, &id), before);
        assert_eq!(fs::read(p.join(".git/index")).unwrap(), idx);
        assert_eq!(fs::read(p.join("file")).unwrap(), w);
        write(p, &[22]);
        git(p, &["add", "file"]);
        write(p, &[22, 32]);
        assert!(
            unshelve_selected(p, &id, &Default::default())
                .unwrap()
                .is_applied()
        );
        assert_state(p, &[2, 22], &[2, 12, 22, 32]);
    }
}
#[test]
fn shelf_busy_lock_never_touched() {
    let d = init();
    let p = d.path();
    prepare(p);
    let id = save(p);
    let before = manifest(p, &id);
    let lock = p.join(".git/index.lock");
    fs::write(&lock, b"busy").unwrap();
    assert!(matches!(
        unshelve_selected(p, &id, &Default::default()),
        Err(WtError::GitIndexLocked { .. })
    ));
    let mut s = SelectionSet::default();
    let paths = ["file".into()];
    s.select_all(&paths);
    assert!(matches!(
        shelve_selected(p, &s, &paths, &Default::default()),
        Err(WtError::GitIndexLocked { .. })
    ));
    assert_eq!(fs::read(lock).unwrap(), b"busy");
    assert_eq!(manifest(p, &id), before);
    assert_state(p, &[22], &[22, 32]);
}

fn owned(p: &Path) -> (ChangelistStore, PlaceChangelists) {
    use hunk_key::{Base, HunkKey, Layer, ObjectFormat, SelectionKey};
    prepare(p);
    let store = ChangelistStore::new(p.join(".git"));
    let list = store.create("wt0", "Source").unwrap();
    let oid = git(p, &["rev-parse", "HEAD:file"]);
    let oid = (0..40)
        .step_by(2)
        .map(|i| u8::from_str_radix(&oid[i..i + 2], 16).unwrap())
        .collect();
    let base = Base::Blob {
        algorithm: ObjectFormat::Sha1,
        oid,
    };
    let work = contents(&[2, 12, 22, 32]);
    let keys = HunkKey::from_u0(
        b"file",
        base,
        b"@@ -2 +2 @@\n@@ -12 +12 @@\n@@ -22 +22 @@\n@@ -32 +32 @@\n",
        contents(&[]).as_bytes(),
        work.as_bytes(),
    )
    .unwrap();
    store
        .reconcile_place_after_write("wt0", &["file".into()], &keys)
        .unwrap();
    store.move_hunks("wt0", &list.id, &keys[..2]).unwrap();
    let mut before = store.read_place("wt0").unwrap();
    before.selection.included.push(
        SelectionKey::from_lines(
            keys[0].clone(),
            Layer::HeadWork,
            0o100644,
            work.as_bytes(),
            [],
        )
        .unwrap(),
    );
    store
        .restore_place_snapshot("wt0", &before.clone().into())
        .unwrap();
    (store, before)
}
#[test]
fn shelf_restores_exact_split_owners_and_selection() {
    let d = init();
    let p = d.path();
    let (store, before) = owned(p);
    let id = save(p);
    let m: ShelfManifest = serde_json::from_slice(&manifest(p, &id)).unwrap();
    let snap = m.changelists.unwrap();
    assert_eq!(snap.lists[1], before.lists[1]);
    assert_eq!(snap.anchors.len(), 2);
    let residual = store.read_place("wt0").unwrap();
    assert_eq!(residual.lists[0], before.lists[0]);
    assert!(residual.lists[1].hunks.is_empty());
    assert!(
        unshelve_selected(p, &id, &Default::default())
            .unwrap()
            .is_applied()
    );
    let after = store.read_place("wt0").unwrap();
    assert_eq!(before.lists, after.lists);
    assert_eq!(before.anchors, after.anchors);
    assert_eq!(before.selection, after.selection);
}
#[test]
fn shelf_target_override_and_missing_source_notice() {
    for target in [Some("New target"), Some("ИЗМЕНЕНИЯ"), None] {
        let d = init();
        let p = d.path();
        let (store, before) = owned(p);
        let id = save(p);
        let active = store.create("wt0", "Active").unwrap();
        store.set_active("wt0", &active.id).unwrap();
        store.delete("wt0", "cl-source").unwrap();
        let opts = ShelfRestoreOptions {
            target_changelist: target.map(str::to_owned),
            ..Default::default()
        };
        assert!(
            unshelve_selected_with_options(p, &id, &opts)
                .unwrap()
                .is_applied()
        );
        let after = store.read_place("wt0").unwrap();
        let expected = resolve_list_id(&after, target.unwrap_or("Active")).unwrap();
        let list = after.lists.iter().find(|l| l.id == expected).unwrap();
        assert!(before.lists[1].hunks.iter().all(|k| list.hunks.contains(k)));
        assert!(
            before.lists[0]
                .hunks
                .iter()
                .all(|k| after.lists[0].hunks.contains(k))
        );
        assert_eq!(
            target.is_none(),
            after
                .notices
                .iter()
                .any(|n| n.contains("Source") && n.contains("cl-active"))
        );
    }
}
#[test]
fn shelf_v1_unchanged_manifest_restores_into_schema_two() {
    let d = init();
    let p = d.path();
    let common = p.join(".git");
    let store = ChangelistStore::new(&common);
    store.create("wt0", "Docs").unwrap();
    let bytes = include_bytes!("fixtures/changelists_v1/shelf/manifest.json");
    let m: ShelfManifest = serde_json::from_slice(bytes).unwrap();
    let dest = ShelfStore::new(&common).shelves_dir().join(&m.shelf_id);
    fs::create_dir_all(dest.join("blobs")).unwrap();
    fs::write(dest.join("manifest.json"), bytes).unwrap();
    for file in fs::read_dir(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/changelists_v1/shelf/blobs"),
    )
    .unwrap()
    {
        let f = file.unwrap();
        fs::copy(f.path(), dest.join("blobs").join(f.file_name())).unwrap();
    }
    // The archive contains no Git objects. Supply its base via a local replacement ref, without modifying fixture bytes.
    git(
        p,
        &[
            "update-ref",
            &format!("refs/replace/{}", m.base_oid),
            "HEAD",
        ],
    );
    assert!(
        unshelve_selected(
            p,
            &m.shelf_id,
            &UnshelveSelectedOptions {
                keep_shelf: true,
                ..Default::default()
            }
        )
        .unwrap()
        .is_applied()
    );
    assert_eq!(fs::read(p.join("doc.txt")).unwrap(), b"base\nedited\n");
    assert_eq!(store.read_place("wt0").unwrap().lists[1].paths, ["doc.txt"]);
    assert_eq!(manifest(p, &m.shelf_id), bytes);
}
