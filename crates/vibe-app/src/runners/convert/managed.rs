//! Managed home (`ConvertTarget::Package` / `ConvertTarget::All`) bidirectional
//! conversion across in-payload wrappers, exported OS launchers, and PATH proxies
//! (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use vibe_core::manifest::is_command_name;
use vibe_exe_runner_kit::LauncherMode;

use super::{
    ConvertAction, ConvertOptions, ConvertReport, ConvertSurface, ConvertTarget,
    preflight_destination, remove_if_exists, swap_launcher_path, swap_relative_path,
};
use crate::alternatives::reserved_names;
use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::index::Index;
use crate::launch::app_root;
use crate::operations::installed;
use crate::proxies::ownership::Inventory;
use crate::proxies::script_proxy::{
    ProxyConvertPlan, apply_proxy_conversion, plan_proxy_conversion,
};
use crate::runners::receipts::RunnersLedger;
use crate::runners::standalone::{
    emit_launcher_bytes, hex_sha256, is_windows_script_path, read_launcher_bytes,
    write_launcher_atomic,
};
use crate::settings::{SettingsRoot, io};
use crate::storage::Storage;

struct PlannedWrapper {
    index: usize,
    from_path: PathBuf,
    to_path: PathBuf,
    to_path_rel: String,
    action_idx: usize,
}

struct PlannedExported {
    index: usize,
    from_path: PathBuf,
    to_path: PathBuf,
    cli_swaps: Vec<(PathBuf, PathBuf)>,
    action_idx: usize,
}

struct PlannedProxy {
    plan: ProxyConvertPlan,
    action_idx: usize,
}

