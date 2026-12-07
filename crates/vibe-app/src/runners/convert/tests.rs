//! Unit tests for bidirectional `binary <-> script` conversion, safety refusals,
//! dry-run planning, and package/all surface updates (`PROP-059#launcher-runtime`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use vibe_exe_runner_kit::{LauncherMode, LauncherScope, RunnerSpec};

use super::*;
use crate::index::Index;
use crate::proxies::ownership::inventory_path;
use crate::proxies::sync;
use crate::runners::receipts::{ExportedRunnerReceipt, RunnersLedger, StagedWrapper};
use crate::runners::standalone::{create_standalone, inspect_path};
use crate::{EventKind, HomeEvent, SettingsRoot, Storage, app_root};

fn rich_spec() -> RunnerSpec {
    let mut env_set = BTreeMap::new();
    env_set.insert("APP_MODE".into(), "release".into());
    env_set.insert("APP_HOME".into(), "$exe_dir/../share".into());
    RunnerSpec {
        target: "$exe_dir/../libexec/demo".into(),
        args: vec!["--flag".into(), "value with spaces".into()],
        env_set,
        env_unset: vec!["LEGACY_VAR".into()],
        path_prepend: vec!["$exe_dir/../tools".into()],
        working_directory: Some("$exe_dir/..".into()),
        target_relative: true,
        cwd_relative: true,
        gui: false,
        icon_hint: Some("/opt/demo/icon.png".into()),
        launcher_key: Some("org.example/demo@1.0.0#main".into()),
        vibe_home: Some("/tmp/vibe-home".into()),
        scope: LauncherScope::User,
    }
}

#[test]
fn standalone_binary_to_script_to_binary_round_trip_is_lossless() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    let bin_path = dir
        .path()
        .join(if cfg!(windows) { "demo.exe" } else { "demo" });
    let spec = rich_spec();

    let created = create_standalone(&spec, &bin_path, LauncherMode::Binary, None).unwrap();
    assert_eq!(created.mode, LauncherMode::Binary);
    assert!(created.binary_format.is_some());
    assert_eq!(created.sha256.len(), 64);

    let inspected_bin = inspect_path(&bin_path).unwrap();
    assert_eq!(inspected_bin.format, LauncherMode::Binary);
    assert_eq!(inspected_bin.spec, spec);
    assert_eq!(inspected_bin.sha256, created.sha256);

    // Binary -> Script
    let to_script = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Path(bin_path.clone()),
            to: LauncherMode::Script,
            force: false,
            dry_run: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(to_script.actions.len(), 1);
    assert!(to_script.actions[0].changed);
    assert_eq!(to_script.actions[0].from_mode, LauncherMode::Binary);
    assert_eq!(to_script.actions[0].to_mode, LauncherMode::Script);
    assert!(to_script.actions[0].new_sha256.is_some());

    let script_path = to_script.actions[0].to_path.clone();
    let inspected_script = inspect_path(&script_path).unwrap();
    assert_eq!(inspected_script.format, LauncherMode::Script);
    assert_eq!(inspected_script.spec, spec);
    assert_eq!(inspected_script.binary_format, None);

    // Script -> Binary
    let to_binary = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Path(script_path),
            to: LauncherMode::Binary,
            force: false,
            dry_run: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(to_binary.actions.len(), 1);
    assert!(to_binary.actions[0].changed);
    assert_eq!(to_binary.actions[0].from_mode, LauncherMode::Script);
    assert_eq!(to_binary.actions[0].to_mode, LauncherMode::Binary);

    let final_path = to_binary.actions[0].to_path.clone();
    let inspected_final = inspect_path(&final_path).unwrap();
    assert_eq!(inspected_final.format, LauncherMode::Binary);
    assert_eq!(inspected_final.spec, spec);
    assert!(inspected_final.binary_format.is_some());
}

