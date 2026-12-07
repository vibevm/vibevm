//! End-to-end CLI integration tests for `vibe app runner`, install/update/export
//! launcher flags + precedence, and `vibe-app-proxy` protocol `/9` env expansion
//! (`PROP-059#launcher-runtime`).
#![cfg(all(test, target_os = "linux"))]

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

use common::app_registry::{AppRegistry, ok};
use serde_json::Value;

fn parse_json(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "expected success, got {}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn write_exec_script(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn cli_runner_create_execute_inspect_and_convert_round_trip() {
    let scratch = common::UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let work_dir = fs::canonicalize(dir.path()).unwrap();
    let cwd_dir = work_dir.join("run-cwd");
    let prepend_dir = work_dir.join("prepend-bin");
    fs::create_dir_all(&cwd_dir).unwrap();
    fs::create_dir_all(&prepend_dir).unwrap();

    let target = work_dir.join("target.sh");
    write_exec_script(
        &target,
        "#!/bin/sh\n\
         printf 'DEMO_VAR=%s\\n' \"$DEMO_VAR\"\n\
         printf 'DROP_ME=%s\\n' \"$DROP_ME\"\n\
         printf 'FIRST_PATH=%s\\n' \"$(printf '%s' \"$PATH\" | cut -d: -f1)\"\n\
         printf 'PWD=%s\\n' \"$(pwd)\"\n\
         printf 'ARGS='\n\
         sep=''\n\
         for a in \"$@\"; do\n\
           printf '%s%s' \"$sep\" \"$a\"\n\
           sep='|'\n\
         done\n\
         printf '\\n'\n\
         exit 42\n",
    );

    let out_path = work_dir.join("demo-runner");
    let created = parse_json(
        &scratch
            .vibe()
            .args([
                "app",
                "runner",
                "create",
                "--target",
                target.to_str().unwrap(),
                "--out",
                out_path.to_str().unwrap(),
                "--arg",
                "fixed1",
                "--arg",
                "fixed two",
                "--env",
                "DEMO_VAR=hello_world",
                "--unset-env",
                "DROP_ME",
                "--path-prepend",
                prepend_dir.to_str().unwrap(),
                "--cwd",
                cwd_dir.to_str().unwrap(),
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(created["mode"], "binary");
    assert_eq!(created["binary_format"], "elf");
    assert_eq!(created["sha256"].as_str().unwrap().len(), 64);

    let expected_stdout = format!(
        "DEMO_VAR=hello_world\n\
         DROP_ME=\n\
         FIRST_PATH={}\n\
         PWD={}\n\
         ARGS=fixed1|fixed two|caller-1|two words\n",
        prepend_dir.display(),
        cwd_dir.display(),
    );

    let run_launcher = |path: &Path| {
        let out = Command::new(path)
            .args(["caller-1", "two words"])
            .env("DROP_ME", "must_be_unset")
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(42),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected_stdout);
    };

    // 1. Execute generated native exe-runner binary.
    run_launcher(&out_path);

    // 2. Inspect binary via CLI.
    let inspected_bin = parse_json(
        &scratch
            .vibe()
            .args([
                "app",
                "runner",
                "inspect",
                out_path.to_str().unwrap(),
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(inspected_bin["format"], "binary");
    assert_eq!(inspected_bin["binary_format"], "elf");
    assert_eq!(inspected_bin["spec"]["target"], target.to_str().unwrap());
    assert_eq!(
        inspected_bin["spec"]["args"],
        serde_json::json!(["fixed1", "fixed two"])
    );
    assert_eq!(inspected_bin["spec"]["env_set"]["DEMO_VAR"], "hello_world");
    assert_eq!(
        inspected_bin["spec"]["env_unset"],
        serde_json::json!(["DROP_ME"])
    );

    // 3. Convert binary -> script via `--path`.
    let to_script = parse_json(
        &scratch
            .vibe()
            .args([
                "app",
                "runner",
                "convert",
                "--path",
                out_path.to_str().unwrap(),
                "--to",
                "script",
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(to_script["to"], "script");
    assert_eq!(to_script["actions"].as_array().unwrap().len(), 1);
    assert_eq!(to_script["actions"][0]["changed"], true);
    assert_eq!(to_script["actions"][0]["from_mode"], "binary");
    assert_eq!(to_script["actions"][0]["to_mode"], "script");

    // 4. Inspect & execute converted managed script.
    let inspected_script = parse_json(
        &scratch
            .vibe()
            .args([
                "app",
                "runner",
                "inspect",
                out_path.to_str().unwrap(),
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(inspected_script["format"], "script");
    assert_eq!(inspected_script["spec"], inspected_bin["spec"]);
    run_launcher(&out_path);

    // 5. Convert script -> binary via `--path` and execute again.
    let to_binary = parse_json(
        &scratch
            .vibe()
            .args([
                "app",
                "runner",
                "convert",
                "--path",
                out_path.to_str().unwrap(),
                "--to",
                "binary",
                "--json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(to_binary["to"], "binary");
    assert_eq!(to_binary["actions"][0]["changed"], true);
    assert_eq!(to_binary["actions"][0]["from_mode"], "script");
    assert_eq!(to_binary["actions"][0]["to_mode"], "binary");
    run_launcher(&out_path);
}

#[test]
fn cli_install_flags_precedence_and_conflict_checks() {
    let r = AppRegistry::new();

    // Conflict checks: `--system-launcher` and `--no-system-launcher` are mutually exclusive.
    for args in [
        vec![
            "install",
            "-g",
            "org.example/demo",
            "--system-launcher",
            "--no-system-launcher",
        ],
        vec![
            "update",
            "-g",
            "org.example/demo",
            "--system-launcher",
            "--no-system-launcher",
        ],
        vec![
            "app",
            "launchers",
            "--export-system",
            "--system-launcher",
            "--no-system-launcher",
        ],
    ] {
        let out = r.vibe(&args);
        assert!(
            !out.status.success(),
            "expected conflict refusal for {args:?}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("cannot be used with"),
            "expected clap conflict error for {args:?}, got: {stderr}"
        );
    }

    // Build a local app package with a `wrapper` step so we can inspect the
    // generated wrapper format across `site-profile.toml`, `config.toml`, and CLI flags.
    let pkg_root = r.package(
        "wrapdemo",
        "1.0.0",
        "wrapdemo",
        r#"
[[installer_options.steps]]
id = 'copy'
title = 'Copy executable'
kind = 'copy'
from = 'payload'

[[installer_options.steps]]
id = 'wrap'
title = 'Emit wrapper'
kind = 'wrapper'
output = 'bin/wrap-entry'
target = '$app_bin/real-tool'
args = ['--wrapped']

[[installer_options.launchers]]
id = 'main'
name = 'Wrap Demo'
executable = '$app_bin/wrap-entry'
kind = 'gui'
menu = true

[[installer_options.public_commands]]
name = 'wrapdemo'
launcher = 'main'
"#,
    );
    r.script(&pkg_root, "real-tool", "wrapdemo");

    let wrapper_path = r
        .settings()
        .join("opt/apps/wrapdemo/org.example.wrapdemo@1.0.0/bin/wrap-entry");

    let inspect_format = || -> String {
        let doc = parse_json(&r.vibe(&[
            "app",
            "runner",
            "inspect",
            wrapper_path.to_str().unwrap(),
            "--json",
        ]));
        doc["format"].as_str().unwrap().to_owned()
    };

    // Level 1 (site-profile.toml): mode = "script" wins over default Binary.
    fs::write(
        r.settings().join("site-profile.toml"),
        "schema = 1\n[launchers]\nmode = \"script\"\n",
    )
    .unwrap();
    ok(&r.app(
        &["install", "-g"],
        "org.example/wrapdemo",
        &["--offline", "--unattended", "--json"],
    ));
    assert_eq!(inspect_format(), "script");

    // Level 2 (config.toml > site-profile.toml): config mode = "binary" overrides site "script",
    // and `--no-system-launcher` overrides config `system = true` without tripping project-flag guard.
    fs::write(
        r.settings().join("config.toml"),
        "[launchers]\nmode = \"binary\"\nsystem = true\n",
    )
    .unwrap();
    ok(&r.app(
        &["install", "-g"],
        "org.example/wrapdemo",
        &[
            "--force",
            "--no-system-launcher",
            "--offline",
            "--unattended",
            "--json",
        ],
    ));
    assert_eq!(inspect_format(), "binary");

    // Level 3 (CLI > config.toml): `--launcher-mode script` overrides config mode = "binary".
    ok(&r.app(
        &["install", "-g"],
        "org.example/wrapdemo",
        &[
            "--force",
            "--launcher-mode",
            "script",
            "--no-system-launcher",
            "--offline",
            "--unattended",
            "--json",
        ],
    ));
    assert_eq!(inspect_format(), "script");

    // `vibe app launchers --export-system` accepts `--launcher-mode` & `--no-system-launcher`.
    let export = parse_json(&r.vibe(&[
        "app",
        "launchers",
        "--export-system",
        "--launcher-mode",
        "binary",
        "--no-system-launcher",
        "--dry-run",
        "--json",
    ]));
    assert_eq!(export["dry_run"], true);
    assert_eq!(export["entries"].as_array().unwrap().len(), 1);
}

#[test]
fn vibe_app_proxy_reads_protocol_9_and_applies_launcher_env() {
    let r = AppRegistry::new();
    let pkg_root = r.package(
        "envapp",
        "1.0.0",
        "envapp",
        r#"
[[installer_options.steps]]
id = 'copy'
title = 'Copy executable'
kind = 'copy'
from = 'payload'

[[installer_options.launchers]]
id = 'main'
name = 'Env App'
executable = '$app_bin/envcmd'
kind = 'command'

[installer_options.launchers.env]
VIBE_TEST_ROOT = '$app_root'
VIBE_TEST_BIN = '$app_bin'
VIBE_TEST_HOME = '$vibe_home'
VIBE_TEST_LITERAL = 'exact-value'

[[installer_options.public_commands]]
name = 'envcmd'
launcher = 'main'
"#,
    );
    let script_path = pkg_root.join("payload/bin/envcmd");
    write_exec_script(
        &script_path,
        "#!/bin/sh\n\
         printf 'ROOT=%s\\n' \"$VIBE_TEST_ROOT\"\n\
         printf 'BIN=%s\\n' \"$VIBE_TEST_BIN\"\n\
         printf 'HOME=%s\\n' \"$VIBE_TEST_HOME\"\n\
         printf 'LIT=%s\\n' \"$VIBE_TEST_LITERAL\"\n",
    );

    ok(&r.app(
        &["install", "-g"],
        "org.example/envapp",
        &["--offline", "--unattended", "--json"],
    ));

    let index = r.index();
    assert_eq!(
        index["protocol"], "vibe-user-applications/9",
        "launcher.env must upgrade the persisted index to protocol /9"
    );

    let out = Command::new(r.settings().join("opt/bin/envcmd"))
        .env_remove("VIBE_APP_USE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "proxy failed: status={} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let expected_root = fs::canonicalize(
        r.settings()
            .join("opt/apps/envapp/org.example.envapp@1.0.0"),
    )
    .unwrap();
    let expected_home = fs::canonicalize(r.settings()).unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout,
        format!(
            "ROOT={}\nBIN={}\nHOME={}\nLIT=exact-value\n",
            expected_root.display(),
            expected_root.join("bin").display(),
            expected_home.display(),
        )
    );
}
