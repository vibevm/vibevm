//! Real Git fixtures: deliberately stop at copy verification and repair boundaries.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::process::Command;
fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn run(fault: &str, cross: bool) {
    let a = tempfile::tempdir().unwrap();
    let dest_parent = if cross {
        #[cfg(target_os = "linux")]
        {
            let Ok(d) = tempfile::tempdir_in("/dev/shm") else {
                return;
            };
            if same_volume(a.path(), d.path()).unwrap() {
                return;
            }
            d
        }
        #[cfg(not(target_os = "linux"))]
        {
            return;
        }
    } else {
        tempfile::tempdir().unwrap()
    };
    let main = a.path().join("main");
    let old = a.path().join("linked");
    let new = dest_parent.path().join("new");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    git(
        &main,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.org",
            "commit",
            "--allow-empty",
            "-qm",
            "base",
        ],
    );
    git(
        &main,
        &["worktree", "add", "-qb", "topic", old.to_str().unwrap()],
    );
    let repo = RepoContext::discover(&main).unwrap();
    fs::write(repo.git_common_dir.join("info/exclude"), b"ignored\n").unwrap();
    fs::write(old.join("ignored"), b"original").unwrap();
    let res = transaction(
        &repo,
        &old,
        &new,
        Ownership::Released,
        false,
        Duration::ZERO,
        None,
        |_, _| Ok(()),
        |at, m| {
            match (fault, at) {
                ("drift", "copied") => fs::write(m.old.join("ignored"), b"changed").unwrap(),
                ("mismatch", "copied") => fs::write(m.stage.join("ignored"), b"other").unwrap(),
                ("repair", "repair") => return Err(refused(&m.new, "simulated repair failure")),
                _ => {}
            }
            Ok(())
        },
    );
    if fault.is_empty() {
        let report = res.unwrap();
        assert_eq!(report["phase"], "done");
        assert!(!old.exists());
        assert_eq!(fs::read(new.join("ignored")).unwrap(), b"original");
        verify_ownership_backlink(&repo, &new).unwrap();
    } else {
        assert!(res.is_err());
        assert!(old.join(".git").is_file());
        assert_eq!(
            fs::read(old.join("ignored")).unwrap(),
            if fault == "drift" {
                b"changed".as_slice()
            } else {
                b"original".as_slice()
            }
        );
        assert_eq!(new.exists(), fault == "repair");
    }
}
#[test]
fn same_volume_move() {
    run("", false);
}
#[test]
fn cross_verified_quarantine() {
    run("", true);
}
#[test]
fn copy_mismatch_preserves_source() {
    run("mismatch", true);
}
#[test]
fn source_drift_preserves_source() {
    run("drift", true);
}
#[test]
fn repair_failure_preserves_source() {
    run("repair", true);
}
