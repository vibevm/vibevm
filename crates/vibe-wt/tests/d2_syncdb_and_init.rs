#![deny(unsafe_code)]
//! First-command, observation-only and explicit-recovery CLI contracts.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use vibe_wt::family::{FamilyStore, PendingPhase, mark_phase, reserve_create};

struct Repo {
    tmp: tempfile::TempDir,
    root: PathBuf,
    store: FamilyStore,
}
fn success(o: Output) -> Vec<u8> {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    o.stdout
}
impl Repo {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("primary");
        fs::create_dir(&root).unwrap();
        let store = FamilyStore::new(&root.join(".git"));
        let r = Self { tmp, root, store };
        r.git(&["init", "-qb", "main"]);
        r.git(&[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "base",
        ]);
        r
    }
    fn git(&self, args: &[&str]) {
        success(
            Command::new("git")
                .current_dir(&self.root)
                .args(args)
                .output()
                .unwrap(),
        );
    }
    fn cmd(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(&self.root)
            .env("HOME", self.tmp.path())
            .env("VIBE_SETTINGS", self.tmp.path().join("settings"))
            .env("XDG_CONFIG_HOME", self.tmp.path())
            .args(args)
            .output()
            .unwrap()
    }
    fn sync(&self) -> Value {
        serde_json::from_slice(&success(self.cmd(&["syncdb", "--json"]))).unwrap()
    }
    fn add(&self) {
        self.git(&["worktree", "add", "-qb", "external", "../external"]);
    }
}

#[test]
fn d2_sync_ordinary_switch_c_initializes_and_preserves_inflight_pending() {
    let r = Repo::new();
    success(r.cmd(&["switch", "-c", "feat/first"]));
    assert!(r.store.db_path().is_file());
    let d = r.store.read_shadow().unwrap();
    assert_eq!(d, r.store.read().unwrap());
    assert_eq!(d.nodes["wt0"].git_id, "primary");
    assert_eq!(d.nodes["wt1"].branch.as_deref(), Some("feat/first"));
    assert_eq!(d.nodes["wt1"].rainbow_slot, 1);
    let op = reserve_create(
        &r.store,
        "wt0",
        "inflight",
        &r.tmp.path().join("inflight"),
        "base",
    )
    .unwrap();
    assert_eq!(op.node_id, "wt2");
    mark_phase(&r.store, &op.op_id, PendingPhase::Transferring).unwrap();
    r.add(); // This checkout isn't the one the switch is registering.
    success(r.cmd(&["switch", "-c", "feat/second"]));
    let d = r.store.read().unwrap();
    assert_eq!(d.nodes.len(), 3);
    assert_eq!(d.nodes["wt3"].branch.as_deref(), Some("feat/second"));
    assert_eq!(d.nodes["wt3"].parent_id.as_deref(), Some("wt0"));
    assert_eq!(d.pending[&op.op_id].phase, PendingPhase::Transferring);
}

#[test]
fn d2_sync_first_command_list_and_excluded_verbs() {
    let r = Repo::new();
    for args in [
        &["--help"][..],
        &["--version"],
        &["shell-init", "bash"],
        &["prune", "--dry-run"],
        &["statusline"],
    ] {
        success(r.cmd(args));
        assert!(!r.root.join(".git/vwt").exists(), "{args:?}");
    }
    assert!(!r.cmd(&["syncdb", "--force"]).status.success());
    assert!(!r.root.join(".git/vwt").exists());
    success(r.cmd(&["list"]));
    assert_eq!(r.store.read().unwrap().nodes["wt0"].git_id, "primary");
    let op = reserve_create(
        &r.store,
        "wt0",
        "reserved",
        &r.tmp.path().join("reserved"),
        "base",
    )
    .unwrap();
    mark_phase(&r.store, &op.op_id, PendingPhase::Transferring).unwrap();
    let before = r.store.read().unwrap();
    success(r.cmd(&["prune", "--dry-run"]));
    assert_eq!(r.store.read().unwrap(), before);
}

#[test]
fn d2_sync_syncdb_reconciles_and_is_idempotent() {
    let r = Repo::new();
    let first = r.sync();
    assert_eq!(first["initialized"], true);
    assert_eq!(first["migrated"], false);
    assert_eq!(first["revision_before"], 1);
    r.add();
    let v = r.sync();
    assert_eq!(v.as_object().unwrap().len(), 15);
    assert_eq!(v["ok"], true);
    assert_eq!(v["initialized"], false);
    assert_eq!(v["changed"], true);
    assert_eq!(v["revision_before"], 1);
    assert_eq!(v["revision_after"], 2);
    assert_eq!(v["nodes"], 2);
    assert_eq!(v["projection_revision"], 2);
    assert_eq!(v["projection_status"], "published");
    assert_eq!(r.store.read_shadow().unwrap(), r.store.read().unwrap());
    let repeat = r.sync();
    assert_eq!(repeat["revision_before"], 2);
    assert_eq!(repeat["revision_after"], 2);
    assert_eq!(repeat["changed"], false);
}

#[test]
fn d2_sync_syncdb_shadow_conflict_exits_one_and_preserves_bytes() {
    let r = Repo::new();
    let first = r.sync();
    fs::write(r.store.shadow_path(), b"owner edit").unwrap();
    r.add();
    let out = r.cmd(&["syncdb", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["projection_status"], "conflict");
    assert_eq!(v["projection_revision"], first["projection_revision"]);
    assert!(v["error"].is_string());
    assert_eq!(
        r.store.read().unwrap().nodes["wt1"].branch.as_deref(),
        Some("external")
    );
    assert_eq!(v["revision_after"], r.store.read().unwrap().revision);
    assert_eq!(fs::read(r.store.shadow_path()).unwrap(), b"owner edit");
}

#[cfg(unix)]
#[test]
fn d2_sync_readonly_repo_degrades_list_and_family_but_fails_syncdb() {
    use std::os::unix::fs::PermissionsExt;
    if success(Command::new("id").arg("-u").output().unwrap()) == b"0\n" {
        return;
    }
    let r = Repo::new();
    r.add();
    let settings = r.tmp.path().join("settings");
    fs::create_dir(&settings).unwrap();
    fs::write(
        settings.join("settings.toml"),
        "[agents.general.external_worktrees]\nexternal = \"show\"\n",
    )
    .unwrap();
    let common = r.root.join(".git");
    let original = fs::metadata(&common).unwrap().permissions();
    fs::set_permissions(&common, fs::Permissions::from_mode(0o555)).unwrap();
    let list = r.cmd(&["list", "--json"]);
    let tree = r.cmd(&["family", "--flat"]);
    let sync = r.cmd(&["syncdb"]);
    fs::set_permissions(&common, original).unwrap();
    assert!(String::from_utf8_lossy(&list.stderr).contains("read-only"));
    assert_eq!(
        serde_json::from_slice::<Value>(&success(list)).unwrap()["worktrees"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(String::from_utf8_lossy(&success(tree)).contains("id=wt1"));
    assert_eq!(sync.status.code(), Some(1));
    assert!(!common.join("vwt").exists());
}
