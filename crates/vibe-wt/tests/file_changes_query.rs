#![deny(unsafe_code)]
use std::{fs, process::Command};
use tempfile::TempDir;
use vibe_wt::{
    config::save_git_settings,
    git_client::{ChangelistStore, file_changes::*},
};
struct Repo(TempDir);
impl Repo {
    fn new(base: Option<&str>) -> Self {
        let r = Self(tempfile::tempdir().unwrap());
        r.git(&["init", "-b", "main"]);
        r.git(&["config", "user.name", "Test"]);
        r.git(&["config", "user.email", "test@example.org"]);
        r.git(&["config", "core.autocrlf", "false"]);
        if let Some(b) = base {
            r.stage(b);
            r.git(&["commit", "-m", "base"]);
        }
        r
    }
    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(self.0.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    fn write(&self, data: &str) {
        fs::write(self.0.path().join("f"), data).unwrap();
    }
    fn stage(&self, data: &str) {
        self.write(data);
        self.git(&["add", "f"]);
    }
    fn get(&self) -> FileChanges {
        file_changes(self.0.path(), "place", "f").unwrap()
    }
}
#[test]
fn file_changes_clean_and_refusal() {
    let r = Repo::new(Some("a\n"));
    let q = r.get();
    assert_eq!(q.availability, ChangeAvailability::Clean);
    assert!(q.hunks.is_empty());
    assert!(q.revision.head_oid.is_some());
    assert!(file_changes(r.0.path(), "place", "../f").is_err());
    assert!(matches!(
        file_changes(r.0.path(), "place", "missing")
            .unwrap()
            .availability,
        ChangeAvailability::Unavailable(_)
    ));
}
#[test]
fn file_changes_unstaged_gaps_and_offsets() {
    let r = Repo::new(Some("a\nb\nc\nd\ne\n"));
    r.write("b\nC\nd\ne\nnew\n");
    let q = r.get();
    assert_eq!(q.availability, ChangeAvailability::Tracked);
    let h = q.hunks;
    assert_eq!(h.len(), 3);
    for (h, (kind, a, b)) in h.iter().zip([
        (ChangeKind::DeletedBetween, 0..1, 0..0),
        (ChangeKind::Modified, 2..3, 1..2),
        (ChangeKind::Added, 5..5, 4..5),
    ]) {
        assert_eq!(h.kind, kind);
        assert_eq!(h.head, a);
        assert_eq!(h.index, a);
        assert_eq!(h.disk, b);
        assert_eq!(h.stage, ChangeStage::Unstaged);
    }
}
#[test]
fn file_changes_staged_only_and_reverted_disk() {
    let r = Repo::new(Some("a\nb\n"));
    r.stage("b\n");
    let q = r.get();
    let h = &q.hunks[0];
    assert_eq!(h.stage, ChangeStage::Staged);
    assert_eq!(h.kind, ChangeKind::DeletedBetween);
    assert_eq!(h.disk, 0..0);
    r.write("a\nb\n");
    let again = r.get();
    assert_eq!(again.hunks.len(), 1);
    let x = &again.hunks[0];
    assert_eq!(x.key, h.key);
    assert_eq!(x.stage, ChangeStage::Partial);
    assert_eq!(x.runs.len(), 2);
    assert_eq!(x.disk, 0..1);
    assert_eq!(q.revision.index_digest, again.revision.index_digest);
    assert_ne!(q.revision.disk_digest, again.revision.disk_digest);
}
#[test]
fn file_changes_mm_divergent_and_independent() {
    let r = Repo::new(Some("a\nb\nc\nd\ne\n"));
    r.stage("A\nb\nC\nd\ne\n");
    r.write("X\nb\nC\nd\nE\n");
    let h = r.get().hunks;
    assert_eq!(h.len(), 3);
    assert_eq!(h[0].stage, ChangeStage::Partial);
    assert_eq!(
        h[0].runs.iter().map(|x| x.stage).collect::<Vec<_>>(),
        [RunStage::Staged, RunStage::Unstaged]
    );
    assert_eq!(h[1].stage, ChangeStage::Staged);
    assert_eq!(h[2].stage, ChangeStage::Unstaged);
}
#[test]
fn file_changes_adjacent_runs() {
    let r = Repo::new(Some("a\nb\n"));
    r.stage("A\nb\n");
    r.write("A\nB\n");
    let h = r.get().hunks;
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].stage, ChangeStage::Partial);
    assert_eq!(h[0].runs[0].disk, 0..1);
    assert_eq!(h[0].runs[1].disk, 1..2);
}
#[test]
fn file_changes_split_lists_survive_staging_mode() {
    let r = Repo::new(Some("a\nb\nc\n"));
    r.write("x\nb\ny\n");
    let dir = r.0.path().join(".git");
    let store = ChangelistStore::new(&dir);
    let docs = store.create("place", "Docs").unwrap();
    let key = r.get().hunks[1].key.clone();
    store.move_hunks("place", &docs.id, &[key]).unwrap();
    for mode in [CommitMode::Changelists, CommitMode::Staging] {
        save_git_settings(&dir, Some(mode)).unwrap();
        let saved = store.read_place("place").unwrap();
        let q = r.get();
        assert_eq!(q.mode, mode);
        assert_eq!(q.revision.store_revision, saved.revision);
        assert_eq!(q.hunks[0].list.as_ref().unwrap().id, q.active_list_id);
        let l = q.hunks[1].list.as_ref().unwrap();
        assert_eq!(l.name, "Docs");
        assert!(l.inactive);
        assert!(!q.hunks[1].edited_while_inactive);
        assert_eq!(store.read_place("place").unwrap(), saved);
    }
}
#[test]
fn file_changes_unborn_and_untracked() {
    let r = Repo::new(None);
    r.write("first\n");
    assert_eq!(r.get().availability, ChangeAvailability::UntrackedWholeFile);
    r.stage("first\n");
    let q = r.get();
    assert_eq!(q.revision.head_oid, None);
    assert_eq!(q.hunks[0].head, 0..0);
    assert_eq!(q.hunks[0].stage, ChangeStage::Staged);
}
#[test]
fn file_changes_binary_and_oversize() {
    let r = Repo::new(Some("a"));
    r.stage("a\0b");
    r.write("a");
    assert_eq!(r.get().availability, ChangeAvailability::BinaryOrOversize);
    r.stage("a");
    fs::File::create(r.0.path().join("f"))
        .unwrap()
        .set_len(9 * 1024 * 1024)
        .unwrap();
    assert_eq!(r.get().availability, ChangeAvailability::BinaryOrOversize);
}
#[test]
fn file_changes_conflict() {
    let r = Repo::new(Some("base"));
    r.git(&["checkout", "-b", "other"]);
    r.stage("other");
    r.git(&["commit", "-m", "other"]);
    r.git(&["checkout", "main"]);
    r.stage("main");
    r.git(&["commit", "-m", "main"]);
    assert!(
        !Command::new("git")
            .current_dir(r.0.path())
            .args(["merge", "other"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(r.get().availability, ChangeAvailability::Conflicted);
}
#[test]
fn file_changes_rename() {
    let r = Repo::new(Some("base"));
    r.git(&["mv", "f", "new"]);
    let q = file_changes(r.0.path(), "place", "new").unwrap();
    assert_eq!(q.old_path.as_deref(), Some("f"));
    assert_eq!(q.availability, ChangeAvailability::Tracked);
    assert!(q.hunks.is_empty());
}
