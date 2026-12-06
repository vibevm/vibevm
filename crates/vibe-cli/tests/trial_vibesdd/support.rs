specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-SUITE");

use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Output,
    sync::Once,
};
use vibe_test_support::UserScratch;

pub(super) const ID: &str = "chg-0123456789abcdef0123456789abcdef";

fn assert_exit(out: &Output, code: i32, args: &[&str]) {
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
}

/// Give direct Git and Git launched by vibe the same private configuration.
pub(super) fn isolated(user: &UserScratch, mut cmd: assert_cmd::Command) -> assert_cmd::Command {
    let home = &user.settings;
    let hooks = home.join("empty-hooks");
    let config = home.join("empty-gitconfig");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(&config, []).unwrap();
    cmd.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "PATHEXT",
        "TMP",
        "TEMP",
        "TMPDIR",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("VIBE_SETTINGS", home)
        .env("VIBE_REGISTRY_CACHE", &user.cache)
        .env("VIBEVM_SEARCH_CACHE_DIR", &user.search_cache)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_TEMPLATE_DIR", &hooks)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_CONFIG_COUNT", "3")
        .env("GIT_CONFIG_KEY_0", "core.hooksPath")
        .env("GIT_CONFIG_VALUE_0", hooks)
        .env("GIT_CONFIG_KEY_1", "commit.gpgSign")
        .env("GIT_CONFIG_VALUE_1", "false")
        .env("GIT_CONFIG_KEY_2", "core.autocrlf")
        .env("GIT_CONFIG_VALUE_2", "false");
    for role in ["AUTHOR", "COMMITTER"] {
        cmd.env(format!("GIT_{role}_NAME"), "Trial")
            .env(format!("GIT_{role}_EMAIL"), "trial@example.invalid")
            .env(format!("GIT_{role}_DATE"), "2001-01-01T00:00:00Z");
    }
    cmd
}

fn verify_binary(user: &UserScratch, cwd: &Path) {
    static VERIFIED: Once = Once::new();
    VERIFIED.call_once(|| {
        let mut cmd = isolated(user, user.vibe());
        let out = cmd.current_dir(cwd).arg("--version").output().unwrap();
        assert_exit(&out, 0, &["--version"]);
        let version = std::str::from_utf8(&out.stdout).unwrap();
        assert_eq!(
            version.trim(),
            format!("vibe {}", env!("CARGO_PKG_VERSION"))
        );
    });
}

pub(super) fn run(user: &UserScratch, cwd: &Path, args: &[&str], code: i32) -> Vec<u8> {
    verify_binary(user, cwd);
    let out = isolated(user, user.vibe())
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    assert_exit(&out, code, args);
    out.stdout
}

pub(super) fn report(user: &UserScratch, cwd: &Path, args: &[&str], code: i32) -> Value {
    let bytes = run(user, cwd, &[&["--json"][..], args].concat(), code);
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|e| panic!("{args:?}: {e}: {}", String::from_utf8_lossy(&bytes)))
}

pub(super) fn init_flow(user: &UserScratch, parent: &Path) -> PathBuf {
    let reg = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    init_flow_from(user, parent, &reg)
}

pub(super) fn init_flow_from(user: &UserScratch, parent: &Path, registry: &Path) -> PathBuf {
    run(
        user,
        parent,
        &[
            "--offline",
            "init",
            "myproj",
            "--from-flow",
            "org.vibevm.world/vibesdd@=1.0.14",
            "--registry",
            registry.to_str().unwrap(),
        ],
        0,
    );
    parent.join("myproj")
}

pub(super) fn mcp(user: &UserScratch, root: &Path, name: &str, args: Value) -> Value {
    verify_binary(user, root);
    const VERSION: &str = "2024-11-05";
    let mut frames = Vec::new();
    for frame in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"trial","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}}),
    ] {
        serde_json::to_writer(&mut frames, &frame).unwrap();
        frames.push(b'\n');
    }
    let cmd = ["mcp", "serve", "--path", root.to_str().unwrap()];
    let out = isolated(user, user.vibe())
        .current_dir(root)
        .args(cmd)
        .write_stdin(frames)
        .output()
        .unwrap();
    assert_exit(&out, 0, &cmd);
    let mut results = [None, None];
    for line in std::str::from_utf8(&out.stdout).unwrap().lines() {
        let response: Value = serde_json::from_str(line).unwrap();
        assert_eq!(response["jsonrpc"], "2.0");
        assert!(response.get("error").is_none(), "{response}");
        let slot = match response["id"].as_u64() {
            Some(1) => 0,
            Some(2) => 1,
            _ => panic!("unexpected response: {response}"),
        };
        let result = response.get("result").expect("success result");
        assert!(
            results[slot].replace(result.clone()).is_none(),
            "duplicate response: {response}"
        );
    }
    let [init, tool] = results;
    assert_eq!(
        init.expect("initialize response")["protocolVersion"],
        VERSION
    );
    let tool = tool.expect("tools/call response");
    assert_eq!(tool["isError"], false, "{tool}");
    tool
}