pub(super) fn convert_managed(
    settings: &SettingsRoot,
    options: &ConvertOptions,
    proxy_image: Option<&Path>,
) -> Result<ConvertReport, AppError> {
    let lock = if options.dry_run {
        None
    } else {
        Some(settings.lock()?)
    };

    let index = Index::load(settings)?;
    let storage = Storage::load(settings)?;
    let mut ledger = RunnersLedger::load(settings)?;
    let mut inventory = Inventory::load(settings)?;
    let windows = cfg!(windows);

    let (selected_keys, selected_commands) = select_targets(
        settings,
        &index,
        &ledger,
        &inventory,
        &options.target,
        windows,
    )?;

    let image_bytes = match proxy_image {
        Some(path) if path.is_file() => {
            Some(fs::read(path).map_err(|source| io("reading proxy image", path, source))?)
        }
        _ => None,
    };

    let mut actions = Vec::new();
    let mut planned_wrappers = Vec::new();
    let mut planned_exported = Vec::new();
    let mut planned_proxies = Vec::new();

    // Phase 1a: Pre-flight in-payload wrappers (`runners.toml` [[runner]]).
    for (idx, receipt) in ledger.runners.iter().enumerate() {
        if !selected_keys.contains(&receipt.key) {
            continue;
        }
        let Some(inst) = index.installations.get(&receipt.key) else {
            continue;
        };
        let root = app_root(inst, &storage).map_err(|reason| RunnerError::Emit {
            step: receipt.key.clone(),
            reason,
        })?;
        let from_path = root.join(&receipt.path_rel);
        let bytes = read_launcher_bytes(&from_path)?;
        let live_sha = hex_sha256(&bytes);
        let modified = live_sha != receipt.sha256;
        if modified && !options.force {
            return Err(RunnerError::ModifiedLauncher {
                path: from_path.display().to_string(),
                expected_sha256: receipt.sha256.clone(),
                actual_sha256: live_sha,
            }
            .into());
        }
        let to_path_rel = swap_relative_path(&receipt.path_rel, receipt.mode, options.to, windows);
        let to_path = root.join(&to_path_rel);
        if to_path != from_path {
            preflight_destination(&to_path, options.force)?;
        }
        let changed = receipt.mode != options.to || (options.force && modified);
        let action_idx = actions.len();
        actions.push(ConvertAction {
            surface: ConvertSurface::Wrapper,
            key: format!("{}#{}", receipt.key, receipt.step_id),
            from_path: from_path.clone(),
            to_path: to_path.clone(),
            from_mode: receipt.mode,
            to_mode: options.to,
            previous_sha256: live_sha,
            new_sha256: None,
            changed,
        });
        if changed {
            planned_wrappers.push(PlannedWrapper {
                index: idx,
                from_path,
                to_path,
                to_path_rel,
                action_idx,
            });
        }
    }

    // Phase 1b: Pre-flight exported OS launchers & system CLIs (`runners.toml` [[exported]]).
    for (idx, receipt) in ledger.exported.iter().enumerate() {
        if !selected_keys.contains(&receipt.installation_key) {
            continue;
        }
        let from_path = PathBuf::from(&receipt.binary_path);
        let bytes = read_launcher_bytes(&from_path)?;
        let live_sha = hex_sha256(&bytes);
        let modified = live_sha != receipt.sha256;
        if modified && !options.force {
            return Err(RunnerError::ModifiedLauncher {
                path: from_path.display().to_string(),
                expected_sha256: receipt.sha256.clone(),
                actual_sha256: live_sha,
            }
            .into());
        }
        let to_path = swap_launcher_path(&from_path, receipt.format, options.to, windows);
        if to_path != from_path {
            preflight_destination(&to_path, options.force)?;
        }
        let mut cli_swaps = Vec::new();
        for cli in &receipt.cli_paths {
            let cli_from = PathBuf::from(cli);
            let cli_to = swap_launcher_path(&cli_from, receipt.format, options.to, windows);
            if cli_to != cli_from {
                preflight_destination(&cli_to, options.force)?;
            }
            cli_swaps.push((cli_from, cli_to));
        }
        let changed = receipt.format != options.to || (options.force && modified);
        let action_idx = actions.len();
        actions.push(ConvertAction {
            surface: ConvertSurface::Exported,
            key: receipt.key.clone(),
            from_path: from_path.clone(),
            to_path: to_path.clone(),
            from_mode: receipt.format,
            to_mode: options.to,
            previous_sha256: live_sha,
            new_sha256: None,
            changed,
        });
        if changed {
            planned_exported.push(PlannedExported {
                index: idx,
                from_path,
                to_path,
                cli_swaps,
                action_idx,
            });
        }
    }

    // Phase 1c: Pre-flight PATH proxies (`<settings>/opt/bin` + `proxies.toml`).
    let proxy_dir = settings.proxy_dir();
    for cmd in &selected_commands {
        let Some(plan) = plan_proxy_conversion(
            &proxy_dir,
            &inventory,
            cmd,
            options.to,
            windows,
            image_bytes.as_deref(),
            options.force,
        )?
        else {
            continue;
        };
        if plan.changed && plan.to_mode == LauncherMode::Binary && image_bytes.is_none() {
            return Err(AppError::ProxyImage {
                path: proxy_image
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "vibe-app-proxy".to_owned()),
            });
        }
        let action_idx = actions.len();
        actions.push(ConvertAction {
            surface: ConvertSurface::Proxy,
            key: plan.command.clone(),
            from_path: plan.source_path.clone(),
            to_path: plan.dest_path.clone(),
            from_mode: plan.from_mode,
            to_mode: plan.to_mode,
            previous_sha256: plan.previous_sha256.clone(),
            new_sha256: None,
            changed: plan.changed,
        });
        if plan.changed {
            planned_proxies.push(PlannedProxy { plan, action_idx });
        }
    }

    if options.dry_run {
        return Ok(ConvertReport {
            to: options.to,
            dry_run: true,
            actions,
        });
    }

    // Phase 2: Execute mutations and persist updated receipts.
    let mut ledger_dirty = false;
    for item in planned_wrappers {
        let receipt = &mut ledger.runners[item.index];
        let emitted = emit_launcher_bytes(
            &receipt.spec,
            options.to,
            None,
            &item.to_path,
            is_windows_script_path(&item.to_path),
        )?;
        let new_sha = write_launcher_atomic(&item.to_path, &emitted.bytes)?;
        if item.to_path != item.from_path {
            remove_if_exists(&item.from_path)?;
        }
        receipt.mode = options.to;
        receipt.path_rel = item.to_path_rel;
        receipt.sha256 = new_sha.clone();
        actions[item.action_idx].new_sha256 = Some(new_sha);
        ledger_dirty = true;
    }

    for item in planned_exported {
        let receipt = &mut ledger.exported[item.index];
        let emitted = emit_launcher_bytes(
            &receipt.spec,
            options.to,
            None,
            &item.to_path,
            is_windows_script_path(&item.to_path),
        )?;
        let new_sha = write_launcher_atomic(&item.to_path, &emitted.bytes)?;
        if item.to_path != item.from_path {
            remove_if_exists(&item.from_path)?;
        }
        let mut next_cli_paths = Vec::with_capacity(item.cli_swaps.len());
        for (cli_from, cli_to) in item.cli_swaps {
            if cli_from != item.from_path {
                let mut cli_spec = receipt.spec.clone();
                cli_spec.gui = false;
                let cli_emitted = emit_launcher_bytes(
                    &cli_spec,
                    options.to,
                    None,
                    &cli_to,
                    is_windows_script_path(&cli_to),
                )?;
                write_launcher_atomic(&cli_to, &cli_emitted.bytes)?;
                if cli_to != cli_from {
                    remove_if_exists(&cli_from)?;
                }
            }
            next_cli_paths.push(cli_to.display().to_string());
        }
        receipt.format = options.to;
        receipt.binary_path = item.to_path.display().to_string();
        receipt.cli_paths = next_cli_paths;
        receipt.sha256 = new_sha.clone();
        actions[item.action_idx].new_sha256 = Some(new_sha);
        ledger_dirty = true;
    }

    let mut inventory_dirty = false;
    for item in planned_proxies {
        let new_sha = apply_proxy_conversion(
            settings,
            &item.plan,
            &mut inventory,
            windows,
            image_bytes.as_deref(),
        )?;
        actions[item.action_idx].new_sha256 = Some(new_sha);
        inventory_dirty = true;
    }

    if ledger_dirty && let Some(held) = &lock {
        ledger.save_locked(settings, held)?;
    }
    if inventory_dirty {
        inventory.save()?;
    }

    Ok(ConvertReport {
        to: options.to,
        dry_run: false,
        actions,
    })
}

