#![deny(unsafe_code)]
use clap::Parser;
use serde_json::Value;
use std::{cell::Cell, fs, process::Command};
use vibe_wt::{HostHooks, WtCli, WtEnv};

#[test]
fn step0_red_help_hides_verbose_list_logs_audit_doctor_is_direct_and_init_preview_runs_ready() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("repo");
    fs::create_dir(&root).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "Tester"][..],
        &["config", "user.email", "tester@example.invalid"][..],
        &["commit", "--allow-empty", "-qm", "base"][..],
        &["remote", "add", "origin", "missing-local-repository"][..],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let vwt = env!("CARGO_BIN_EXE_vwt");
    let run = |args: &[&str]| -> String {
        let out = Command::new(vwt)
            .current_dir(&root)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .env_remove("VWT_OFFLINE")
            .env_remove("HTTPS_PROXY")
            .env_remove("https_proxy")
            .env_remove("ALL_PROXY")
            .env_remove("all_proxy")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let remove_help = run(&["remove", "--help"]);
    assert!(!remove_help.contains("--verbose"), "{remove_help}");

    run(&["--json", "--offline", "list"]);
    let audit = fs::read_to_string(root.join(".git/vwt/logs/commands.jsonl")).unwrap();
    assert!(audit.contains("symbolic-ref"), "{audit}");
    assert!(!audit.contains("ls-remote"), "{audit}");

    let doc: Value = serde_json::from_str(&run(&["--json", "doctor"])).unwrap();
    assert_eq!(doc["network"]["proxy_source"], "direct");

    let called = Cell::new(false);
    let cli = WtCli::try_parse_from([
        "vwt",
        "-C",
        root.to_str().unwrap(),
        "init",
        "--dry-run",
        "--foreground",
        "--json",
    ])
    .unwrap();
    let code = HostHooks::default()
        .run_with_ready(cli, &WtEnv::empty(), &|_, dst, _, rep| {
            called.set(true);
            assert!(dst.is_none());
            assert_eq!(rep["dry_run"], true);
            Ok(())
        })
        .unwrap();
    assert_eq!(code, 0);
    assert!(called.get());
}

#[test]
fn uninitialized_progressive_list_offline_doctor_and_resources_verbose_controls() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("repo");
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Tester"]);
    git(&["config", "user.email", "tester@example.invalid"]);
    git(&["commit", "--allow-empty", "-qm", "base"]);
    vibe_wt::list::progressive_list(
        &root,
        &WtEnv::empty(),
        &vibe_wt::cli::ListArgs {
            limit: None,
            sort: None,
            stale: None,
            only_dirty: false,
            only_merged: false,
            disk: true,
            ci: false,
            all: false,
        },
        vibe_wt::display::DisplayPolicy::Json,
        None,
    )
    .unwrap();
    assert!(!root.join(".git/vwt").exists());
    let called = Cell::new(false);
    let cli = WtCli::try_parse_from([
        "vwt",
        "-C",
        root.to_str().unwrap(),
        "init",
        "--dry-run",
        "--foreground",
        "--json",
    ])
    .unwrap();
    let code = HostHooks::default()
        .run_with_ready(cli, &WtEnv::empty(), &|_, dst, _, rep| {
            called.set(true);
            assert!(dst.is_none());
            assert_eq!(rep["dry_run"], true);
            Ok(())
        })
        .unwrap();
    assert_eq!(code, 0);
    assert!(called.get());
    assert!(!root.join(".git/vwt").exists());
    let run = |args: &[&str]| -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(&root)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .env_remove("VWT_OFFLINE")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let doc: Value = serde_json::from_str(&run(&["--offline", "--json", "doctor"])).unwrap();
    assert_eq!(doc["network"]["proxy_source"], "disabled (offline)");
    assert!(!root.join(".git/vwt").exists());
    assert!(run(&["resources", "status", "--help"]).contains("-v/--verbose"));
    fs::write(
        root.join(".vwt.toml"),
        "[[resource]]\nname = 'svc'\nup = 'true'\ndown = 'exit 1'\n",
    )
    .unwrap();
    git(&["add", ".vwt.toml"]);
    git(&["commit", "-qm", "resources"]);
    run(&["--yes", "switch", "-c", "feat/svc", "--no-cd"]);
    run(&["--yes", "remove", "feat/svc"]);
    for args in [
        ["resources", "status", "-v"],
        ["--verbose", "resources", "status"],
    ] {
        let output = run(&args);
        assert!(
            output.contains("detail:") && output.contains("exit 1"),
            "{output}"
        );
    }
    assert!(!run(&["resources", "status"]).contains("detail:"));
}
