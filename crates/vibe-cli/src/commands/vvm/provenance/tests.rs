use super::super::model::{Kind, Profile, VersionId};
use super::*;
use crate::commands::vvm::store::{INDEX_BINARY_NAME, JSONSLUG_BINARY_NAME};

fn source_root(root: &Path) {
    std::fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
    std::fs::create_dir_all(root.join("crates/vibe-cli")).unwrap();
}

fn record(origin: Origin, source_path: Option<String>) -> InstallRecord {
    InstallRecord {
        kind: Kind::Tag,
        id: "1.0.0".into(),
        instance: 4,
        commit: "a".repeat(40),
        toolchain: "prebuilt".into(),
        profile: Profile::Release,
        installed_at: "now".into(),
        origin,
        source_path,
        payload_sha256: Some("b".repeat(64)),
        distribution_manifest_sha256: None,
    }
}

#[test]
fn binary_source_is_instance_owned_and_never_taken_from_cwd() {
    let temp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(temp.path().join("opt"));
    let record = record(Origin::Binary, None);
    let source = store.instance_source_dir(&record.version_id(), record.instance);
    std::fs::create_dir_all(&source).unwrap();
    let wrong = temp.path().join("wrong-worktree");
    std::fs::create_dir_all(&wrong).unwrap();
    source_root(&wrong);

    let actual = resolve_source_path(&store, Some(&record), None, Some(&wrong)).unwrap();
    assert_eq!(actual, source.canonicalize().unwrap());
}

#[test]
fn source_execution_uses_executable_git_root_before_cwd() {
    let temp = tempfile::tempdir().unwrap();
    let running = temp.path().join("running");
    let cwd = temp.path().join("cwd");
    std::fs::create_dir_all(running.join("target/debug")).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    source_root(&running);
    source_root(&cwd);
    let executable = running.join("target/debug/vibe");
    let store = VersionStore::new(temp.path().join("opt"));

    let actual = resolve_source_path(&store, None, Some(&executable), Some(&cwd)).unwrap();
    assert!(selfloc::same_location(actual, &running));
}

#[test]
fn external_recorded_worktree_beats_an_unrelated_cwd() {
    let temp = tempfile::tempdir().unwrap();
    let linked = temp.path().join("linked");
    let cwd = temp.path().join("cwd");
    std::fs::create_dir_all(&linked).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    source_root(&linked);
    source_root(&cwd);
    let record = record(
        Origin::External,
        Some(linked.canonicalize().unwrap().display().to_string()),
    );
    let store = VersionStore::new(temp.path().join("opt"));

    let actual = resolve_source_path(&store, Some(&record), None, Some(&cwd)).unwrap();
    assert!(selfloc::same_location(actual, &linked));
    assert_eq!(record.version_id(), VersionId::new(Kind::Tag, "1.0.0"));
}

#[test]
fn direct_worktree_binary_beats_an_active_binary_instance_for_identity_and_which() {
    let temp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(temp.path().join("opt"));
    let active = record(Origin::Binary, None);
    store.record_install(active.clone()).unwrap();
    let active_home = store.instance_dir(&active.version_id(), active.instance);
    std::fs::create_dir_all(active_home.join("bin")).unwrap();
    std::fs::write(
        store.binary_path(&active.version_id(), active.instance),
        b"managed",
    )
    .unwrap();
    store.write_current(&active_home).unwrap();

    let worktree = temp.path().join("other-worktree");
    let executable = worktree.join("target/debug/vibe.exe");
    std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
    source_root(&worktree);
    std::fs::write(&executable, b"source-run").unwrap();
    let commit = "c".repeat(40);
    let running = running_identity_at(&store, &executable, |_| Some(commit.clone()))
        .unwrap()
        .unwrap();
    let RunningIdentity::Source(source) = &running else {
        panic!("worktree executable must be source identity")
    };
    assert!(selfloc::same_location(&source.source, &worktree));
    assert_eq!(source.commit, commit);

    let (which_vibe, selector) =
        which_resolution(&store, Some(&running), Some(&active), "vibe", None).unwrap();
    assert!(selfloc::same_location(which_vibe, &executable));
    assert!(selector.is_none(), "source executions invent no local #N");
    let (installed, selector) =
        which_resolution(&store, None, Some(&active), "vibe", None).unwrap();
    assert_eq!(
        installed,
        store.binary_path(&active.version_id(), active.instance)
    );
    assert_eq!(selector, Some(active.selector().to_string()));
    assert!(which_resolution(&store, None, None, "vibe", None).is_err());
    let (which_source, _) =
        which_resolution(&store, Some(&running), Some(&active), "source", None).unwrap();
    assert!(selfloc::same_location(which_source, &worktree));
    let error = which_resolution(&store, Some(&running), Some(&active), "vibe-index", None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("is not built"));
    let slug = executable.with_file_name(JSONSLUG_BINARY_NAME);
    assert!(which_resolution(&store, Some(&running), Some(&active), "jsonslug", None).is_err());
    std::fs::write(&slug, b"source").unwrap();
    assert_eq!(
        which_resolution(&store, Some(&running), Some(&active), "jsonslug", None).unwrap(),
        (slug, None)
    );
    let stored = active_home.join("bin").join(JSONSLUG_BINARY_NAME);
    std::fs::write(&stored, b"installed").unwrap();
    assert_eq!(
        which_resolution(&store, None, Some(&active), "jsonslug", None).unwrap(),
        (stored, Some(active.selector().to_string()))
    );
    let sibling = executable.with_file_name(INDEX_BINARY_NAME);
    std::fs::write(&sibling, b"index").unwrap();
    let (which_index, _) =
        which_resolution(&store, Some(&running), Some(&active), "vibe-index", None).unwrap();
    assert!(selfloc::same_location(which_index, sibling));
    assert_eq!(
        store.active().unwrap().unwrap().selector(),
        active.selector()
    );
}

#[test]
fn active_and_running_installed_markers_are_independent() {
    let active = record(Origin::Binary, None);
    let mut running = active.clone();
    running.instance += 1;
    let states = |record: &InstallRecord, running: &InstallRecord| {
        let marks = marks(record, Some(&active), Some(running));
        (marks.active, marks.running)
    };
    assert_eq!(states(&active, &running), (true, false));
    assert_eq!(states(&running, &running), (false, true));
    assert_eq!(states(&active, &active), (true, true));
}

#[test]
fn slash_branch_running_binary_maps_to_its_exact_installed_identity() {
    let temp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(temp.path().join("opt"));
    let mut record = record(Origin::External, Some("/source".into()));
    record.kind = Kind::Branch;
    record.id = "feature/versions/topic".into();
    record.instance = 7;
    let home = store.instance_dir(&record.version_id(), record.instance);
    let executable = home.join("bin").join(super::super::store::BINARY_NAME);
    std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
    std::fs::write(&executable, b"vibe").unwrap();
    store.record_install(record.clone()).unwrap();
    let location = selfloc::derive_self(Some(&executable)).unwrap();
    assert!(selfloc::same_location(&location.home, &home));
    assert_eq!(
        store.record_at(&location.home).unwrap(),
        Some(record.clone()),
        "home={home:?} derived={:?}",
        location.home
    );

    let identity = running_identity_at(&store, &executable, |_| None)
        .unwrap()
        .unwrap();
    assert_eq!(identity, RunningIdentity::Installed(record));
}