fn select_targets(
    settings: &SettingsRoot,
    index: &Index,
    ledger: &RunnersLedger,
    inventory: &Inventory,
    target: &ConvertTarget,
    windows: bool,
) -> Result<(BTreeSet<String>, BTreeSet<String>), AppError> {
    match target {
        ConvertTarget::Package(spelling) => {
            let (key, record) = installed(settings, index, spelling)?;
            let keys = BTreeSet::from([key.to_owned()]);
            let cmds = record
                .public_commands
                .iter()
                .map(|c| c.name.clone())
                .filter(|name| is_command_name(name) && name != "vibe")
                .collect();
            Ok((keys, cmds))
        }
        ConvertTarget::All => {
            let mut keys: BTreeSet<String> = index.installations.keys().cloned().collect();
            for r in &ledger.runners {
                keys.insert(r.key.clone());
            }
            for e in &ledger.exported {
                keys.insert(e.installation_key.clone());
            }
            let mut cmds: BTreeSet<String> = reserved_names(index)
                .into_iter()
                .filter(|name| is_command_name(name) && name != "vibe")
                .collect();
            for name in inventory.recorded_commands(windows) {
                if is_command_name(&name) && name != "vibe" {
                    cmds.insert(name);
                }
            }
            Ok((keys, cmds))
        }
        ConvertTarget::Path(_) => Ok((BTreeSet::new(), BTreeSet::new())),
    }
}