#[test]
fn modified_script_is_refused_without_force_and_preserved_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    let script_path = dir
        .path()
        .join(if cfg!(windows) { "demo.cmd" } else { "demo" });
    let spec = RunnerSpec::new("/usr/bin/env");
    create_standalone(&spec, &script_path, LauncherMode::Script, None).unwrap();

    // User manually modifies the managed script on disk.
    let mut modified_text = fs::read_to_string(&script_path).unwrap();
    modified_text.push_str("# local user customization\n");
    fs::write(&script_path, &modified_text).unwrap();
    let modified_bytes = fs::read(&script_path).unwrap();

    // Without --force: refused with ModifiedLauncher and file preserved untouched!
    let err = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Path(script_path.clone()),
            to: LauncherMode::Binary,
            force: false,
            dry_run: false,
        },
        None,
    )
    .unwrap_err();
    assert_eq!(err.code(), "modified_launcher");
    assert!(matches!(
        err,
        AppError::Runner(RunnerError::ModifiedLauncher { .. })
    ));
    assert_eq!(
        fs::read(&script_path).unwrap(),
        modified_bytes,
        "modified script must be preserved verbatim when refused"
    );

    // With --force: succeeds and reconstructs from valid vibe-spec-b64 header!
    let forced = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Path(script_path),
            to: LauncherMode::Binary,
            force: true,
            dry_run: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(forced.actions.len(), 1);
    assert!(forced.actions[0].changed);
    let rebuilt = inspect_path(&forced.actions[0].to_path).unwrap();
    assert_eq!(rebuilt.format, LauncherMode::Binary);
    assert_eq!(rebuilt.spec, spec);
}

#[test]
fn foreign_script_without_vibe_header_is_always_refused() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    let foreign = dir.path().join("custom.sh");
    let raw = b"#!/bin/sh\necho hello from user script\n";
    fs::write(&foreign, raw).unwrap();

    for force in [false, true] {
        let err = convert(
            &settings,
            &ConvertOptions {
                target: ConvertTarget::Path(foreign.clone()),
                to: LauncherMode::Binary,
                force,
                dry_run: false,
            },
            None,
        )
        .unwrap_err();
        assert_eq!(err.code(), "foreign_launcher");
        assert!(matches!(
            err,
            AppError::Runner(RunnerError::ForeignLauncher { .. })
        ));
        assert_eq!(
            fs::read(&foreign).unwrap(),
            raw,
            "foreign script must never be modified even with force={force}"
        );
    }
}

#[test]
fn dry_run_convert_plans_actions_with_zero_writes() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));

    // 1. Standalone dry-run.
    let standalone = dir.path().join("standalone-bin");
    let spec = RunnerSpec::new("/bin/echo");
    create_standalone(&spec, &standalone, LauncherMode::Binary, None).unwrap();
    let before_standalone = fs::read(&standalone).unwrap();

    let standalone_report = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Path(standalone.clone()),
            to: LauncherMode::Script,
            force: false,
            dry_run: true,
        },
        None,
    )
    .unwrap();
    assert!(standalone_report.dry_run);
    assert_eq!(standalone_report.actions.len(), 1);
    assert!(standalone_report.actions[0].changed);
    assert_eq!(standalone_report.actions[0].new_sha256, None);
    assert_eq!(fs::read(&standalone).unwrap(), before_standalone);

    // 2. Managed home dry-run (exported launcher + proxy).
    let index_bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../formats/corpora/application/e2/index.json"
    ));
    let index = Index::parse(index_bytes).unwrap();
    index
        .save(&settings, &HomeEvent::new(EventKind::Updated))
        .unwrap();

    let proxy_image = dir.path().join("vibe-app-proxy");
    fs::write(&proxy_image, b"vibe-user-applications/3 proxy").unwrap();
    sync(
        &settings,
        &BTreeSet::new(),
        &BTreeSet::from(["edit".to_owned()]),
        &proxy_image,
    )
    .unwrap();

    let exported_bin = dir.path().join("exported-edit");
    let created_exp = create_standalone(&spec, &exported_bin, LauncherMode::Binary, None).unwrap();
    {
        let lock = settings.lock().unwrap();
        let mut ledger = RunnersLedger::default();
        ledger.replace_exported(vec![ExportedRunnerReceipt {
            key: "org.example/editor@1.2.0#edit".into(),
            installation_key: "org.example/editor@1.2.0".into(),
            scope: LauncherScope::User,
            format: LauncherMode::Binary,
            sha256: created_exp.sha256.clone(),
            binary_path: exported_bin.display().to_string(),
            cli_paths: Vec::new(),
            spec: spec.clone(),
        }]);
        ledger.save_locked(&settings, &lock).unwrap();
    }

    let runners_before = fs::read(settings.runners_path()).unwrap();
    let proxies_before = fs::read(inventory_path(&settings)).unwrap();
    let proxy_file = settings.proxy_dir().join(crate::proxy_file_name("edit"));
    let proxy_bytes_before = fs::read(&proxy_file).unwrap();
    let exported_bytes_before = fs::read(&exported_bin).unwrap();

    let report = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::All,
            to: LauncherMode::Script,
            force: false,
            dry_run: true,
        },
        Some(&proxy_image),
    )
    .unwrap();
    assert!(report.dry_run);
    assert_eq!(report.actions.len(), 2);
    assert!(
        report
            .actions
            .iter()
            .all(|a| a.changed && a.new_sha256.is_none())
    );
    assert_eq!(fs::read(settings.runners_path()).unwrap(), runners_before);
    assert_eq!(fs::read(inventory_path(&settings)).unwrap(), proxies_before);
    assert_eq!(fs::read(&proxy_file).unwrap(), proxy_bytes_before);
    assert_eq!(fs::read(&exported_bin).unwrap(), exported_bytes_before);
}

