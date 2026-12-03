//! Disposable Track U consumer with a project-local offline registry and independent grants.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
use crate::common::{leftovers::*, org_host::git, ssh_monorepo::write_package};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use vibe_core::manifest::{CURRENT_ABSENT, LEGACY_ABSENT, SNAPSHOT_TO_COPY};
pub const BEFORE: &str = "[package]\nname=\"demo\"\ngroup=\"org.example\"\nkind=\"flow\"\nversion=\"1.1.0\"\nmaterialization=\"snapshot\"\n";
pub const TARGET: &str = "owned/vibe.toml";
pub const COORD: &str = "org.fixture/alpha";
pub struct Fixture {
    pub temp: tempfile::TempDir,
    pub root: PathBuf,
    pub store: PathBuf,
    pub home: PathBuf,
}
pub fn tree(p: &Path) -> Snapshot {
    Watched::default().root("owned", p).snapshot()
}
fn put(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}
impl Fixture {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let f = Self {
            root: base.join("consumer"),
            store: base.join("recovery"),
            home: base.join("home"),
            temp,
        };
        fs::create_dir(&f.home).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&f.home, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let manifest = "[project]\ngroup='org.example'\nname='desk'\nversion='1.0.0'\n[requires.packages]\n'org.fixture/alpha'='^1.0.14'\n";
        put(&f.root, "vibe.toml", manifest);
        put(&f.root, TARGET, BEFORE);
        put(&f.root, "history/vibe.toml", BEFORE);
        put(&f.root, ".gitignore", ".vibe/\n");
        let reg = f.root.join("vibevm/vibepacks");
        write_package(&reg, "alpha", "1.0.14", "old");
        f.run(&["--offline", "install", "--assume-yes"], None, 0);
        write_package(&reg, "alpha", "1.0.15", "new");
        git(&f.root, &["init", "-q"]);
        git(&f.root, &["add", "."]);
        let commit = ["-c", "commit.gpgsign=false", "commit", "-qm", "fixture"];
        git(&f.root, &commit);
        f
    }
    /// assert_cmd retains the actual argv, stdin, exit and output together on failure.
    pub fn run(&self, args: &[&str], input: Option<&Value>, exit: i32) -> Vec<u8> {
        let mut cmd = assert_cmd::Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("VIBE_SETTINGS", self.home.join(".vibe"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .current_dir(&self.root)
            .args(args);
        if let Some(v) = input {
            cmd.write_stdin(v.to_string());
        }
        cmd.assert().code(exit).get_output().stdout.clone()
    }
    fn wf(&self, args: &[&str]) -> Value {
        let argv = [&["--json", "workflow"][..], args].concat();
        serde_json::from_slice(&self.run(&argv, None, 0)).unwrap()
    }
    pub fn ack(&self, v: &Value, e: &Value) -> Value {
        let file = self.home.join("ack");
        fs::write(&file, e.to_string()).unwrap();
        let id = v["session_id"].as_str().unwrap();
        let step = v["step_id"].as_str().unwrap();
        let n = v["generation"].to_string();
        let path = file.to_str().unwrap();
        let token = ["--issued-generation", &n, "--evidence", path];
        self.wf(&[&["next", "--session", id, "--ack", step][..], &token].concat())
    }
    pub fn verified_update(&self) -> (Value, Value) {
        let start = self.wf(&["start", "--track", "upgrade", "--creation-key", "replay"]);
        let review=self.ack(&start,&json!({"coordinate":COORD,"registry":"vibevm/vibepacks","target":"1.0.15","manifests":{TARGET:{"source_profile":LEGACY_ABSENT,"target_profile":CURRENT_ABSENT,"recipe":SNAPSHOT_TO_COPY}}}));
        let plan: Value = serde_json::from_str(review["prompt"]["body"].as_str().unwrap()).unwrap();
        let digest = vibe_workflow::state::sha256(plan.to_string().as_bytes());
        let update = self.ack(&review, &json!({"review":digest}));
        assert_eq!(update["step_id"], "update-lock");
        self.run(&["--offline", "update", COORD, "--assume-yes"], None, 0);
        let next = self.ack(&update, &json!({}));
        assert_eq!(next["step_id"], plan["effects"][1]["id"]);
        let id = next["session_id"].as_str().unwrap();
        let n = &next["generation"];
        let cursor = format!(".vibe/workflows/{id}/generations/{n}/evidence/frontier.json");
        let state: Value =
            serde_json::from_slice(&fs::read(self.root.join(cursor)).unwrap()).unwrap();
        (plan, state["evidence"]["receipts"].clone())
    }
    pub fn operation(&self, mut req: Value, exit: i32) -> Value {
        req["authority"] = json!({"scope":"owned_authored_file","project_root":self.root,"target_relative":TARGET,"recovery_store_root":self.store});
        let root = self.root.to_str().unwrap();
        let store = self.store.to_str().unwrap();
        let verb = ["refactor", "migration-operation"];
        let target = ["--project-root", root, "--target-relative", TARGET];
        let flags = [&verb[..], &target, &["--recovery-store", store]].concat();
        serde_json::from_slice(&self.run(&flags, Some(&req), exit)).unwrap()
    }
}
