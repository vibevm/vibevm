specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::*;

#[test]
fn pinned_lock_is_persistent_and_serializes_writers() {
    let root = tempfile::tempdir().unwrap();
    let project = Project::open(root.path()).unwrap();
    let dir = project.dir(&["info"], true).unwrap();
    let guard = dir.lock(".vibe-stealth-exclude.lock").unwrap();
    let path = dir.join(".vibe-stealth-exclude.lock");
    assert!(path.is_file());
    let root_path = root.path().to_owned();
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let project = Project::open(&root_path).unwrap();
        let dir = project.dir(&["info"], false).unwrap();
        let _guard = dir.lock(".vibe-stealth-exclude.lock").unwrap();
        tx.send(()).unwrap();
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(100))
            .is_err()
    );
    drop(guard);
    rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    thread.join().unwrap();
    assert!(path.is_file());
    assert!(!root.path().join(".vibe").exists());
}

#[cfg(unix)]
#[test]
fn pinned_lock_refuses_symlink_and_rechecks_replaced_inode() {
    let root = tempfile::tempdir().unwrap();
    let project = Project::open(root.path()).unwrap();
    let dir = project.root_dir().unwrap();
    std::os::unix::fs::symlink("missing", root.path().join("linked.lock")).unwrap();
    assert!(dir.lock("linked.lock").is_err());
    crate::arm_before_lock(Some(Box::new(|parent, name| {
        std::fs::rename(parent.join(name), parent.join("displaced.lock")).unwrap();
        std::fs::write(parent.join(name), b"").unwrap();
    })));
    let guard = dir.lock("checked.lock").unwrap();
    drop(guard);
    assert!(root.path().join("checked.lock").is_file());
    assert!(root.path().join("displaced.lock").is_file());
}
