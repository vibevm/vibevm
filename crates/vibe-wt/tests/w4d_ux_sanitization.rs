#![deny(unsafe_code)]
use std::{fs, path::PathBuf, process::Command};
use vibe_wt::{WtError, display::format_user_error};

#[test]
fn step0_red_resources_status_and_json_errors_strip_spec_uris_debug_some_and_toml_hints() {
    let json_err = format_user_error(&WtError::ConfigParse {
        path: PathBuf::from(".git/vwt/leases/dead.json"),
        message: "missing field `host` at line 1 column 98".into(),
    });
    assert!(
        !json_err.contains("TOML") && json_err.contains("JSON"),
        "{json_err}"
    );
    let git_err = format_user_error(&WtError::Git {
        args: "status".into(),
        stderr: "fatal".into(),
        code: Some(1),
    });
    assert!(
        git_err.contains("(exit 1)") && !git_err.contains("Some("),
        "{git_err}"
    );

    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("app");
    fs::create_dir(&root).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "T"][..],
        &["config", "user.email", "t@example.org"][..],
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
    let fail_flag = base.join("fail-down");
    fs::write(
        root.join(".vwt.toml"),
        format!(
            "[[resource]]\nname = 'redis'\nup = 'true'\ndown = 'test ! -f {}'\n",
            fail_flag.display()
        ),
    )
    .unwrap();
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["add", ".vwt.toml"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["commit", "-qm", "init"])
            .status()
            .unwrap()
            .success()
    );
    let vwt = env!("CARGO_BIN_EXE_vwt");
    let run = |args: &[&str]| -> String {
        let out = Command::new(vwt)
            .current_dir(&root)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    run(&["--yes", "switch", "-c", "feat/svc", "--no-cd"]);
    fs::write(&fail_flag, "1").unwrap();
    run(&["--yes", "remove", "feat/svc"]);
    let status_out = run(&["resources", "status"]);
    assert!(
        !status_out.contains("spec://")
            && !status_out.contains("Some(")
            && status_out.contains("(exit 1)"),
        "{status_out}"
    );
}

#[test]
fn legacy_persisted_unreleased_records_render_errors_signal_exits_and_toml_vs_json_hints_are_clean()
{
    let hook = |code| WtError::HookFailed {
        phase: "post-create".into(),
        command: "make".into(),
        code,
    };
    for (error, expected, forbidden) in [
        (
            WtError::ConfigParse {
                path: ".vwt.toml".into(),
                message: "bad".into(),
            },
            "correct the TOML syntax",
            "JSON",
        ),
        (
            WtError::ConfigSerialize {
                path: ".git/vwt/lifetimes.json".into(),
                message: "bad".into(),
            },
            "valid JSON",
            "TOML",
        ),
        (hook(Some(2)), "exit 2", "Some("),
        (hook(None), "terminated by signal", "None"),
        (
            WtError::CommandExit {
                command: "sh".into(),
                code: None,
            },
            "terminated by signal",
            "None",
        ),
    ] {
        let text = format_user_error(&error);
        assert!(text.contains(expected) && !text.contains(forbidden));
    }
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("app");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join(".vwt.toml"),
        "[[resource]]\nname = 'gen_fail'\nup = 'true'\ndown = 'exit 1'\n",
    )
    .unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "T"][..],
        &["config", "user.email", "t@example.org"][..],
        &["add", ".vwt.toml"][..],
        &["commit", "-qm", "init"][..],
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
    let call = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(&root)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .args(args)
            .output()
            .unwrap()
    };
    let run = |args: &[&str]| {
        let out = call(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    run(&["--yes", "switch", "-c", "feat/gen", "--no-cd"]);
    run(&["--yes", "remove", "feat/gen"]);
    let raw_entries =
        vibe_wt::hooks::unreleased::list_unreleased_readonly(&root.join(".git")).unwrap();
    let generated = raw_entries.iter().find(|r| r.name == "gen_fail").unwrap();
    assert_eq!(generated.exit_code, Some(1));
    assert!(generated.error_detail.contains("(exit 1)"));
    assert!(!generated.error_detail.contains("spec://"));
    assert!(!generated.error_detail.contains("Some("));
    fs::write(root.join(".vwt.toml"), "[[resource]]\nname = 'broken'\nup = 'echo {{ unclosed'\ndown = 'true'\ncheck = 'echo {{ unclosed_check'\n").unwrap();
    run(&["hooks", "approve", "echo {{ unclosed_check"]);
    for (name, detail) in [
        (
            "legacy",
            "resource-down:legacy hook `false` failed (exit Some(1)); inspect (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)",
        ),
        (
            "sig",
            "resource-down:sig hook `kill -9 $$` failed (exit None); inspect (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)",
        ),
    ] {
        let mut record = generated.clone();
        record.id = name.into();
        record.name = name.into();
        record.error_detail = detail.into();
        vibe_wt::hooks::unreleased::record_unreleased(&root.join(".git"), record).unwrap();
    }
    let human = run(&["resources", "status"]);
    assert!(
        human.contains("(exit 1)") && human.contains("(terminated by signal)"),
        "{human}"
    );
    for forbidden in ["spec://", "Some(", "None"] {
        assert!(!human.contains(forbidden), "{human}");
    }
    let json: serde_json::Value =
        serde_json::from_str(&run(&["--json", "resources", "status"])).unwrap();
    let entry = json["unreleased"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "gen_fail")
        .unwrap();
    assert_eq!(entry["exit_code"], 1);
    let detail = entry["error_detail"].as_str().unwrap();
    assert!(
        detail.contains("(exit 1)") && !detail.contains("spec://") && !detail.contains("Some("),
        "{detail}"
    );
    for detail in [
        &json["declared"][0]["render_error"],
        &json["declared"][0]["state"]["RenderError"]["detail"],
    ] {
        let detail = detail.as_str().unwrap();
        assert!(
            !detail.is_empty() && !detail.contains("spec://"),
            "{detail}"
        );
    }
    let leases = root.join(".git/vwt/leases");
    fs::create_dir_all(&leases).unwrap();
    fs::write(leases.join("bad.json"), "{not-json").unwrap();
    let doctor = call(&["doctor"]);
    let stderr = String::from_utf8(doctor.stderr).unwrap();
    assert!(
        !doctor.status.success() && stderr.contains("JSON") && !stderr.contains("TOML"),
        "{stderr}"
    );
}
