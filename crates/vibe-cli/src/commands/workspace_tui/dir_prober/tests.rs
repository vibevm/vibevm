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
    p.tokens.insert(ProbeOwner::FilesLeft, (2, 2, live));
    let send = |generation, sequence, update| {
        tx.send(Reply {
            pane: ProbeOwner::FilesLeft,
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

#[test]
fn wtw1_probe_owners_are_independent_with_identical_generations() {
    let mut p = AsyncDirProber::default();
    let empty = tempfile::tempdir().unwrap();
    for owner in [ProbeOwner::FilesLeft, ProbeOwner::EmbeddedLeft] {
        assert!(p.submit(owner, 1, Listing::Directory(empty.path().into())));
    }
    let mut received = std::collections::HashSet::new();
    while received.len() != 2 {
        let reply = p.rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if matches!(reply.update, Update::Files(..)) {
            assert_eq!(reply.generation, 1);
            let token = &p.tokens[&reply.pane];
            assert!(token.2.load(Ordering::Acquire));
            assert_eq!(reply.sequence, token.1);
            received.insert(reply.pane);
        }
    }
}

#[test]
fn wtw1_inventory_precedes_status_preserves_git_facts_and_reads_family_once() -> anyhow::Result<()>
{
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("main");
    let linked = tmp.path().join("linked");
    fs::create_dir(&root)?;
    let git = |args: &[&str]| -> anyhow::Result<()> {
        let result = Command::new("git").current_dir(&root).args(args).output()?;
        anyhow::ensure!(
            result.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    };
    git(&["init", "-b", "main"])?;
    let list = || {
        let (tx, rx) = mpsc::sync_channel(64);
        phase_a::FAMILY_READS.set(0);
        work(
            Job {
                ticket: Ticket {
                    pane: ProbeOwner::Inventory,
                    generation: 1,
                    sequence: 1,
                    live: Arc::new(AtomicBool::new(true)),
                },
                listing: Listing::Worktrees(root.clone()),
            },
            &tx,
        );
        drop(tx);
        let mut replies = rx.into_iter().map(|r| r.update);
        let Some(Update::WorktreeInventory(inv)) = replies.next() else {
            panic!("expected inventory as first reply")
        };
        let updates: Vec<_> = replies.collect();
        assert!(updates.iter().any(|u| matches!(u, Update::Identity(_))));
        assert_eq!(phase_a::FAMILY_READS.get(), 1);
        (inv, updates)
    };
    let (unborn, _) = list();
    assert_eq!(unborn.common_dir, root.join(".git").canonicalize()?);
    assert_eq!(unborn.rows.len(), 1);
    let row = &unborn.rows[0];
    assert!(row.is_primary && !row.is_detached);
    assert_eq!(row.head, None);
    assert_eq!(row.branch.as_deref(), Some("main"));
    assert!(unborn.family.is_some() && unborn.family_error.is_none());
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "--allow-empty",
        "-m",
        "test",
    ])?;
    git(&["worktree", "add", "--detach", linked.to_str().unwrap()])?;
    git(&["worktree", "lock", linked.to_str().unwrap()])?;
    let vwt = root.join(".git/vwt");
    fs::create_dir_all(&vwt)?;
    for malformed in [b"invalid\x1b[31m".to_vec(), vec![b' '; 1024 * 1024 + 1]] {
        fs::write(vwt.join("family.json"), malformed)?;
        let (inv, updates) = list();
        assert!(updates.iter().any(|u| matches!(u, Update::Status(..))));
        assert!(inv.family.is_none());
        let message = inv.family_error.unwrap();
        assert!(message.contains("family.json") && !message.chars().any(char::is_control));
        assert!(!vwt.join("family.lock").exists());
        let detached = inv.rows.iter().find(|r| r.is_detached).unwrap();
        assert!(detached.is_locked && !detached.is_primary);
        assert_eq!(detached.branch, None);
        assert!(detached.head.is_some());
        assert_eq!(
            detached.head,
            inv.rows.iter().find(|r| r.is_primary).unwrap().head
        );
    }
    Ok(())
}
