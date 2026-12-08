//! Exchange real linked Git worktrees and restart after detach.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::{cell::Cell, fs, process::Command};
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
fn run(collision: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    fs::create_dir(&a).unwrap();
    git(&a, &["init", "-q", "-b", "main"]);
    git(&a, &["config", "user.name", "test"]);
    git(&a, &["config", "user.email", "t@example.org"]);
    fs::write(a.join(".gitignore"), b".idea/\ntarget/\n").unwrap();
    git(&a, &["add", ".gitignore"]);
    git(&a, &["commit", "-qm", "base"]);
    git(
        &a,
        &["worktree", "add", "-qb", "topic", b.to_str().unwrap()],
    );
    fs::create_dir(a.join(".idea")).unwrap();
    fs::create_dir(b.join(".idea")).unwrap();
    fs::write(a.join(".idea/state"), b"A").unwrap();
    fs::write(b.join(".idea/state"), b"B").unwrap();
    let tracked = if collision { ".idea/state" } else { "code" };
    fs::write(b.join(tracked), b"topic").unwrap();
    git(&b, &["add", "-f", tracked]);
    git(&b, &["commit", "-qm", "topic"]);
    let repo = RepoContext::discover(&a).unwrap();
    let count = Cell::new(0);
    let r = exchange(&repo, &a, &b, false, Duration::ZERO, |_, _| {
        let n = count.get();
        count.set(n + 1);
        if n == 1 {
            Err(refused(&b, "simulated interruption"))
        } else {
            Ok(())
        }
    });
    assert!(r.is_err());
    assert_eq!(fs::read(a.join(".idea/state")).unwrap(), b"A");
    if collision {
        assert_eq!(branch(&repo, &b).unwrap().as_deref(), Some("topic"));
        assert!(
            !repo
                .git_common_dir
                .join("vwt/journal/promote.json")
                .exists()
        );
        return;
    }
    assert_eq!(branch(&repo, &b).unwrap(), None);
    exchange(&repo, &a, &b, false, Duration::ZERO, |_, _| Ok(())).unwrap();
    assert_eq!(branch(&repo, &a).unwrap().as_deref(), Some("topic"));
    assert_eq!(branch(&repo, &b).unwrap().as_deref(), Some("main"));
    assert_eq!(fs::read(a.join(".idea/state")).unwrap(), b"A");
    assert_eq!(fs::read(b.join(".idea/state")).unwrap(), b"B");
}
#[test]
fn resume_after_detach() {
    run(false)
}
#[test]
fn collision_before_detach() {
    run(true)
}
