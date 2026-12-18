#![deny(unsafe_code)]
use flate2::read::ZlibDecoder;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use vibe_wt::{
    local_history::*,
    ops_promote::promote,
    ops_relocate::{Ownership, relocate},
    *,
};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}
fn fixture() -> (tempfile::TempDir, PathBuf, RepoContext) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().canonicalize().unwrap().join("parent");
    fs::create_dir(&p).unwrap();
    git(&p, &["init", "-qb", "main"]);
    git(&p, &["config", "user.name", "Tester"]);
    git(&p, &["config", "user.email", "tester@example.invalid"]);
    fs::write(p.join("file"), "original\n").unwrap();
    git(&p, &["add", "file"]);
    git(&p, &["commit", "-qm", "initial"]);
    let repo = RepoContext::discover(&p).unwrap();
    (t, p, repo)
}
fn store(r: &RepoContext) -> LocalHistoryStore {
    LocalHistoryStore::open_git(&r.git_common_dir, HistoryPrefs::default()).unwrap()
}
fn key(p: &Path) -> &str {
    p.to_str().unwrap()
}
fn record(s: &LocalHistoryStore, p: &Path, bytes: &[u8]) {
    s.record_bytes(RecordRequest {
        worktree_key: key(p),
        rel_path: Path::new("file"),
        bytes,
        reason: HistoryReason::Save,
        label: None,
        op_id: None,
        is_delete: false,
    })
    .unwrap();
}
fn files(p: &Path) -> Vec<PathBuf> {
    let mut all = vec![];
    for e in fs::read_dir(p).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            all.extend(files(&path))
        } else {
            all.push(path)
        }
    }
    all.sort();
    all
}
fn blobs(r: &RepoContext) -> Vec<(PathBuf, Vec<u8>)> {
    files(&r.git_common_dir.join("vwt/history/blobs"))
        .into_iter()
        .map(|p| {
            let data = fs::read(&p).unwrap();
            (p, data)
        })
        .collect()
}
fn secrets(p: &Path) -> Vec<String> {
    [
        ".env",
        ".envrc",
        ".gnupg/secring.gpg",
        "secrets.asc",
        "terraform.tfstate.backup",
        ".htpasswd",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| {
        let canary = format!("unique-history-secret-{i}-f395ddbe");
        let f = p.join(name);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, canary.repeat(150)).unwrap();
        canary
    })
    .collect()
}
fn scan(r: &RepoContext, canaries: &[String]) {
    let check = |bytes: &[u8]| {
        for c in canaries {
            assert!(
                !bytes.windows(c.len()).any(|w| w == c.as_bytes()),
                "secret persisted: {c}"
            );
        }
    };
    let mut compressed = 0;
    for path in files(&r.git_common_dir.join("vwt/history")) {
        let bytes = fs::read(&path).unwrap();
        check(&bytes);
        if path.extension().is_some_and(|x| x == "dat") {
            let mut rest = bytes.as_slice();
            while !rest.is_empty() {
                let (header, data) = rest.split_at(85);
                assert_eq!(&header[8..12], b"VWH1");
                let n = u64::from_le_bytes(header[..8].try_into().unwrap()) as usize;
                let (frame, next) = data.split_at(n);
                rest = next;
                if header[76] == 1 {
                    let mut decoded = vec![];
                    ZlibDecoder::new(frame).read_to_end(&mut decoded).unwrap();
                    check(&decoded);
                    compressed += 1;
                } else {
                    assert_eq!(header[76], 0);
                }
            }
        }
    }
    assert!(compressed > 0, "no compressed positive control");
}
#[test]
fn switch_recovers_uncommitted_bytes_and_excludes_secrets() {
    let (_t, p, r) = fixture();
    let env = WtEnv::empty();
    run_branch_create(&p, &env, "topic", None, None, false).unwrap();
    let canaries = secrets(&p);
    let edit = "not in git\n".repeat(200);
    fs::write(p.join("file"), &edit).unwrap();
    let switch = |target: &str| {
        run_switch_in_place(
            &p,
            &env,
            &InPlaceSwitchOptions {
                target: target.into(),
                in_place: None,
                create: false,
                base: None,
                execute: vec![],
                no_cd: true,
                yes: true,
                is_tty: false,
            },
        )
        .unwrap()
    };
    switch("topic");
    assert_eq!(fs::read(p.join("file")).unwrap(), b"original\n");
    let s = store(&r);
    let rel = Path::new("file");
    let entry = s
        .list_file(key(&p), rel)
        .unwrap()
        .entries
        .into_iter()
        .find(|e| e.reason == HistoryReason::SwitchInPlace)
        .unwrap();
    switch("main");
    assert_eq!(fs::read(p.join(rel)).unwrap(), edit.as_bytes());
    assert_eq!(
        s.show_revision(key(&p), rel, format!("id:{}", entry.id))
            .unwrap()
            .1,
        edit.as_bytes()
    );
    scan(&r, &canaries);
}
#[test]
fn relocate_then_promote_preserves_both_lineages_without_blob_writes() {
    let (_t, p, r) = fixture();
    let wt = p.with_file_name("wt");
    let moved = p.with_file_name("moved");
    git(&p, &["worktree", "add", "-qb", "topic", key(&wt)]);
    let s = store(&r);
    record(&s, &wt, b"one");
    record(&s, &wt, b"two");
    record(&s, &p, b"main");
    let before = blobs(&r);
    let rel = Path::new("file");
    let ids = |root: &Path| {
        s.list_file(key(root), rel)
            .unwrap()
            .entries
            .into_iter()
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let topic = ids(&wt);
    assert_eq!(topic.len(), 2);
    let main = ids(&p);
    relocate(
        &r,
        &wt,
        &moved,
        Ownership::AttestedRelease,
        false,
        false,
        Duration::ZERO,
        None,
    )
    .unwrap();
    assert_eq!(ids(&moved), topic);
    assert!(ids(&wt).is_empty());
    assert_eq!(blobs(&r), before);
    promote(&r, &p, &moved, false, Duration::ZERO).unwrap();
    assert_eq!(ids(&p), topic);
    assert_eq!(ids(&moved), main);
    assert_eq!(blobs(&r), before);
}
#[test]
fn dirty_child_reuses_parent_blob_without_secrets() {
    let (_t, p, r) = fixture();
    let child = p.with_file_name("child");
    let canaries = secrets(&p);
    let edit = "edited\n".repeat(160);
    fs::write(p.join("file"), &edit).unwrap();
    let s = store(&r);
    record(&s, &p, edit.as_bytes());
    let before = blobs(&r);
    run_switch(
        &p,
        &WtEnv::empty(),
        &SwitchOptions {
            target: "topic".into(),
            child: true,
            path: Some(child.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(fs::read(child.join("file")).unwrap(), edit.as_bytes());
    let (entry, data) = s.show_revision(key(&child), Path::new("file"), 1).unwrap();
    assert_eq!(entry.reason, HistoryReason::Transferred);
    assert_eq!(data, edit.as_bytes());
    assert_eq!(blobs(&r), before);
    scan(&r, &canaries);
}
#[test]
fn advance_and_undo_filter_secrets() {
    let (_t, p, r) = fixture();
    let wt = p.with_file_name("wt");
    git(&p, &["worktree", "add", "-qb", "topic", key(&wt)]);
    fs::write(wt.join("feature"), "new").unwrap();
    git(&wt, &["add", "feature"]);
    git(&wt, &["commit", "-qm", "feature"]);
    let canaries = secrets(&p);
    let edit = "keep this\n".repeat(200);
    fs::write(p.join("file"), &edit).unwrap();
    let env = WtEnv::empty();
    let a = run_advance(
        &wt,
        &env,
        &AdvanceOptions {
            target: Some("main".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let s = store(&r);
    let rel = Path::new("file");
    let (e, bytes) = s.show_revision(key(&p), rel, 1).unwrap();
    assert_eq!(e.reason, HistoryReason::BeforeAdvance);
    assert_eq!(bytes, edit.as_bytes());
    run_undo(
        &p,
        &env,
        &UndoOptions {
            op_id: a.undo_id,
            dry_run: false,
            list: false,
        },
    )
    .unwrap();
    assert!(!p.join("feature").exists());
    assert_eq!(fs::read(p.join(rel)).unwrap(), edit.as_bytes());
    scan(&r, &canaries);
}
#[test]
fn interrupted_frame_leaves_committed_revision_writable_and_restorable() {
    let (_t, p, r) = fixture();
    record(&store(&r), &p, b"old\npayload");
    let pack = blobs(&r).remove(0).0;
    let mut f = fs::OpenOptions::new().append(true).open(pack).unwrap();
    f.write_all(b"\x40\0\0\0\0\0\0\0VWH1unfinished").unwrap();
    f.sync_all().unwrap();
    drop(f);
    let s = store(&r);
    let rel = Path::new("file");
    assert_eq!(s.show_revision(key(&p), rel, 1).unwrap().1, b"old\npayload");
    fs::remove_file(p.join(rel)).unwrap();
    s.restore_revision(&p, key(&p), rel, 1, "restore").unwrap();
    assert_eq!(fs::read(p.join(rel)).unwrap(), b"old\npayload");
    record(&s, &p, b"new");
    assert_eq!(store(&r).show_revision(key(&p), rel, 1).unwrap().1, b"new");
}
#[test]
fn interrupted_tree_delete_keeps_every_file_recoverable() {
    let (_t, p, r) = fixture();
    fs::create_dir_all(p.join("tree/sub")).unwrap();
    let paths: Vec<_> = (0..12u8)
        .map(|i| (PathBuf::from(format!("tree/sub/{i}")), vec![i, 0, 255]))
        .collect();
    for (rel, data) in &paths {
        fs::write(p.join(rel), data).unwrap();
    }
    store(&r)
        .capture_before_delete_tree(&p, key(&p), &["tree".into()], "delete", &|_| false)
        .unwrap();
    for (rel, _) in paths.iter().take(6) {
        fs::remove_file(p.join(rel)).unwrap();
    }
    let s = store(&r);
    for (rel, data) in paths {
        if !p.join(&rel).exists() {
            s.restore_revision(&p, key(&p), &rel, 1, "recover").unwrap();
        }
        assert_eq!(fs::read(p.join(rel)).unwrap(), data);
    }
}

#[test]
fn clean_advance_records_only_a_marker() {
    let (_t, p, r) = fixture();
    let wt = p.with_file_name("wt");
    git(&p, &["worktree", "add", "-qb", "topic", key(&wt)]);
    fs::write(wt.join("file"), "updated").unwrap();
    git(&wt, &["commit", "-qam", "update"]);
    run_advance(
        &wt,
        &WtEnv::empty(),
        &AdvanceOptions {
            target: Some("main".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let entries = store(&r)
        .timeline(WorktreeScope::One(key(&p).into()))
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].is_marker_only);
    assert_eq!(entries[0].reason, HistoryReason::BeforeAdvance);
    assert!(blobs(&r).is_empty());
}
