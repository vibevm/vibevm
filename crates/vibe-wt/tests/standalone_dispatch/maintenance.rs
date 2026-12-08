use super::*;

fn linked(r: &Repo) -> PathBuf {
    let p = r.dir.path().join("linked");
    git(
        &r.root,
        &["worktree", "add", "-qb", "topic", p.to_str().unwrap()],
    );
    p
}
// Do not weaken the production OS probe to make multi-user CI look quiescent.
// A partial/unavailable probe must preserve the original checkout and branch.
fn guarded(r: &Repo, args: &[&str], source: &Path) -> Option<Value> {
    let o = r.cmd().arg("--json").args(args).output().unwrap();
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        if err.contains("inspection blocked")
            && (err.contains("coverage: Partial") || err.contains("coverage: Unavailable"))
        {
            assert!(source.join(".git").exists());
            eprintln!(
                "OS preflight refused (partial/unavailable); preserved {}",
                source.display()
            );
            return None;
        }
    }
    Some(serde_json::from_slice(&ok(o).stdout).unwrap())
}
#[test]
fn promote_exchanges_branches_or_preserves_both_on_incomplete_inspection() {
    let r = Repo::new();
    let tree = linked(&r);
    let completed = guarded(&r, &["step", "promote", "topic"], &tree).is_some();
    assert_eq!(
        git(&r.root, &["branch", "--show-current"]),
        if completed { "topic" } else { "main" }
    );
    assert_eq!(
        git(&tree, &["branch", "--show-current"]),
        if completed { "main" } else { "topic" }
    );
}
#[test]
fn relocation_checks_real_ownership_independent_of_force() {
    let r = Repo::new();
    let tree = linked(&r);
    let dest = r.dir.path().join("moved");
    let args = [
        "step",
        "relocate",
        "topic",
        "--to",
        dest.to_str().unwrap(),
        "--force",
    ];
    fs::write(tree.join(".orca-worktree"), "").unwrap();
    let err = r.out(&args);
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stderr).contains("--ownership-released"));
    let err = r
        .cmd()
        .env("ORCA_TERMINAL_HANDLE", "managed")
        .args(args)
        .arg("--ownership-released")
        .output()
        .unwrap();
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stderr).contains("Orca"));
    assert!(!dest.exists());
    fs::remove_file(tree.join(".orca-worktree")).unwrap();
    if guarded(&r, &args, &tree).is_some() {
        assert!(!tree.exists());
        assert_eq!(git(&dest, &["branch", "--show-current"]), "topic");
    } else {
        assert!(!dest.exists());
    }
}
#[test]
fn deferred_removal_and_trash_commands() {
    let r = Repo::new();
    let tree = linked(&r);
    assert_eq!(r.json(&["trash", "empty", "--dry-run"])["dry_run"], true);
    assert!(r.json(&["trash", "status"]).is_array());
    let err = r.out(&["remove", "topic", "--kill-holders", "--reap"]);
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stderr).contains("--yes"));
    if let Some(row) = guarded(&r, &["remove", "topic", "--reap", "--keep-branch"], &tree) {
        assert_eq!(row["foreground_drained"], false);
        assert!(!tree.join(".git").exists());
    }
    r.json(&["trash", "empty", "--wait"]);
    assert!(r.json(&["trash", "status"]).is_array());
}
#[cfg(target_os = "linux")]
#[test]
fn cross_device_repair_failure_preserves_verified_source() {
    use std::os::unix::fs::MetadataExt;
    let r = Repo::new();
    let tree = linked(&r);
    let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    if tree.metadata().unwrap().dev() == other.path().metadata().unwrap().dev() {
        return;
    }
    let dest = other.path().join("destination");
    let bin = r.dir.path().join("fault");
    fs::create_dir(&bin).unwrap();
    let real = String::from_utf8(
        ok(Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap())
        .stdout,
    )
    .unwrap();
    let marker = bin.join("injected");
    executable(
        &bin.join("git"),
        "#!/bin/sh\ncase \" $* \" in *' worktree repair '*) : > \"$FAULT\"; exit 1 ;; esac\nexec \"$REAL_GIT\" \"$@\"\n",
    );
    let path = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let args = [
        "step",
        "relocate",
        "topic",
        "--ownership-released",
        "--to",
        dest.to_str().unwrap(),
    ];
    let o = r
        .cmd()
        .env("PATH", path)
        .env("REAL_GIT", real.trim())
        .env("FAULT", &marker)
        .args(args)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(tree.join(".git").is_file());
    if marker.exists() {
        assert!(dest.join(".git").is_file());
        assert_eq!(r.json(&args)["phase"], "done");
        assert_eq!(git(&dest, &["branch", "--show-current"]), "topic");
    } else {
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            err.contains("inspection blocked")
                && (err.contains("coverage: Partial") || err.contains("coverage: Unavailable")),
            "{err}"
        );
        assert!(!dest.exists());
    }
}
#[cfg(unix)]
#[test]
fn reap_does_not_signal_holder() {
    let r = Repo::new();
    let tree = linked(&r);
    let mut child = Command::new("sleep")
        .arg("30")
        .current_dir(&tree)
        .spawn()
        .unwrap();
    let reap = r.out(&["remove", "topic", "--reap", "--force", "-y"]);
    assert!(child.try_wait().unwrap().is_none());
    assert!(!reap.status.success());
    assert!(String::from_utf8_lossy(&reap.stderr).contains("inspection blocked"));
    assert!(tree.join(".git").exists());
    let opt_in = r.out(&[
        "remove",
        "topic",
        "--reap",
        "--keep-branch",
        "--kill-holders",
        "--yes",
    ]);
    let stopped = child.try_wait().unwrap().is_some();
    if !stopped {
        let _ = child.kill();
    }
    let _ = child.wait();
    if opt_in.status.success() {
        assert!(stopped && !tree.join(".git").exists());
    } else {
        let err = String::from_utf8_lossy(&opt_in.stderr);
        assert!(
            err.contains("manual release required") || err.contains("inspection blocked"),
            "{err}"
        );
        assert!(tree.join(".git").exists());
    }
}
#[cfg(unix)]
#[test]
fn cancel_an_active_supervisor() {
    let r = Repo::new();
    fs::write(
        r.root.join(".vwt.toml"),
        "[hooks]\npost_init = ['sleep 30']\n",
    )
    .unwrap();
    r.json(&["-y", "init", "--background"]);
    let idx = r.json(&["hooks", "status"]);
    let id = idx["worktrees"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()["latest"]
        .as_str()
        .unwrap();
    assert_eq!(r.json(&["hooks", "status", id])["state"], "running");
    r.json(&["hooks", "cancel", id]);
    assert_eq!(
        r.json(&["hooks", "status", id, "--wait"])["state"],
        "cancelled"
    );
}

/// Run explicitly on a non-root Linux host with readable same-UID processes.
/// Unlike a multitenant CI run, partial coverage is a failure, never a skip.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires non-root Linux and complete coverage of the caller's processes"]
fn non_root_mutations_require_no_release_or_escalation() {
    use std::os::unix::fs::MetadataExt;
    assert_ne!(fs::metadata("/proc/self").unwrap().uid(), 0);
    let r = Repo::new();
    let linked = r.dir.path().join("linked");
    git(
        &r.root,
        &["worktree", "add", "-qb", "topic", linked.to_str().unwrap()],
    );
    r.json(&["step", "promote", "topic"]);
    assert_eq!(git(&r.root, &["branch", "--show-current"]), "topic");
    let dest = r.dir.path().join("moved");
    r.json(&["step", "relocate", "main", "--to", dest.to_str().unwrap()]);
    assert!(dest.join(".git").is_file());
    if let Ok(other) = tempfile::tempdir_in("/dev/shm")
        && other.path().metadata().unwrap().dev() != dest.metadata().unwrap().dev()
    {
        let cross = other.path().join("moved");
        r.json(&["step", "relocate", "main", "--to", cross.to_str().unwrap()]);
        assert_eq!(git(&cross, &["branch", "--show-current"]), "main");
        r.json(&["step", "relocate", "main", "--to", dest.to_str().unwrap()]);
    }
    r.json(&["remove", "main", "--reap", "--keep-branch", "-D"]);
    assert!(!dest.join(".git").exists());
}
