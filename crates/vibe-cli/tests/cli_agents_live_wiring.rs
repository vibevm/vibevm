#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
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
        assert!(start.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[cfg(unix)]
fn install_standin(home: &Path, exe: &str) {
    use std::os::unix::fs::PermissionsExt;
    let stand = home.join("claude");
    fs::write(
        &stand,
        r#"#!/bin/sh
set -eu
case "${1:-}" in --version) printf '2.1.1\n'; exit 0;; --help) printf '%s\n' --model; exit 0;; esac
[ "${1:-}" = --settings ] && [ -n "${VIBE_AGENT_HOOK_PORT:-}" ] && [ -n "${VIBE_AGENT_HOOK_TOKEN:-}" ] && [ -n "${VIBE_LAUNCH_TOKEN:-}" ] && [ -n "${VIBE_PANE_KEY:-}" ] || exit 9
printf '%s' "$VIBE_PANE_KEY" > "$HOME/key.tmp"
mv "$HOME/key.tmp" "$HOME/key"
while [ ! -f "$HOME/UserPromptSubmit" ]; do sleep .05; done
printf '> Review build\nRunning checks...\n'
printf '%s\n' '{"hook_event_name":"UserPromptSubmit","session_id":"live","prompt":"Review build"}' | vibe agents hook-emit claude >/dev/null
while [ ! -f "$HOME/PermissionRequest" ]; do sleep .05; done
printf 'Allow Read src/main.rs?\n'
printf '%s\n' '{"hook_event_name":"PermissionRequest","session_id":"live","tool_name":"Read","tool_input":{"file_path":"src/main.rs"}}' | vibe agents hook-emit claude >/dev/null
while [ ! -f "$HOME/Stop" ]; do sleep .05; done
printf 'Checks passed.\n'
printf '%s\n' '{"hook_event_name":"Stop","session_id":"live","last_assistant_message":"Checks passed"}' | vibe agents hook-emit claude >/dev/null
while [ ! -f "$HOME/exit" ]; do sleep .05; done
"#,
    )
    .unwrap();
    fs::set_permissions(&stand, fs::Permissions::from_mode(0o700)).unwrap();
    std::os::unix::fs::symlink(exe, home.join("vibe")).unwrap();
}

#[cfg(windows)]
fn rustc_program() -> std::ffi::OsString {
    if let Some(rustc) = std::env::var_os("RUSTC") {
        return rustc;
    }
    for (var, sub) in [("CARGO_HOME", "bin"), ("USERPROFILE", ".cargo\\bin")] {
        if let Some(base) = std::env::var_os(var) {
            let candidate = std::path::PathBuf::from(base).join(sub).join("rustc.exe");
            if candidate.is_file() {
                return candidate.into_os_string();
            }
        }
    }
    "rustc.exe".into()
}

