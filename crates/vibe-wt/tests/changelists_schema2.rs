#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{fs, path::Path};
use tempfile::tempdir;
use vibe_wt::{
    ShelfManifest, ShelfStore,
    config::*,
    git_client::{hunk_key::*, place_id::*, *},
};
const V1: &[u8] = include_bytes!("fixtures/changelists_v1/changelists.json");
fn install(root: &Path) {
    fs::create_dir(root.join("vwt")).unwrap();
    fs::write(root.join("vwt/changelists.json"), V1).unwrap();
}
#[test]
fn real_v1_migrates_once() {
    let t = tempdir().unwrap();
    let root = t.path();
    install(root);
    let s = ChangelistStore::new(root);
    let dir = root.join("vwt");
    let file = dir.join("changelists.json");
    let backup = dir.join("changelists.json.v1.bak");
    assert_eq!(s.read_place("wt0").unwrap().lists[1].paths(), ["doc.txt"]);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert_eq!(fs::read(&file).unwrap(), V1);
    s.create("other", "Other").unwrap();
    assert_eq!(fs::read(&backup).unwrap(), V1);
    let data: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(data["schema"], 2);
    assert_eq!(
        data["places"]["wt0"]["lists"][1]["files"],
        json!(["doc.txt"])
    );
    s.set_active("wt0", "cl-docs").unwrap();
    assert_eq!(fs::read(&backup).unwrap(), V1);
    assert_eq!(s.read_place("other").unwrap().lists.len(), 2);
}
#[test]
fn backup_retry_checks_bytes_and_strict_versions() {
    let t = tempdir().unwrap();
    let root = t.path();
    install(root);
    let s = ChangelistStore::new(root);
    let file = root.join("vwt/changelists.json");
    let backup = root.join("vwt/changelists.json.v1.bak");
    fs::write(&backup, b"unrelated").unwrap();
    assert!(s.create("wt0", "More").is_err());
    assert_eq!(fs::read(&backup).unwrap(), b"unrelated");
    assert_eq!(fs::read(&file).unwrap(), V1);
    fs::write(&backup, V1).unwrap();
    s.create("wt0", "More").unwrap();
    let v2 = fs::read(&file).unwrap();
    for bytes in [V1, &v2] {
        let mut d: Value = serde_json::from_slice(bytes).unwrap();
        d["places"]["wt0"]["lists"][0]["extra"] = json!(true);
        fs::write(&file, d.to_string()).unwrap();
        assert!(s.read_place("wt0").is_err());
    }
}
#[test]
fn real_shelf_and_here_snapshots_remain_read_only() {
    for bytes in [
        include_bytes!("fixtures/changelists_v1/shelf/manifest.json").as_slice(),
        include_bytes!("fixtures/changelists_v1/switch/manifest.json").as_slice(),
    ] {
        let t = tempdir().unwrap();
        let store = ShelfStore::new(t.path());
        let m: ShelfManifest = serde_json::from_slice(bytes).unwrap();
        let dir = store.shelves_dir().join(&m.shelf_id);
        fs::create_dir_all(dir.join("blobs")).unwrap();
        let kind = if m.shelf_id.ends_with("-src") {
            "switch"
        } else {
            "shelf"
        };
        let blobs = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/changelists_v1")
            .join(kind)
            .join("blobs");
        for entry in fs::read_dir(blobs).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), dir.join("blobs").join(entry.file_name())).unwrap();
        }
        let file = dir.join("manifest.json");
        fs::write(&file, bytes).unwrap();
        let old = store
            .read_manifest(&m.shelf_id)
            .unwrap()
            .changelists
            .unwrap();
        assert_eq!(old.lists[1].paths(), ["doc.txt"]);
        let s = ChangelistStore::new(t.path());
        s.restore_place_snapshot("wt0", &old).unwrap();
        let tagged = serde_json::to_value(s.snapshot_place("wt0").unwrap().unwrap()).unwrap();
        assert_eq!(tagged["schema"], 2);
        let decoded: ShelfChangelistSnapshot = serde_json::from_value(tagged).unwrap();
        assert_eq!(decoded.lists, old.lists);
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
}
fn blob() -> Base {
    Base::Blob {
        algorithm: ObjectFormat::Sha1,
        oid: vec![0xab; 20],
    }
}
fn keys() -> Vec<HunkKey> {
    HunkKey::from_u0(
        b"doc",
        blob(),
        b"@@ -1 +1 @@\n@@ -3 +3 @@\n",
        b"a\nb\nc\n",
        b"A\nb\nC\n",
    )
    .unwrap()
}
#[test]
fn stable_matching_and_exact_wire() {
    let lf = keys();
    let crlf = HunkKey::from_u0(
        b"doc",
        blob(),
        b"@@ -1 +1 @@\n@@ -3 +3 @@\n",
        b"a\r\nb\r\nc\r\n",
        b"A\r\nb\r\nC\r\n",
    )
    .unwrap();
    assert_eq!(lf, crlf);
    assert_eq!(lf[0].old_start0, 0);
    assert_eq!(lf[1].old_start0, 2);
    assert_ne!(lf[0].before, lf[1].before);
    assert_ne!(lf[0].after, lf[1].after);
    let gap = |base, new: &[u8]| {
        HunkKey::from_u0(b"d\xff", base, b"@@ -0,0 +1 @@", b"", new)
            .unwrap()
            .remove(0)
    };
    let key = gap(Base::Absent, b"x\n");
    assert_ne!(key, gap(blob(), b"x\n"));
    assert_ne!(key.added, gap(Base::Absent, b"x").added);
    let mut wire = serde_json::to_value(&key).unwrap();
    assert_eq!(wire["path"], "64ff");
    assert_eq!(
        serde_json::from_value::<HunkKey>(wire.clone()).unwrap(),
        key
    );
    wire["path"] = json!("64FF");
    assert!(serde_json::from_value::<HunkKey>(wire).is_err());
    assert_ne!(
        Fingerprint::source(0o100644, b"x\n"),
        Fingerprint::source(0o100644, b"x\r\n")
    );
}
#[test]
fn materialize_then_switch_one_cas() {
    let t = tempdir().unwrap();
    let s = ChangelistStore::new(t.path());
    let id = s.create("p", "Docs").unwrap().id;
    let rev = s.read_place("p").unwrap().revision;
    let keys = keys();
    s.set_active_checked("p", &id, Some(rev), &["x".into()], &keys)
        .unwrap();
    let p = s.read_place("p").unwrap();
    assert_eq!(p.revision, rev + 1);
    assert_eq!(p.active_id, id);
    assert_eq!(p.lists[0].paths(), ["x"]);
    assert_eq!(p.lists[0].hunks, keys);
    assert!(
        s.set_active_checked("p", "default", Some(rev), &[], &[])
            .is_err()
    );
    assert_eq!(p, s.read_place("p").unwrap());
}
#[test]
fn split_move_prune_and_changed_base_fallback() {
    let t = tempdir().unwrap();
    let s = ChangelistStore::new(t.path());
    let id = s.create("p", "Docs").unwrap().id;
    let mut keys = keys();
    s.reconcile_place_after_write("p", &["doc".into()], &keys)
        .unwrap();
    s.move_hunks("p", &id, &keys[1..]).unwrap();
    let p = s.reconcile_place("p", &["doc".into()]).unwrap();
    assert_eq!(p.lists[0].hunks, keys[..1]);
    assert_eq!(p.lists[1].hunks, keys[1..]);
    keys[1].base = Base::Blob {
        algorithm: ObjectFormat::Sha256,
        oid: vec![3; 32],
    };
    let p = s.reconcile_place_after_write("p", &[], &keys[1..]).unwrap();
    assert_eq!(p.lists[0].hunks, keys[1..]);
    assert!(p.lists[1].hunks.is_empty());
    assert_eq!(p.notices.len(), 1);
    assert!(
        s.reconcile_place_after_write("p", &[], &[])
            .unwrap()
            .anchors
            .is_empty()
    );
}
#[test]
fn concurrent_switch_rejects_stale_revision() {
    let t = tempdir().unwrap();
    let s = ChangelistStore::new(t.path());
    let a = s.create("p", "A").unwrap().id;
    let b = s.create("p", "B").unwrap().id;
    let rev = s.read_place("p").unwrap().revision;
    let gate = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let switch = |id: &str| {
            gate.wait();
            s.set_active_checked("p", id, Some(rev), &[id.into()], &[])
                .is_ok()
        };
        let left = scope.spawn(move || switch(&a));
        let right = scope.spawn(move || switch(&b));
        assert_ne!(left.join().unwrap(), right.join().unwrap());
    });
    let p = s.read_place("p").unwrap();
    assert_eq!(p.revision, rev + 1);
    assert_eq!(p.lists[0].paths, [p.active_id]);
}
#[test]
fn exact_selection_does_not_follow_changed_bytes() {
    let t = tempdir().unwrap();
    let s = ChangelistStore::new(t.path());
    let mut keys = keys();
    s.reconcile_place_after_write("p", &[], &keys).unwrap();
    let mut snap = s.snapshot_place("p").unwrap().unwrap();
    snap.place.selection.included.push(
        SelectionKey::from_lines(
            keys[0].clone(),
            Layer::HeadWork,
            0o100644,
            b"A\nb\nC\n",
            [(0, false, b"a\n".as_slice())],
        )
        .unwrap(),
    );
    s.restore_place_snapshot("p", &snap).unwrap();
    keys[0].added = keys[1].added;
    let after = s.reconcile_place_after_write("p", &[], &keys).unwrap();
    assert!(after.selection.included.is_empty());
}
#[test]
fn aliases_and_namespaces() {
    let t = tempdir().unwrap();
    let root = t.path();
    let common = root.join(".git");
    let linked = root.join("wt0");
    let admin = common.join("worktrees/wt0");
    fs::create_dir_all(&admin).unwrap();
    fs::create_dir(&linked).unwrap();
    fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", admin.display()),
    )
    .unwrap();
    assert_eq!(resolve_place_id(root, &common, None), "wt0");
    assert_eq!(resolve_place_id(&linked, &common, None), "linked:wt0");
    assert_eq!(resolve_place_id(&linked, &common, Some("family")), "family");
    let s = ChangelistStore::new(&common);
    s.create("wt0", "Primary").unwrap();
    assert_eq!(
        s.checkout_place("linked:wt0", &linked, false)
            .unwrap()
            .lists
            .len(),
        1
    );
    s.create(linked.to_str().unwrap(), "Linked").unwrap();
    s.checkout_place("linked:wt0", &linked, true).unwrap();
    assert_eq!(s.read_place("linked:wt0").unwrap().lists[1].name, "Linked");
    s.create(linked.to_str().unwrap(), "Conflict").unwrap();
    assert!(s.checkout_place("linked:wt0", &linked, true).is_err());
}
#[test]
fn default_names_are_reserved() {
    let t = tempdir().unwrap();
    let s = ChangelistStore::new(t.path());
    let id = s.create("p", "Docs").unwrap().id;
    let p = s.read_place("p").unwrap();
    for name in ["DEFAULT", "Changes", "ИзМЕНения"] {
        assert_eq!(resolve_list_id(&p, name), Some("default"));
        assert!(s.create("p", name).is_err());
        assert!(s.rename("p", &id, name).is_err());
    }
    assert_eq!(p.lists[0].display_name(true), "Изменения");
}
#[test]
fn workflow_scope_and_literal_template() {
    let t = tempdir().unwrap();
    let root = t.path();
    let common = root.join(".git");
    let user = root.join("user.toml");
    fs::create_dir(root.join(".vibe")).unwrap();
    fs::write(root.join(".vibe/settings.toml"),"[vibe.git]\ncommit-mode='changelists'\naccept-commits-immediately=true\naccept-run-hooks=false").unwrap();
    let resolve = || resolve_git_settings(&common, &user).unwrap();
    let initial = resolve();
    assert_eq!(initial.origin, SettingsOrigin::Default);
    assert_eq!(initial.commit_mode, CommitMode::Staging);
    assert!(
        !initial.accept_commits_immediately
            && initial.accept_run_hooks
            && initial.delete_empty_inactive_on_commit
    );
    assert_eq!(initial.accept_message("x"), "edit: x");
    fs::write(&user,"[vibe.git]\ncommit-mode='changelists'\naccept-message-template='safe: {path}'\naccept-commits-immediately=true\naccept-run-hooks=false\ndelete-empty-inactive-on-commit=false").unwrap();
    assert_eq!(resolve().origin, SettingsOrigin::UserL1);
    assert_eq!(
        resolve().accept_message("$(x)\n{path}"),
        "safe: $(x) {path}"
    );
    save_git_settings(&common, Some(CommitMode::Staging)).unwrap();
    let sibling = resolve_git_settings(&root.join(".git/."), &user).unwrap();
    assert_eq!(sibling.origin, SettingsOrigin::RepoOverride);
    assert_eq!(sibling.commit_mode, CommitMode::Staging);
    assert!(
        sibling.accept_commits_immediately
            && !sibling.accept_run_hooks
            && !sibling.delete_empty_inactive_on_commit
    );
    clear_git_settings(&common).unwrap();
    assert_eq!(resolve().commit_mode, CommitMode::Changelists);
}
