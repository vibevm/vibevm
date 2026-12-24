#![deny(unsafe_code)]
#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use vibe_agents::runtime::local;

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn await_state(mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(12));
        std::thread::sleep(Duration::from_millis(40));
    }
}
#[test]
fn new_to_live_hooks() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let state = home.join("state");
    let runtime = state.join("runtime");
    let exe = env!("CARGO_BIN_EXE_vibe");
    let stand = home.join("claude");
    fs::write(&stand,r#"#!/bin/sh
set -eu
case "$1" in --version) printf '2.1.1\n'; exit;; --help) printf '%s\n' --model; exit;; esac
[ "$1" = --settings ] && [ -n "$VIBE_AGENT_HOOK_PORT" ] && [ -n "$VIBE_AGENT_HOOK_TOKEN" ] && [ -n "$VIBE_LAUNCH_TOKEN" ] || exit 9
printf '%s' "$VIBE_PANE_KEY" > "$HOME/key"
for event in UserPromptSubmit PermissionRequest Stop; do
  while [ ! -f "$HOME/$event" ]; do sleep .05; done
  printf '{"hook_event_name":"%s","session_id":"live","prompt":"Review build","tool_name":"Read","last_assistant_message":"Checks passed"}\n' "$event" | vibe agents hook-emit claude
done
while [ ! -f "$HOME/exit" ]; do sleep .05; done
"#).unwrap();
    fs::set_permissions(&stand, fs::Permissions::from_mode(0o700)).unwrap();
    std::os::unix::fs::symlink(exe, home.join("vibe")).unwrap();
    let command = || {
        let mut c = Command::new(exe);
        c.env_clear()
            .env("HOME", home)
            .env("VIBE_AGENTS_STATE_DIR", &state)
            .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
            .current_dir(home)
            .stdin(Stdio::null())
            .arg("agents");
        c
    };
    let _daemon = Daemon(command().arg("daemon").spawn().unwrap());
    await_state(|| runtime.join("runtime.json").exists());
    assert!(state.join("endpoint.json").exists());
    let output = command()
        .args([
            "new",
            "--agent",
            "claude",
            "--from",
            "current",
            "--hooks-consent",
            "--prompt",
            "Review build",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    await_state(|| home.join("key").exists());
    let key = fs::read_to_string(home.join("key")).unwrap();
    assert!(!key.is_empty());
    assert_eq!(
        local::call(&runtime, None, "pty.roster", json!({})).unwrap()[0]["id"],
        key
    );
    for (event, expected) in [
        ("UserPromptSubmit", "working"),
        ("PermissionRequest", "asking"),
        ("Stop", "review"),
    ] {
        fs::write(home.join(event), []).unwrap();
        await_state(|| {
            let rows: Value =
                serde_json::from_slice(&fs::read(state.join("status.json")).unwrap()).unwrap();
            let row = &rows[0]["row"];
            row["owner"]["id"] == key && row["attention_state"] == expected
        });
        if expected != "working" {
            let marks = vibe_agents::attention::ActivityMarksStore::load(&state.join("marks.json"))
                .unwrap();
            assert!(
                marks
                    .visible(0)
                    .any(|i| i.agent_id.0 == key && json!(i.attention_state) == expected)
            );
        }
    }
    fs::write(home.join("exit"), []).unwrap();
    await_state(|| local::call(&runtime, None, "pty.roster", json!({})).unwrap() == json!([]));
    let rows: Value =
        serde_json::from_slice(&fs::read(state.join("status.json")).unwrap()).unwrap();
    assert_eq!(rows[0]["row"]["ended"], true);
}
