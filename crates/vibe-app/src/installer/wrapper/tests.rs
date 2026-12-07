//! Unit and end-to-end tests for `StepKind::Wrapper` staging, relocation,
//! and `applications/runners.toml` receipt commit (`PROP-059#launcher-runtime`).

use super::*;
use sha2::{Digest, Sha256};
use std::process::Command;
use vibe_core::progress::Progress;
use vibe_exe_runner_kit::{inspect_binary, parse_managed_script};

use crate::agents::AgentHooks;
use crate::operations::{InstallRequest, OperationContext, ResolverScope, install};
use crate::runners::RunnersLedger;
use crate::settings::SettingsRoot;
use crate::steps::HostFacts;

#[test]
#[cfg(unix)]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
fn wrapper_step_emits_relocatable_exe_runner_by_default_and_script_when_selected() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let pkg_root = dir.path().join("pkg");
    let vibe_home = dir.path().join("home");
    fs::create_dir_all(&pkg_root).unwrap();
    fs::create_dir_all(&vibe_home).unwrap();

    let decl = WrapperStepDecl {
        output: "bin/demo".into(),
        target: "$app_root/libexec/real-demo".into(),
        args: vec!["--fixed".into(), "$app_root/share".into()],
        env_unset: vec!["DROP_ME".into()],
        path_prepend: vec!["$app_root/libexec".into()],
        working_directory: Some("$app_root".into()),
        gui: false,
        icon: None,
        env: [("DEMO_HOME".to_owned(), "$app_root".to_owned())].into(),
    };

    for mode in [LauncherMode::Binary, LauncherMode::Script] {
        let out = dir.path().join(format!("out-{mode:?}"));
        let libexec = out.join("libexec");
        fs::create_dir_all(&libexec).unwrap();
        let target_script = libexec.join("real-demo");
        fs::write(
            &target_script,
            "#!/bin/sh\nprintf '%s|%s|%s|%s\\n' \"$DEMO_HOME\" \"$(pwd)\" \"$1\" \"$2\"\n",
        )
        .unwrap();
        fs::set_permissions(&target_script, fs::Permissions::from_mode(0o755)).unwrap();

        let staged = stage(&WrapperRequest {
            step_id: "wrap-demo",
            decl: &decl,
            out: &out,
            package_root: &pkg_root,
            vibe_home: &vibe_home,
            package_key: "org.example/demo@1.0.0",
            mode,
            option: None,
            app_icon: None,
        })
        .unwrap();

        assert_eq!(staged.path_rel, "bin/demo");
        assert_eq!(staged.mode, mode);
        assert_eq!(staged.sha256.len(), 64);
        assert_eq!(staged.spec.target, "$exe_dir/../libexec/real-demo");
        assert_eq!(
            staged.spec.working_directory.as_deref(),
            Some("$exe_dir/..")
        );
        assert_eq!(staged.spec.env_set["DEMO_HOME"], "$exe_dir/..");
        assert_eq!(staged.spec.path_prepend, vec!["$exe_dir/../libexec"]);

        let wrapper_bytes = fs::read(out.join("bin/demo")).unwrap();
        let digest = format!("{:x}", Sha256::digest(&wrapper_bytes));
        assert_eq!(staged.sha256, digest);

        match mode {
            LauncherMode::Binary => {
                let inspected = inspect_binary(&wrapper_bytes).unwrap();
                assert_eq!(inspected.spec, staged.spec);
            }
            LauncherMode::Script => {
                let text = String::from_utf8(wrapper_bytes).unwrap();
                let parsed = parse_managed_script(&text).unwrap().unwrap();
                assert_eq!(parsed, staged.spec);
            }
        }

        // Relocate the entire payload tree and execute WITHOUT rewriting the wrapper.
        let moved = dir.path().join(format!("moved-{mode:?}"));
        fs::rename(&out, &moved).unwrap();
        let canon_moved = fs::canonicalize(&moved).unwrap();
        let output = Command::new(moved.join("bin/demo"))
            .arg("--user-arg")
            .env("DROP_ME", "stale")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "relocated {mode:?} wrapper failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let expected_home = canon_moved.display().to_string();
        let parts: Vec<&str> = stdout.trim().split('|').collect();
        assert_eq!(parts.len(), 4, "unexpected output: {stdout}");
        assert_eq!(fs::canonicalize(parts[0]).unwrap(), canon_moved);
        assert_eq!(parts[1], expected_home);
        assert_eq!(parts[2], "--fixed");
        assert!(
            parts[3].ends_with("/share"),
            "unexpected arg2: {}",
            parts[3]
        );
    }
}