#[test]
fn package_convert_updates_wrappers_exported_and_proxies_and_receipts() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    let index_bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../formats/corpora/application/e2/index.json"
    ));
    let index = Index::parse(index_bytes).unwrap();
    let key = "org.example/editor@1.2.0".to_owned();
    crate::create_library(&settings.default_library_path(), crate::DEFAULT_LIBRARY).unwrap();
    index
        .save(&settings, &HomeEvent::new(EventKind::Updated))
        .unwrap();
    let storage = Storage::load(&settings).unwrap();
    let payload_root = app_root(index.installations.get(&key).unwrap(), &storage).unwrap();
    let wrapper_rel = if cfg!(windows) {
        "bin/edit-wrap.exe"
    } else {
        "bin/edit-wrap"
    };
    let wrapper_path = payload_root.join(wrapper_rel);

    let spec = RunnerSpec::new("/usr/bin/true");
    let created_wrap = create_standalone(&spec, &wrapper_path, LauncherMode::Binary, None).unwrap();
    let exported_path = dir.path().join(if cfg!(windows) {
        "exp-edit.exe"
    } else {
        "exp-edit"
    });
    let created_exp = create_standalone(&spec, &exported_path, LauncherMode::Binary, None).unwrap();
    {
        let lock = settings.lock().unwrap();
        let mut ledger = RunnersLedger::default();
        ledger.replace_for_key(
            &key,
            &[StagedWrapper {
                step_id: "wrap".into(),
                path_rel: wrapper_rel.into(),
                mode: LauncherMode::Binary,
                sha256: created_wrap.sha256.clone(),
                spec: spec.clone(),
            }],
        );
        ledger.replace_exported(vec![ExportedRunnerReceipt {
            key: format!("{key}#edit"),
            installation_key: key.clone(),
            scope: LauncherScope::User,
            format: LauncherMode::Binary,
            sha256: created_exp.sha256.clone(),
            binary_path: exported_path.display().to_string(),
            cli_paths: Vec::new(),
            spec: spec.clone(),
        }]);
        ledger.save_locked(&settings, &lock).unwrap();
    }

    let proxy_image = dir.path().join("vibe-app-proxy");
    fs::write(&proxy_image, b"vibe-user-applications/3 proxy").unwrap();
    sync(
        &settings,
        &BTreeSet::new(),
        &BTreeSet::from(["edit".to_owned()]),
        &proxy_image,
    )
    .unwrap();

    // Package conversion: Binary -> Script across Wrapper, Exported, and Proxy.
    let to_script = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Package("org.example/editor".into()),
            to: LauncherMode::Script,
            force: false,
            dry_run: false,
        },
        Some(&proxy_image),
    )
    .unwrap();
    assert_eq!(to_script.actions.len(), 3);
    assert!(
        to_script
            .actions
            .iter()
            .all(|a| a.changed && a.new_sha256.is_some())
    );

    let ledger_script = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger_script.runners[0].mode, LauncherMode::Script);
    assert_eq!(ledger_script.exported[0].format, LauncherMode::Script);
    assert_eq!(
        inspect_path(&to_script.actions[0].to_path).unwrap().format,
        LauncherMode::Script
    );
    assert_eq!(
        inspect_path(&to_script.actions[1].to_path).unwrap().format,
        LauncherMode::Script
    );
    assert_eq!(
        inspect_path(&to_script.actions[2].to_path).unwrap().format,
        LauncherMode::Script
    );

    // Package conversion back: Script -> Binary across all 3 surfaces.
    let to_bin = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::Package("org.example/editor".into()),
            to: LauncherMode::Binary,
            force: false,
            dry_run: false,
        },
        Some(&proxy_image),
    )
    .unwrap();
    assert_eq!(to_bin.actions.len(), 3);
    assert!(
        to_bin
            .actions
            .iter()
            .all(|a| a.changed && a.new_sha256.is_some())
    );
    let ledger_bin = RunnersLedger::load(&settings).unwrap();
    assert_eq!(ledger_bin.runners[0].mode, LauncherMode::Binary);
    assert_eq!(ledger_bin.exported[0].format, LauncherMode::Binary);
}
