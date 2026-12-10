//! Witnesses for schema corruption, exact-byte CAS, strict decoding, and contention.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    time::{Duration, Instant},
};

fn node(i: u64, parent: &str) -> FamilyNode {
    FamilyNode {
        id: format!("wt{i}"),
        parent_id: Some(parent.into()),
        git_id: format!("worktrees/{i}"),
        path: std::env::temp_dir()
            .join(i.to_string())
            .to_str()
            .unwrap()
            .into(),
        branch: None,
        created_from_oid: None,
        transfer_mode: TransferMode::Discovered,
        rainbow_slot: i,
        reparented_from: None,
        created_at_ms: 0,
    }
}
#[test]
fn wtf_graph_validator_rejects_cycles_and_duplicate_ids() {
    let mut d = FamilyDocument {
        next_id: 3,
        ..Default::default()
    };
    d.nodes.insert("wt1".into(), node(1, "wt2"));
    d.nodes.insert("wt2".into(), node(2, "wt1"));
    assert!(d.validate().is_err());
    d.nodes.get_mut("wt1").unwrap().parent_id = None;
    d.validate().unwrap();
    d.nodes.get_mut("wt2").unwrap().git_id = "worktrees/1".into();
    assert!(d.validate().is_err());
    d.nodes.insert("wt2".into(), node(1, "wt1"));
    assert!(d.validate().is_err());
}
#[test]
fn wtf_corrupt_legacy_json_never_reset() {
    let dir = tempfile::tempdir().unwrap();
    let s = FamilyStore::new(dir.path());
    let parent = dir.path().join("vwt");
    fs::create_dir(&parent).unwrap();
    let path = parent.join("family.json");
    let doc = FamilyDocument {
        revision: 1,
        ..Default::default()
    };
    let unknown = serde_json::to_string(&FamilyDocument { schema: 2, ..doc }).unwrap();
    for bad in [
        "{",
        &unknown,
        "{}",
        &serde_json::to_string(&FamilyDocument::default()).unwrap(),
    ] {
        fs::write(&path, bad).unwrap();
        assert!(s.read().is_err());
        assert!(s.change(|d| d.allocate()).is_err());
        assert!(!s.is_initialized().unwrap());
        assert_eq!(fs::read(&path).unwrap(), bad.as_bytes());
    }
}
#[test]
fn d2_fam_writer_full_and_no_replay() {
    let dir = tempfile::tempdir().unwrap();
    let s = FamilyStore::new(dir.path());
    let (_, empty) = s.change(|_| Ok(())).unwrap();
    assert_eq!(empty, FamilyDocument::default());
    assert!(!s.is_initialized().unwrap());
    assert_eq!(s.writer().unwrap().synchronous_mode().unwrap(), 2);
    let (_, before) = s.change(|d| d.allocate()).unwrap();
    let mut calls = 0;
    let conflict = s
        .change(|d| {
            calls += 1;
            let mut external = s.writer().unwrap();
            let mut other = d.clone();
            other.next_id += 8;
            external
                .write_json(
                    &serde_json::to_vec(&other).unwrap(),
                    &backend::family_specs(),
                    Some(1),
                )
                .unwrap();
            d.allocate()
        })
        .unwrap_err();
    assert!(conflict.to_string().contains("revision conflict"));
    assert_eq!(calls, 1);
    let prev = s.read().unwrap();
    assert_eq!(before.next_id + 8, prev.next_id);
    let (_, after) = s.change(|d| d.allocate()).unwrap();
    assert_eq!(
        after.prev_sha256,
        Some(format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&prev).unwrap())
        ))
    );
}
#[test]
fn wtf_lock_timeout_reports_contention_without_mutation() {
    let dir = tempfile::tempdir().unwrap();
    let s = FamilyStore::new(dir.path());
    let _guard = lock::acquire(dir.path(), Instant::now() + Duration::from_secs(2)).unwrap();
    let start = Instant::now();
    let e = s.change(|d| d.allocate()).unwrap_err();
    assert!(e.to_string().contains("contention"));
    assert!(start.elapsed() >= Duration::from_secs(2));
    assert!(!dir.path().join("vwt/family.json").exists());
    assert!(dir.path().join("vwt/family.lock").exists());
}
#[test]
fn wtf_refuse_invalid_utf8_and_truncated_inventory() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        inventory::parse(dir.path(), b"worktree /bad\xff\0HEAD abc\0detached\0\0")
            .err()
            .unwrap()
            .to_string()
            .contains("non-UTF-8")
    );
    assert!(inventory::parse(dir.path(), b"worktree /truncated\0").is_err());
}
#[cfg(unix)]
#[test]
fn wtf_lock_and_directory_refuse_symlinks() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let s = FamilyStore::new(dir.path());
    let parent = dir.path().join("vwt");
    symlink(outside.path(), &parent).unwrap();
    assert!(s.change(|d| d.allocate()).is_err());
    fs::remove_file(&parent).unwrap();
    fs::create_dir(&parent).unwrap();
    symlink(outside.path().join("absent"), parent.join("family.lock")).unwrap();
    assert!(s.change(|d| d.allocate()).is_err());
    assert!(!outside.path().join("absent").exists());
}
