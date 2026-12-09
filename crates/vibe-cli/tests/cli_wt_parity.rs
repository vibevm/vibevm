//! Exercise both entry points in subprocesses; the host must never silently use the standalone route.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

fn binary(embedded: bool) -> PathBuf {
    if embedded {
        return env!("CARGO_BIN_EXE_vibe").into();
    }
    static VWT: OnceLock<PathBuf> = OnceLock::new();
    VWT.get_or_init(|| {
        // Cargo supplies only this package's binaries as CARGO_BIN_EXE_*.
        let output = Command::new(env!("CARGO"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "build",
                "--offline",
                "-p",
                "vibe-wt",
                "--bin",
                "vwt",
                "--message-format=json",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find_map(|v| v.get("executable")?.as_str().map(PathBuf::from))
            .unwrap()
    })
    .clone()
}
fn cli(embedded: bool, root: &Path) -> Command {
    let mut c = Command::new(binary(embedded));
    c.current_dir(root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env_remove("VWT_CONFIG")
        .env_remove("VWT_DIRECTIVE_CD_FILE");
    if embedded {
        c.arg("wt");
    }
    c
}

#[test]
fn shared_flags_help_and_cache_only_statusline() {
    let tmp = tempfile::tempdir().unwrap();
    let mut snapshots = Vec::new();
    for embedded in [false, true] {
        let invoke = |args: &[&str]| {
            let o = cli(embedded, tmp.path()).args(args).output().unwrap();
            assert!(
                o.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
            o.stdout
        };
        let plain = invoke(&["--plain", "--offline", "statusline"]);
        assert!(!plain.contains(&0x1b));
        let json: serde_json::Value =
            serde_json::from_slice(&invoke(&["statusline", "--json", "--offline"])).unwrap();
        assert!(invoke(&["--quiet", "statusline"]).is_empty());
        snapshots.push((plain, json));
        for args in [
            &["--help"][..],
            &["switch", "--help"],
            &["family", "--help"],
            &["family", "children", "--help"],
            &["family", "reparent", "--help"],
            &["hooks", "cancel", "-h"],
        ] {
            let help = String::from_utf8(invoke(args)).unwrap();
            assert!(
                !help.contains("```") && !help.contains("use clap::Parser"),
                "{help}"
            );
        }
        let blocked = cli(embedded, tmp.path())
            .args(["--plain", "--offline", "switch", "pr:42"])
            .output()
            .unwrap();
        assert!(!blocked.status.success());
        assert!(
            String::from_utf8_lossy(&blocked.stderr).contains("offline"),
            "{}",
            String::from_utf8_lossy(&blocked.stderr)
        );
    }
    assert_eq!(snapshots[0], snapshots[1]);
}

#[cfg(unix)]
#[allow(dead_code)]
#[path = "common/net_fixture.rs"]
mod net_fixture;

#[cfg(unix)]
#[test]
fn embedded_forge_uses_configured_connect_proxy_and_stays_silent_offline() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for args in [
        vec!["init"],
        vec!["remote", "add", "origin", "https://github.com/example/demo"],
    ] {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let proxy = net_fixture::ConnectProxy::start_requiring_auth();
    fs::create_dir(root.join("settings")).unwrap();
    fs::write(
        root.join("settings/config.toml"),
        format!("[proxy]\nhttps='{}'\n", proxy.url()),
    )
    .unwrap();
    let invoke = |offline: bool| {
        let mut c = cli(true, root);
        c.env_remove("GITHUB_TOKEN")
            .env_remove("VIBE_OFFLINE")
            .env("HTTPS_PROXY", "http://127.0.0.1:1")
            .env("ALL_PROXY", "http://127.0.0.1:1")
            .env("NO_PROXY", "");
        if offline {
            c.arg("--offline");
        }
        c.args(["switch", "pr:42"]).output().unwrap()
    };
    let denied = invoke(true);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("offline"));
    assert!(proxy.requests().is_empty());
    let routed = invoke(false);
    assert!(!routed.status.success());
    assert!(
        proxy
            .requests()
            .iter()
            .any(|r| r.contains("CONNECT api.github.com:443")),
        "{:?}; {}",
        proxy.requests(),
        String::from_utf8_lossy(&routed.stderr)
    );
}

#[cfg(unix)]
#[test]
fn deleted_cwd_recovers_but_never_launches_an_agent() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("live");
    fs::create_dir(&repo).unwrap();
    assert!(
        Command::new("git")
            .arg("init")
            .current_dir(&repo)
            .output()
            .unwrap()
            .status
            .success()
    );
    for (i, (embedded, verb)) in [(false, "recover"), (true, "recover"), (true, "agent")]
        .into_iter()
        .enumerate()
    {
        let dead = repo.join(format!("deleted-{i}"));
        fs::create_dir(&dead).unwrap();
        let cd = tmp.path().join(format!("directive-{i}"));
        let mut c = Command::new("sh");
        c.current_dir(&dead)
            .env("VWT_REPO_ROOT", &repo)
            .env("VWT_DIRECTIVE_CD_FILE", &cd)
            .env("VIBE_SETTINGS", tmp.path().join("settings"))
            .env("HOME", tmp.path())
            .args(["-c", "rmdir \"$PWD\" && exec \"$@\"", "sh"])
            .arg(binary(embedded));
        if embedded {
            c.arg("wt");
        }
        c.arg(verb);
        if verb == "agent" {
            c.args(["codex", "--dry-run"]);
        }
        let out = c.output().unwrap();
        assert_eq!(
            out.status.success(),
            verb == "recover",
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            Path::new(fs::read_to_string(cd).unwrap().trim()),
            repo.canonicalize().unwrap()
        );
        if verb == "agent" {
            assert!(out.stdout.is_empty());
        }
    }
}