#[cfg(windows)]
fn install_standin(home: &Path, exe: &str) {
    fs::create_dir_all(home.join("tmp")).unwrap();
    fs::create_dir_all(home.join("appdata")).unwrap();
    let vibe_dst = home.join("vibe.exe");
    fs::hard_link(exe, &vibe_dst)
        .or_else(|_| fs::copy(exe, &vibe_dst).map(|_| ()))
        .unwrap();
    let src = home.join("claude_standin.rs");
    fs::write(
        &src,
        r##"#![deny(unsafe_code)]
use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
fn non_empty(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}
fn main() {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--version") => {
            println!("2.1.1");
            return;
        }
        Some("--help") => {
            println!("--model");
            return;
        }
        Some("--settings") => {}
        _ => std::process::exit(9),
    }
    let Some(pane_key) = non_empty("VIBE_PANE_KEY") else {
        std::process::exit(9);
    };
    for required in [
        "VIBE_AGENT_HOOK_PORT",
        "VIBE_AGENT_HOOK_TOKEN",
        "VIBE_LAUNCH_TOKEN",
    ] {
        if non_empty(required).is_none() {
            std::process::exit(9);
        }
    }
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap();
    let tmp_key = home.join("key.tmp");
    fs::write(&tmp_key, pane_key.as_bytes()).unwrap();
    fs::rename(&tmp_key, home.join("key")).unwrap();
    let comspec = env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    for (marker, screen, payload) in [
        (
            "UserPromptSubmit",
            "> Review build\nRunning checks...\n",
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"live","prompt":"Review build"}"#,
        ),
        (
            "PermissionRequest",
            "Allow Read src/main.rs?\n",
            r#"{"hook_event_name":"PermissionRequest","session_id":"live","tool_name":"Read","tool_input":{"file_path":"src/main.rs"}}"#,
        ),
        (
            "Stop",
            "Checks passed.\n",
            r#"{"hook_event_name":"Stop","session_id":"live","last_assistant_message":"Checks passed"}"#,
        ),
    ] {
        while !home.join(marker).exists() {
            thread::sleep(Duration::from_millis(50));
        }
        print!("{screen}");
        let _ = std::io::stdout().flush();
        let mut child = Command::new(&comspec)
            .args(["/d", "/c", "vibe agents hook-emit claude >NUL"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        if let Some(mut stdin) = child.stdin.take() {
            writeln!(stdin, "{payload}").unwrap();
        }
        if !child.wait().unwrap().success() {
            std::process::exit(11);
        }
    }
    while !home.join("exit").exists() {
        thread::sleep(Duration::from_millis(50));
    }
}
"##,
    )
    .unwrap();
    let out = Command::new(rustc_program())
        .args(["--edition", "2021", "-C", "debuginfo=0"])
        .arg(&src)
        .arg("-o")
        .arg(home.join("claude.exe"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "rustc stand-in compile failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::write(
        home.join("claude.cmd"),
        "@echo off\r\n\"%~dp0claude.exe\" %*\r\n",
    )
    .unwrap();
}

#[test]
fn new_to_live_hooks() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let state = home.join("state");
    let runtime = state.join("runtime");
    let exe = env!("CARGO_BIN_EXE_vibe");
    install_standin(home, exe);
    let command = || {
        let mut c = Command::new(exe);
        c.env_clear()
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("VIBE_SETTINGS", home.join(".vibe"))
            .env("VIBE_AGENTS_STATE_DIR", &state)
            .current_dir(home)
            .stdin(Stdio::null())
            .arg("agents");
        #[cfg(unix)]
        {
            let path =
                std::env::join_paths([home, Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
            c.env("PATH", path);
        }
        #[cfg(windows)]
        {
            let sys_root = std::path::PathBuf::from(
                std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
            );
            let sys32 = sys_root.join("System32");
            let comspec = std::env::var_os("COMSPEC")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| sys32.join("cmd.exe"));
            let drive = std::env::var_os("SystemDrive").unwrap_or_else(|| "C:".into());
            let path = std::env::join_paths([home, sys32.as_path(), sys_root.as_path()]).unwrap();
            let appdata = home.join("appdata");
            let temp = home.join("tmp");
            c.env("PATH", path)
                .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
                .env("SystemRoot", &sys_root)
                .env("WINDIR", &sys_root)
                .env("SystemDrive", drive)
                .env("COMSPEC", comspec)
                .env("APPDATA", &appdata)
                .env("LOCALAPPDATA", &appdata)
                .env("TEMP", &temp)
                .env("TMP", &temp);
        }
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
    let key = fs::read_to_string(home.join("key"))
        .unwrap()
        .trim()
        .to_owned();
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
            let Ok(bytes) = fs::read(state.join("status.json")) else {
                return false;
            };
            let Ok(rows) = serde_json::from_slice::<Value>(&bytes) else {
                return false;
            };
            let row = &rows[0]["row"];
            row["owner"]["id"] == key && row["attention_state"] == expected
        });
        let rows: Value =
            serde_json::from_slice(&fs::read(state.join("status.json")).unwrap()).unwrap();
        let details = &rows[0]["row"]["lead"]["details"];
        if expected == "working" {
            assert!(details["last_assistant_message"].is_null());
        } else {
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
