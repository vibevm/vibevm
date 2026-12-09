specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use std::{fs, process::Command};
#[test]
fn vfs3_phase_a_reads_vibe_toml_gitdir_detached_and_family_once_per_common_dir_without_git()
-> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let primary = tmp.path().join("main");
    let linked = tmp.path().join("linked");
    let common = primary.join(".git");
    let admin = common.join("worktrees/child");
    fs::create_dir_all(&admin)?;
    fs::create_dir(&linked)?;
    fs::write(
        primary.join("vibe.toml"),
        "[package]\ngroup='org.test'\nname='sample'\n",
    )?;
    fs::write(common.join("HEAD"), "ref: refs/heads/live\n")?;
    fs::write(
        linked.join(".git"),
        "gitdir: ../main/.git/worktrees/child\n",
    )?;
    fs::write(admin.join("commondir"), "../..\n")?;
    fs::write(admin.join("gitdir"), linked.join(".git").to_str().unwrap())?;
    let oid = "a".repeat(40);
    fs::write(admin.join("HEAD"), &oid)?;
    let mut s = phase_a::Snapshot::default();
    let p = s.probe(&primary);
    assert_eq!(p.vibe_coord.as_deref(), Some("org.test/sample"));
    assert_eq!(p.worktree_branch.as_deref(), Some("live"));
    assert!(p.is_primary_worktree);
    let c = s.probe(&linked);
    assert_eq!(c.worktree_branch, Some(oid));
    assert_eq!(c.git_common_dir, p.git_common_dir);
    assert_eq!(s.snapshot_count(), 1);
    fs::write(admin.join("gitdir"), primary.join(".git").to_str().unwrap())?;
    assert!(s.probe(&linked).git_common_dir.is_none());
    fs::write(common.join("HEAD"), "x".repeat(4097))?;
    assert!(s.probe(&primary).git_common_dir.is_none());
    Ok(())
}
#[test]
fn vfs3_phase_b_enforces_timeout_output_cap_generation_cancel_and_identity_patch_guard() {
    let mut cmd = Command::new("git");
    cmd.arg("--version");
    assert!(phase_b::bounded(cmd, Duration::from_secs(2), 2, || true).is_none());
    let mut cmd = Command::new("git");
    cmd.arg("--version");
    assert!(phase_b::bounded(cmd, Duration::ZERO, 1024, || true).is_none());
    let mut p = AsyncDirProber::default();
    let (tx, rx) = mpsc::sync_channel(64);
    p.rx = rx;
    let mut cache = DirMetaCache::default();
    let path = PathBuf::from("dir");
    let live = Arc::new(AtomicBool::new(true));
    p.tokens.insert(1, (2, 2, live));
    let send = |generation, sequence, update| {
        tx.send(Reply {
            pane: 1,
            generation,
            sequence,
            update,
        })
        .unwrap()
    };
    let id = |name: &str| {
        Update::Identity(Box::new(DirMeta {
            path: path.clone(),
            family_id: Some(name.into()),
            ..Default::default()
        }))
    };
    send(1, 1, id("obsolete"));
    send(2, 2, id("accepted"));
    send(2, 1, Update::Status(path.clone(), (99, None)));
    p.drain(&mut cache, |_, _| {});
    let row = cache.get(&path).unwrap();
    assert_eq!(row.family_id.as_deref(), Some("accepted"));
    assert_eq!(row.dirty_summary, None);
    send(2, 2, Update::Status(path.clone(), (3, Some((4, 5)))));
    p.drain(&mut cache, |_, _| {});
    assert_eq!(cache.get(&path).unwrap().dirty_summary, Some(3));
    for _ in 0..17 {
        send(2, 2, Update::Error(String::new()))
    }
    let mut count = 0;
    p.drain(&mut cache, |_, _| count += 1);
    assert_eq!(count, 16);
    p.invalidate();
    assert!(!p.drain(&mut cache, |_, _| panic!()));
}