#[test]
#[cfg(unix)]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
fn wrapper_step_records_sha256_receipt_in_runners_toml() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("settings"));
    let pkg_root = dir.path().join("pkg");
    fs::create_dir_all(&pkg_root).unwrap();
    fs::write(pkg_root.join("real-demo"), "#!/bin/sh\necho ok\n").unwrap();
    fs::set_permissions(
        pkg_root.join("real-demo"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let manifest_toml = r#"[package]
group = "org.example"
name = "demo"
version = "1.0.0"
kind = "app"
description = "Wrapper test package"

[application]
id = "demo"
portable = true

[[installer_options]]
id = "linux-wrap"
name = "Linux wrapper"
platform = "linux"
platform_name = "Linux"
arch = "x86_64"
result = "owned"

[[installer_options.steps]]
id = "copy-bin"
title = "Copy real binary"
kind = "copy"
from = "real-demo"
to = "libexec/real-demo"

[[installer_options.steps]]
id = "wrap-demo"
title = "Generate demo wrapper"
kind = "wrapper"
output = "bin/demo"
target = "$app_root/libexec/real-demo"
args = ["--flag"]
working_directory = "$app_root"

[installer_options.steps.env]
DEMO_HOME = "$app_root"

[[installer_options.launchers]]
id = "main"
name = "Demo"
executable = "$app_bin/demo"
kind = "command"
default = true
"#;
    fs::write(pkg_root.join("vibe.toml"), manifest_toml).unwrap();
    let manifest = vibe_core::manifest::Manifest::parse_str(manifest_toml).unwrap();
    let resolved = crate::from_manifest(
        manifest,
        pkg_root,
        crate::PackageCoordinate {
            group: "org.example".into(),
            name: "demo".into(),
            version: "1.0.0".into(),
        },
    )
    .unwrap();

    let proxy_image = dir.path().join("vibe-app-proxy");
    fs::write(&proxy_image, b"proxy").unwrap();
    let progress = Progress::default();
    let ctx = OperationContext {
        http_client: None,
        download_headers: None,
        import_scope: None,
        missing_command: None,
        settings: &settings,
        json: false,
        offline: true,
        chooser: None,
        proxy_image: &proxy_image,
        facts: HostFacts::default(),
        feature_chooser: None,
        parameter_prompt: None,
        license_prompt: None,
        on_plan: None,
        on_notice: None,
        progress: &progress,
        quiet_children: true,
        panel: None,
        on_step_log: None,
        interrupt: None,
        agent: AgentHooks::default(),
        resolver: None,
        resolver_scope: ResolverScope::Caller,
        source_reader: None,
        environment: None,
        search_path: None,
        user_config: None,
    };

    let mut req = InstallRequest::default();
    req.choice.platform = Some("linux".into());
    req.choice.arch = Some("x86_64".into());
    req.choice.installer = Some("linux-wrap".into());

    let outcome = install(&ctx, &resolved, &req).unwrap();
    let app_root = outcome.app_root.unwrap();
    let placed_wrapper = app_root.join("bin/demo");
    assert!(placed_wrapper.is_file());

    let ledger = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger.schema_version, 1);
    assert_eq!(ledger.runners.len(), 1);
    let receipt = &ledger.runners[0];
    assert_eq!(receipt.key, "org.example/demo@1.0.0");
    assert_eq!(receipt.step_id, "wrap-demo");
    assert_eq!(receipt.path_rel, "bin/demo");
    assert_eq!(receipt.mode, LauncherMode::Binary);
    assert_eq!(receipt.spec.target, "$exe_dir/../libexec/real-demo");
    assert_eq!(receipt.spec.env_set["DEMO_HOME"], "$exe_dir/..");

    let actual_sha = format!("{:x}", Sha256::digest(fs::read(&placed_wrapper).unwrap()));
    assert_eq!(receipt.sha256, actual_sha);

    // Script mode replaces the receipt cleanly in place.
    let script_req = req.clone().with_launcher_mode(LauncherMode::Script);
    install(&ctx, &resolved, &script_req).unwrap();
    let ledger = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger.runners.len(), 1);
    assert_eq!(ledger.runners[0].mode, LauncherMode::Script);
    let actual_script_sha = format!("{:x}", Sha256::digest(fs::read(&placed_wrapper).unwrap()));
    assert_eq!(ledger.runners[0].sha256, actual_script_sha);

    // If a later prepare step fails before placement, runners.toml stays untouched.
    let failing_settings = SettingsRoot::new(&dir.path().join("failing-settings"));
    let failing_toml = format!(
        "{manifest_toml}\n[[installer_options.steps]]\nid = \"boom\"\ntitle = \"Fail before placement\"\nkind = \"shell\"\ncommand = \"exit 1\"\n"
    );
    let failing_manifest = vibe_core::manifest::Manifest::parse_str(&failing_toml).unwrap();
    let failing_resolved = crate::from_manifest(
        failing_manifest,
        dir.path().join("pkg"),
        crate::PackageCoordinate {
            group: "org.example".into(),
            name: "demo".into(),
            version: "1.0.0".into(),
        },
    )
    .unwrap();
    let failing_ctx = OperationContext {
        settings: &failing_settings,
        ..ctx
    };
    assert!(install(&failing_ctx, &failing_resolved, &req).is_err());
    assert!(
        !failing_settings.runners_path().exists(),
        "runners.toml must not be written when placement fails"
    );
}
