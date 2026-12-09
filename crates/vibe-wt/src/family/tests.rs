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
fn wtf_cas_and_corrupt_json_never_reset() {
    let dir = tempfile::tempdir().unwrap();
    let s = FamilyStore::new(dir.path());
    let path = dir.path().join("vwt/family.json");
    s.change(|d| {
        d.allocate()?;
        Ok(())
    })
    .unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(b' ');
    fs::write(&path, &bytes).unwrap();
    let mut attempts = 0;
    let (_, after) = s
        .change(|d| {
            attempts += 1;
            if attempts == 1 {
                bytes.push(b'\n');
                fs::write(&path, &bytes).unwrap()
            }
            d.allocate()
        })
        .unwrap();
    assert_eq!(attempts, 2);
    assert_eq!(after.revision, 2);
    assert_eq!(
        after.prev_sha256,
        Some(format!("{:x}", Sha256::digest(&bytes)))
    );
    let unknown = serde_json::to_string(&FamilyDocument { schema: 2, ..after }).unwrap();
    for bad in ["{", &unknown, "{}"] {
        fs::write(&path, bad).unwrap();
        assert!(s.change(|d| d.allocate()).is_err());
        assert_eq!(fs::read(&path).unwrap(), bad.as_bytes())
    }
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
