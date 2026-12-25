#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A14-runtime#clients");
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
};
struct Rig(tempfile::TempDir);
impl Rig {
    fn new() -> Self {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join(".vibe")).unwrap();
        Self(d)
    }
    fn run(&self, args: &[&str]) -> Output {
        let p = self.0.path();
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .env_clear()
            .env("HOME", p)
            .env("USERPROFILE", p)
            .env("VIBE_SETTINGS", p.join(".vibe"))
            .env("VIBE_AGENTS_STATE_DIR", p.join("state"))
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .current_dir(p)
            .arg("agents")
            .args(args)
            .arg("--json")
            .output()
            .unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(o.status.success(), "{o:?}");
        serde_json::from_slice(&o.stdout).unwrap()
    }
}
impl Drop for Rig {
    fn drop(&mut self) {
        if self.0.path().join("state/runtime/runtime.json").exists() {
            self.run(&["stop", "--all", "--yes"]);
            self.run(&["daemon", "--stop"]);
        }
    }
}
#[test]
fn doctor() {
    let r = Rig::new();
    let path = r.0.path().join(".vibe/settings.toml");
    let bad = "[agents]\nbad = ]\n";
    fs::write(&path, bad).unwrap();
    let state = r.0.path().join("state");
    fs::create_dir(&state).unwrap();
    let queue = state.join("user.pending.toml");
    let edit = "[theme]\nvalue = 'dark'\n";
    fs::write(&queue, edit).unwrap();
    let v = r.json(&["doctor"]);
    assert_eq!(v["layers"][0]["line"], 2, "{v}");
    assert_eq!(v["layers"][0]["column"], 7);
    assert_eq!(v["ceiling"], 256);
    assert_eq!(v["layers"][0]["pendingKeys"][0], "theme");
    assert_eq!(fs::read_to_string(queue).unwrap(), edit);
    assert_eq!(fs::read_to_string(path).unwrap(), bad)
}
#[cfg(unix)]
#[test]
fn reconnect() {
    let r = Rig::new();
    let row = r.json(&["launch", "shell", "--name", "temporary"]);
    assert_eq!(row["external"], true);
    let id = row["id"].as_str().unwrap();
    let missing = r.run(&["attach", "unknown"]);
    assert!(!missing.status.success());
    let msg = String::from_utf8_lossy(&missing.stderr);
    assert!(
        msg.contains("Terminal not found.") || msg.contains("Терминал не найден."),
        "{missing:?}"
    );
    assert_eq!(r.json(&["attach", id])["target"], row);
    assert_eq!(r.json(&["daemon", "--status"])["count"], 1);
    assert!(!r.run(&["daemon", "--stop"]).status.success());
    assert!(!r.run(&["stop", "--all"]).status.success());
    assert_eq!(r.json(&["automation", "resume"])["paused"], false);
    assert_eq!(r.json(&["stop", "--id", id, "--yes"])["stopped"], 1);
    assert_eq!(r.json(&["daemon", "--stop"])["running"], false)
}
