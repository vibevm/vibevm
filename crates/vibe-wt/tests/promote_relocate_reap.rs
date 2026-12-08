use std::{fs, path::Path, process::Command, time::Duration};
use vibe_wt::{
    git::RepoContext,
    lock_guard,
    ops_relocate::{Ownership, relocate},
    ops_trash::{stage_to_trash, trash_empty, trash_status},
};
fn git(p: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
#[test]
fn ledger_does_not_visit_unevidenced_siblings() {
    let t = tempfile::tempdir().unwrap();
    let common = t.path().join("git");
    let root = t.path().join("tree");
    fs::create_dir(&common).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("f"), b"abcd").unwrap();
    let stage = stage_to_trash(&common, &root, "feat", false).unwrap();
    let unknown = stage.staged_path.with_file_name("another-owner");
    fs::write(&unknown, b"keep").unwrap();
    let preview = trash_empty(&common, false, true).unwrap();
    assert!(stage.staged_path.is_dir());
    assert_eq!(preview["entries"][0]["phase"], "ready");
    let r = trash_empty(&common, true, false).unwrap();
    assert_eq!(r["logical_deleted_bytes"], 4);
    assert_eq!(fs::read(unknown).unwrap(), b"keep");
    assert_eq!(trash_status(&common).unwrap()[0]["phase"], "done");
}
#[test]
fn replaced_payload_is_blocked() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("wt");
    fs::create_dir(&src).unwrap();
    let staged = stage_to_trash(t.path(), &src, "f", false)
        .unwrap()
        .staged_path;
    fs::rename(&staged, t.path().join("saved")).unwrap();
    fs::create_dir(&staged).unwrap();
    fs::write(staged.join("different"), b"keep").unwrap();
    assert_eq!(
        trash_empty(t.path(), true, false).unwrap()["blocked_entries"],
        1
    );
    assert!(staged.join("different").is_file());
}
#[test]
fn lock_and_idea_evidence_are_distinct() {
    let t = tempfile::tempdir().unwrap();
    let admin = t.path().join(".git");
    fs::create_dir(&admin).unwrap();
    fs::create_dir(t.path().join(".idea")).unwrap();
    fs::write(admin.join("index.lock"), b"").unwrap();
    let r = lock_guard::inspect(&[(t.path(), &admin)], Duration::ZERO).unwrap();
    assert!(r.hard_blockers.iter().any(|b| b.contains("index.lock")));
    assert!(!r.hard_blockers.iter().any(|b| b.contains(".idea")));
    assert!(
        r.weak_markers
            .contains(&t.path().canonicalize().unwrap().join(".idea"))
    );
}
#[test]
fn force_never_relocates_externally_owned_tree() {
    let t = tempfile::tempdir().unwrap();
    git(t.path(), &["init", "-q"]);
    let repo = RepoContext::discover(t.path()).unwrap();
    let dest = t.path().join("moved");
    let err = relocate(
        &repo,
        t.path(),
        &dest,
        Ownership::Managed,
        false,
        true,
        Duration::ZERO,
        None,
    )
    .unwrap_err();
    assert!(err.to_string().contains("handoff"));
    assert!(!dest.exists());
    assert!(!repo.git_common_dir.join("vwt/journal").exists());
}
#[cfg(target_os = "linux")]
#[test]
fn proc_probe_observes_child_cwd_without_signaling() {
    let t = tempfile::tempdir().unwrap();
    let gitdir = t.path().join(".git");
    fs::create_dir(&gitdir).unwrap();
    let mut child = Command::new("sleep")
        .arg("30")
        .current_dir(t.path())
        .spawn()
        .unwrap();
    let r = lock_guard::inspect(&[(t.path(), &gitdir)], Duration::ZERO);
    let _ = child.kill();
    let _ = child.wait();
    let r = r.unwrap();
    assert!(
        r.holders
            .iter()
            .any(|h| h.pid == child.id() && h.start_time != 0)
    );
}
