//! Tests for managed script proxies, `proxies.toml` schema 2, protocol upgrade
//! preservation, and Windows `.exe <-> .cmd` swap safety (`PROP-059#proxy`).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use vibe_exe_runner_kit::{LauncherMode, parse_managed_script};

use super::*;
use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::index::Index;
use crate::proxies::ownership::{
    INVENTORY_SCHEMA_V1, INVENTORY_SCHEMA_V2, Inventory, inventory_path,
};
use crate::proxies::{for_publication, proxy_file_name, sync};
use crate::runners::{ConvertOptions, ConvertTarget, convert, inspect_path};
use crate::{EventKind, HomeEvent, SettingsRoot};

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn schema1_proxies_toml_loads_cleanly_as_binary_and_stays_schema1() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(dir.path());
    let path = inventory_path(&settings);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let sha = digest(b"proxy-bin");
    fs::write(
        &path,
        format!("schema = 1\n\n[[proxy]]\nname = \"tool\"\nsha256 = \"{sha}\"\n"),
    )
    .unwrap();

    let inv = Inventory::load(&settings).unwrap();
    let entry = inv.entry("tool").expect("schema 1 record should load");
    assert_eq!(entry.format, LauncherMode::Binary);
    assert_eq!(entry.sha256, sha);
    inv.save().unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(
        saved.contains(&format!("schema = {INVENTORY_SCHEMA_V1}")),
        "all-binary inventory must remain schema 1: {saved}"
    );
    assert!(
        !saved.contains("format ="),
        "binary format must be omitted in schema 1: {saved}"
    );
}

#[test]
fn proxy_convert_to_script_survives_subsequent_sync_captured_and_protocol_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    let index_bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../formats/corpora/application/e2/index.json"
    ));
    let old_index = Index::parse(index_bytes).unwrap();
    old_index
        .save(&settings, &HomeEvent::new(EventKind::Updated))
        .unwrap();

    let image = dir.path().join("vibe-app-proxy");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::write(
            &image,
            "#!/bin/sh\n# vibe-user-applications/4\n[ \"$1\" = --supports-index ] || exit 127\ncase \"$2\" in 'vibe-user-applications/3'|'vibe-user-applications/4') printf '%s\\n' \"$2\";; *) exit 127;; esac\n",
        )
        .unwrap();
        fs::set_permissions(&image, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(not(unix))]
    {
        fs::write(&image, b"vibe-user-applications/4 proxy image").unwrap();
    }

    // Initial sync installs a binary proxy and writes schema 1 proxies.toml.
    sync(&settings, &names(&[]), &names(&["edit"]), &image).unwrap();
    let inv_text_before = fs::read_to_string(inventory_path(&settings)).unwrap();
    assert!(inv_text_before.contains(&format!("schema = {INVENTORY_SCHEMA_V1}")));

    // Convert the proxy to a managed script.
    let report = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::All,
            to: LauncherMode::Script,
            force: false,
            dry_run: false,
        },
        Some(&image),
    )
    .unwrap();
    assert_eq!(report.actions.len(), 1);
    assert!(report.actions[0].changed);
    assert_eq!(report.actions[0].to_mode, LauncherMode::Script);

    let script_path = report.actions[0].to_path.clone();
    let script_bytes_after_convert = fs::read(&script_path).unwrap();
    let inspected = inspect_path(&script_path).unwrap();
    assert_eq!(inspected.format, LauncherMode::Script);
    assert_eq!(inspected.spec.launcher_key.as_deref(), Some("proxy:edit"));

    let inv_text_script = fs::read_to_string(inventory_path(&settings)).unwrap();
    assert!(
        inv_text_script.contains(&format!("schema = {INVENTORY_SCHEMA_V2}")),
        "script proxy must write schema 2: {inv_text_script}"
    );
    assert!(
        inv_text_script.contains("format = \"script\""),
        "script proxy must record format = script: {inv_text_script}"
    );

    // Subsequent sync_captured (as triggered by `vibe app use` / `expose` / `update -g` / `rollback`)
    // MUST preserve the script proxy and NEVER fail with ForeignProxy.
    sync(&settings, &names(&["edit"]), &names(&["edit"]), &image).unwrap();
    assert_eq!(
        fs::read(&script_path).unwrap(),
        script_bytes_after_convert,
        "sync_captured must not clobber a converted script proxy"
    );

    // Subsequent index protocol upgrade (v3 -> v4) MUST preserve the script proxy
    // and NOT overwrite it with binary image bytes or fail preflight.
    let mut next_index = old_index.clone();
    next_index
        .installations
        .get_mut("org.example/editor@1.2.0")
        .unwrap()
        .secret_origins
        .insert(
            "token".into(),
            vibe_wire::generated::shared::ConfigurationParameterOrigin::Explicit(Box::new(
                vibe_wire::generated::shared::ConfigurationParameterOriginExplicit {},
            )),
        );
    {
        let lock = settings.lock().unwrap();
        let captured = for_publication(&settings, &next_index, &image).unwrap();
        next_index
            .publish_locked(
                &settings,
                &HomeEvent::new(EventKind::Updated),
                &lock,
                captured.as_ref(),
            )
            .unwrap();
    }
    assert_eq!(
        fs::read(&script_path).unwrap(),
        script_bytes_after_convert,
        "index protocol upgrade must preserve converted script proxy"
    );

    // Converting back to Binary restores binary bytes and returns proxies.toml to schema 1.
    let back = convert(
        &settings,
        &ConvertOptions {
            target: ConvertTarget::All,
            to: LauncherMode::Binary,
            force: false,
            dry_run: false,
        },
        Some(&image),
    )
    .unwrap();
    assert_eq!(back.actions.len(), 1);
    assert!(back.actions[0].changed);
    assert_eq!(back.actions[0].to_mode, LauncherMode::Binary);
    let bin_path = settings.proxy_dir().join(proxy_file_name("edit"));
    assert_eq!(fs::read(&bin_path).unwrap(), fs::read(&image).unwrap());
    let inv_text_binary = fs::read_to_string(inventory_path(&settings)).unwrap();
    assert!(
        inv_text_binary.contains(&format!("schema = {INVENTORY_SCHEMA_V1}")),
        "returning all proxies to binary must revert to schema 1: {inv_text_binary}"
    );
}

