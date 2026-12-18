//! Exercise local history through the standalone entry point.
#![deny(unsafe_code)]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::local_history::{HistoryPrefs, HistoryReason, LocalHistoryStore, RecordRequest};
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    store: LocalHistoryStore,
}
impl Fixture {
    fn new(git: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("project");
        fs::create_dir(&root).unwrap();
        let prefs = HistoryPrefs::default();
        let store = if git {
            assert!(
                Command::new("git")
                    .args(["init", "-q"])
                    .current_dir(&root)
                    .status()
                    .unwrap()
                    .success()
            );
            LocalHistoryStore::open_git(&root.join(".git"), prefs)
        } else {
            LocalHistoryStore::open_at(&root.join("data/vwt/history/nogit"), prefs)
        }
        .unwrap();
        Self {
            _dir: dir,
            root,
            store,
        }
    }
    fn key(&self) -> &str {
        self.root.to_str().unwrap()
    }
    fn save(&self, file: &str, bytes: &[u8], deleted: bool) {
        self.store
            .record_bytes(RecordRequest {
                worktree_key: self.key(),
                rel_path: Path::new(file),
                bytes,
                reason: if deleted {
                    HistoryReason::BeforeDelete
                } else {
                    HistoryReason::Save
                },
                label: None,
                op_id: Some("op-12"),
                is_delete: deleted,
            })
            .unwrap();
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
        cmd.current_dir(&self.root)
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("cfg"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("NO_COLOR", "1")
            .arg("history")
            .args(args);
        cmd
    }
    fn bytes(&self, args: &[&str]) -> Vec<u8> {
        let o = self.command(args).output().unwrap();
        assert!(o.status.success(), "{args:?}: {o:?}");
        assert!(!o.stdout.contains(&27) && !o.stderr.contains(&27));
        o.stdout
    }
    fn run(&self, args: &[&str]) -> String {
        String::from_utf8(self.bytes(args)).unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let mut a = args.to_vec();
        a.push("--json");
        serde_json::from_slice(&self.bytes(&a)).unwrap()
    }
}
#[test]
fn revisions_and_reversible_restore() {
    let f = Fixture::new(true);
    assert!(f.run(&["--help"]).contains("watcher"));
    assert_eq!(
        f.json(&["status"]),
        serde_json::from_str::<Value>(&f.run(&["--json", "status"])).unwrap()
    );
    let file = "notes.txt";
    f.save(file, b"first\r\n", false);
    f.save(file, b"second", false);
    fs::write(f.root.join(file), b"outside\n").unwrap();
    let list = f.run(&[file]);
    assert!(list.contains("#1") && list.contains("saved") && list.contains("#2"));
    assert!(!list.contains("id:") && !list.contains("op-12"));
    let status = f.run(&["status"]);
    assert!(
        status.contains("13 B / 1 GiB") && status.contains("0 B / 256 MiB"),
        "{status}"
    );
    assert!(status.contains("over 10 MiB") && !status.contains("10485760"));
    assert_eq!(f.json(&["status"])["max_bytes"], 1073741824);
    let v = f.json(&["list", file]);
    assert_eq!(v, f.json(&[file]));
    assert_eq!(v["entries"][0]["op_id"], "op-12");
    let entry = &v["entries"][0];
    assert_eq!(entry["reason_slug"], "saved");
    let utc = entry["updated_at"].as_str().unwrap();
    assert!(utc.ends_with('Z'));
    assert_eq!(
        chrono::DateTime::parse_from_rfc3339(utc)
            .unwrap()
            .timestamp_millis(),
        entry["updated_at_ms"]
    );
    let id = format!("id:{}", v["entries"][1]["id"]);
    assert_eq!(f.run(&["show", file, "#1"]), "second");
    assert_eq!(f.json(&["show", file, &id])["content"], "first\r\n");
    let diff = f.run(&["show", file, "1", "--diff"]);
    assert!(diff.contains("(#1)") && !diff.contains("id:"));
    assert!(diff.contains("-second") && diff.contains("+outside"));
    let msg = f.run(&["restore", file, &id]);
    assert!(msg.contains("backed up") && !msg.contains("id:"));
    assert_eq!(fs::read(f.root.join(file)).unwrap(), b"first\r\n");
    assert_eq!(f.json(&[file])["entries"][0]["reason"], "BeforeRestore");
    assert_eq!(f.run(&["show", file, "1"]), "outside\n");
    assert!(f.json(&["restore", file, "#1"])["saved_id"].is_number());
    assert_eq!(fs::read(f.root.join(file)).unwrap(), b"outside\n");
}
#[test]
fn labels_and_purge() {
    let f = Fixture::new(true);
    f.save("notes", b"draft", false);
    assert!(f.json(&["label", "start", "--file", "notes"])["id"].is_number());
    assert!(f.run(&["notes"]).contains("start"));
    assert_eq!(f.run(&["label", "project"]), "Pinned project\n");
    assert_eq!(f.json(&["status"])["labeled_count"], 2);
    assert_eq!(f.json(&["gc"])["removed_entries"], 0);
    assert_eq!(f.json(&["label", "start", "--remove"])["removed"], 1);
    f.store
        .record_rename(f.key(), Path::new("notes"), Path::new(".env"), "rename")
        .unwrap();
    let warning = f.run(&["notes"]);
    assert!(warning.contains("secret") && warning.contains("vwt history purge notes"));
    assert_eq!(f.json(&["purge", "notes"])["removed_entries"], 2);
    assert_eq!(f.json(&["notes"])["entries"], serde_json::json!([]));
}
#[test]
fn deleted_in_git_and_non_git() {
    for git in [true, false] {
        let f = Fixture::new(git);
        let file = "src/old.txt";
        f.save(file, b"old\n", true);
        f.save("other", b"\0\xff", true);
        assert_eq!(
            f.json(&["status"])["kind"],
            if git { "git" } else { "non-git" }
        );
        assert!(f.run(&[file]).contains("before delete"));
        assert_eq!(f.json(&["deleted"])[0]["reason_slug"], "before-delete");
        assert_eq!(f.json(&["deleted"])[0]["rel_path"], "other");
        let list = f.run(&["deleted", "src"]);
        assert!(list.contains("vwt history restore src/old.txt 1") && !list.contains("other"));
        assert!(f.run(&["show", file, "1", "--diff"]).contains("-old"));
        assert!(f.run(&["show", "other", "1"]).contains("Binary"));
        assert_eq!(f.bytes(&["show", "other", "1", "--raw"]), b"\0\xff");
        f.run(&["restore", file, "1"]);
        assert_eq!(fs::read(f.root.join(file)).unwrap(), b"old\n");
        assert!(f.json(&["deleted", "src"]).as_array().unwrap().is_empty());
    }
}
#[test]
fn out_of_range_position_does_not_restore_by_id() {
    let f = Fixture::new(true);
    f.save("other", b"other", false);
    f.save("notes", b"saved", false);
    assert!(
        !f.command(&["restore", "notes", "2"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!f.root.join("notes").exists());
    assert_eq!(f.run(&["show", "notes", "id:2"]), "saved");
}