#[test]
fn windows_proxy_extension_swap_checks_destination_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let settings = SettingsRoot::new(&dir.path().join("home"));
    let bin_dir = settings.proxy_dir();
    fs::create_dir_all(&bin_dir).unwrap();

    let image_bytes = b"MZ-fake-vibe-user-applications/4-proxy";
    let exe_path: PathBuf = bin_dir.join("tool.exe");
    let cmd_path: PathBuf = bin_dir.join("tool.cmd");
    fs::write(&exe_path, image_bytes).unwrap();

    let mut inv = Inventory::load(&settings).unwrap();
    inv.record("tool.exe", image_bytes);
    inv.save().unwrap();

    // Foreign file occupies destination `tool.cmd`: pre-check MUST refuse BEFORE mutating either file!
    fs::write(&cmd_path, b"@echo off\r\necho foreign tool\r\n").unwrap();
    let err = plan_proxy_conversion(
        &bin_dir,
        &inv,
        "tool",
        LauncherMode::Script,
        true,
        Some(image_bytes),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(err, AppError::Runner(RunnerError::ForeignLauncher { .. })),
        "expected ForeignLauncher, got: {err}"
    );
    assert_eq!(fs::read(&exe_path).unwrap(), image_bytes);
    assert_eq!(
        fs::read(&cmd_path).unwrap(),
        b"@echo off\r\necho foreign tool\r\n"
    );

    // Clear foreign destination and perform `.exe -> .cmd` swap.
    fs::remove_file(&cmd_path).unwrap();
    let plan = plan_proxy_conversion(
        &bin_dir,
        &inv,
        "tool",
        LauncherMode::Script,
        true,
        Some(image_bytes),
        false,
    )
    .unwrap()
    .expect("plan expected");
    assert_eq!(plan.source_file, "tool.exe");
    assert_eq!(plan.dest_file, "tool.cmd");
    assert!(plan.changed);

    apply_proxy_conversion(&settings, &plan, &mut inv, true, Some(image_bytes)).unwrap();
    inv.save().unwrap();
    assert!(!exe_path.exists(), "old .exe must be removed after swap");
    assert!(cmd_path.is_file(), "new .cmd must exist after swap");
    let cmd_text = fs::read_to_string(&cmd_path).unwrap();
    assert!(cmd_text.starts_with("@echo off\r\n@rem vibe-managed-launcher: 1\r\n"));
    let parsed = parse_managed_script(&cmd_text).unwrap().unwrap();
    assert_eq!(parsed.launcher_key.as_deref(), Some("proxy:tool"));

    let inv_raw = fs::read_to_string(inventory_path(&settings)).unwrap();
    assert!(inv_raw.contains("schema = 2"), "{inv_raw}");
    assert!(inv_raw.contains("name = \"tool.cmd\""), "{inv_raw}");
    assert!(inv_raw.contains("command = \"tool\""), "{inv_raw}");

    // Foreign file occupies destination `tool.exe`: reverse swap `.cmd -> .exe` MUST refuse BEFORE mutating!
    fs::write(&exe_path, b"foreign-exe-bytes").unwrap();
    let inv = Inventory::load(&settings).unwrap();
    let err = plan_proxy_conversion(
        &bin_dir,
        &inv,
        "tool",
        LauncherMode::Binary,
        true,
        Some(image_bytes),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(err, AppError::Runner(RunnerError::ForeignLauncher { .. })),
        "expected ForeignLauncher on reverse swap, got: {err}"
    );
    assert_eq!(fs::read(&exe_path).unwrap(), b"foreign-exe-bytes");
    assert!(cmd_path.is_file());

    // Clear foreign destination and complete `.cmd -> .exe` swap.
    fs::remove_file(&exe_path).unwrap();
    let mut inv = Inventory::load(&settings).unwrap();
    let back_plan = plan_proxy_conversion(
        &bin_dir,
        &inv,
        "tool",
        LauncherMode::Binary,
        true,
        Some(image_bytes),
        false,
    )
    .unwrap()
    .expect("reverse plan expected");
    assert_eq!(back_plan.source_file, "tool.cmd");
    assert_eq!(back_plan.dest_file, "tool.exe");
    apply_proxy_conversion(&settings, &back_plan, &mut inv, true, Some(image_bytes)).unwrap();
    inv.save().unwrap();
    assert!(!cmd_path.exists());
    assert_eq!(fs::read(&exe_path).unwrap(), image_bytes);
    let inv_raw_final = fs::read_to_string(inventory_path(&settings)).unwrap();
    assert!(inv_raw_final.contains("schema = 1"), "{inv_raw_final}");
}
