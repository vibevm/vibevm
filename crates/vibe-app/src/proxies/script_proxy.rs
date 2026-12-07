//! Lossless managed script proxies in `<settings>/opt/bin` and safe
//! `binary <-> script` proxy conversion including Windows `.exe <-> .cmd`
//! filename swaps (`PROP-059#proxy`, `PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#proxy");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::manifest::{ARG_PLACEHOLDERS, LauncherDecl, launcher_command};
use vibe_exe_runner_kit::{
    LauncherMode, LauncherScope, RunnerSpec, parse_managed_script, render_posix_script,
    render_windows_cmd, write_executable_atomic,
};

use super::ownership::{Inventory, Ownership, digest, read_bounded};
use crate::alternatives::reserved_commands;
use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::index::{Index, Installation};
use crate::launch::{TemplateVars, app_root, expand_template, resolve};
use crate::resolve::strip_verbatim;
use crate::settings::{SettingsRoot, io};
use crate::storage::Storage;

const PROXY_KEY_PREFIX: &str = "proxy:";
const PROXY_MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Planned conversion of one PATH proxy in `opt/bin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProxyConvertPlan {
    pub(crate) command: String,
    pub(crate) from_mode: LauncherMode,
    pub(crate) to_mode: LauncherMode,
    pub(crate) source_file: String,
    pub(crate) dest_file: String,
    pub(crate) source_path: PathBuf,
    pub(crate) dest_path: PathBuf,
    pub(crate) previous_sha256: String,
    pub(crate) changed: bool,
}

/// Compute the proxy filename for `command` in `mode` on POSIX or Windows.
pub(crate) fn proxy_file_name_for_mode(command: &str, mode: LauncherMode, windows: bool) -> String {
    if !windows {
        return command.to_owned();
    }
    match mode {
        LauncherMode::Binary => format!("{command}.exe"),
        LauncherMode::Script => format!("{command}.cmd"),
    }
}

/// Recover the logical command name from a proxy filename when `record.command`
/// was not explicitly persisted.
pub(crate) fn command_from_proxy_file_name(file_name: &str, windows: bool) -> String {
    if !windows {
        return file_name.to_owned();
    }
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".exe") || lower.ends_with(".cmd") {
        file_name[..file_name.len() - 4].to_owned()
    } else {
        file_name.to_owned()
    }
}

/// Return `true` when `bytes` is a valid lossless managed script proxy carrying
/// `vibe-managed-launcher: 1` and a `proxy:<command>` launcher key.
pub(crate) fn is_recognised_proxy_script(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    matches!(
        parse_managed_script(text),
        Ok(Some(spec)) if spec
            .launcher_key
            .as_deref()
            .is_some_and(|key| key.starts_with(PROXY_KEY_PREFIX))
    )
}

/// Build the lossless [`RunnerSpec`] for a managed script proxy of `command`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy")]
pub(crate) fn build_proxy_runner_spec(settings: &SettingsRoot, command: &str) -> RunnerSpec {
    let mut spec = resolve_direct_command_spec(settings, command).unwrap_or_else(|| {
        let mut fallback = RunnerSpec::new("vibe");
        fallback.args = vec!["app".to_owned(), "launch".to_owned(), command.to_owned()];
        fallback
    });
    spec.launcher_key = Some(format!("{PROXY_KEY_PREFIX}{command}"));
    spec.vibe_home = Some(settings.path().display().to_string());
    spec.scope = LauncherScope::User;
    spec.target_relative = false;
    spec.cwd_relative = false;
    spec.gui = false;
    spec
}

/// Render lossless managed proxy script bytes (POSIX `#!/bin/sh` or Windows `.cmd`).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy")]
pub(crate) fn render_proxy_script(
    settings: &SettingsRoot,
    command: &str,
    windows: bool,
) -> Vec<u8> {
    let spec = build_proxy_runner_spec(settings, command);
    if windows {
        render_windows_cmd(&spec).into_bytes()
    } else {
        render_posix_script(&spec).into_bytes()
    }
}

/// Plan conversion of one proxy `command` inside `dir`, pre-checking BOTH source
/// ownership (`Recorded`/`Recognised`) AND destination (`Absent | Recorded`)
/// before any file is mutated.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_proxy_conversion(
    dir: &Path,
    inventory: &Inventory,
    command: &str,
    to_mode: LauncherMode,
    windows: bool,
    image_bytes: Option<&[u8]>,
    force: bool,
) -> Result<Option<ProxyConvertPlan>, AppError> {
    let (from_mode, source_file) = detect_existing_proxy(dir, inventory, command, windows);
    let source_path = dir.join(&source_file);
    let dest_file = proxy_file_name_for_mode(command, to_mode, windows);
    let dest_path = dir.join(&dest_file);

    let live_bytes = match read_bounded(&source_path, PROXY_MAX_BYTES) {
        Ok(None) => return Ok(None),
        Ok(Some(bytes)) => bytes,
        Err(_) => {
            return Err(RunnerError::ForeignLauncher {
                path: source_path.display().to_string(),
                reason: "proxy path is not a bounded regular file".to_owned(),
            }
            .into());
        }
    };
    let live_sha256 = digest(&live_bytes);

    let source_ownership = inventory.classify(&source_file, &source_path, image_bytes);
    match source_ownership {
        Ownership::Absent => return Ok(None),
        Ownership::Recorded | Ownership::Recognised => {}
        Ownership::Foreign => {
            if let Some(entry) = inventory.entry(&source_file) {
                if !force {
                    return Err(RunnerError::ModifiedLauncher {
                        path: source_path.display().to_string(),
                        expected_sha256: entry.sha256.clone(),
                        actual_sha256: live_sha256,
                    }
                    .into());
                }
            } else {
                return Err(RunnerError::ForeignLauncher {
                    path: source_path.display().to_string(),
                    reason:
                        "file in opt/bin is neither recorded in proxies.toml nor a recognised vibe proxy"
                            .to_owned(),
                }
                .into());
            }
        }
    }

    if dest_file != source_file {
        let dest_ownership = inventory.classify(&dest_file, &dest_path, image_bytes);
        if !matches!(dest_ownership, Ownership::Absent | Ownership::Recorded) {
            return Err(RunnerError::ForeignLauncher {
                path: dest_path.display().to_string(),
                reason: format!(
                    "destination proxy `{dest_file}` is occupied by an unowned or unrecorded file"
                ),
            }
            .into());
        }
    }

    let changed = from_mode != to_mode || (force && source_ownership == Ownership::Foreign);
    Ok(Some(ProxyConvertPlan {
        command: command.to_owned(),
        from_mode,
        to_mode,
        source_file,
        dest_file,
        source_path,
        dest_path,
        previous_sha256: live_sha256,
        changed,
    }))
}

/// Execute a pre-checked [`ProxyConvertPlan`], writing the destination atomically,
/// removing the old filename on Windows extension swaps, and updating `inventory`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy")]
pub(crate) fn apply_proxy_conversion(
    settings: &SettingsRoot,
    plan: &ProxyConvertPlan,
    inventory: &mut Inventory,
    windows: bool,
    image_bytes: Option<&[u8]>,
) -> Result<String, AppError> {
    let new_bytes = match plan.to_mode {
        LauncherMode::Script => render_proxy_script(settings, &plan.command, windows),
        LauncherMode::Binary => image_bytes
            .ok_or_else(|| AppError::ProxyImage {
                path: "vibe-app-proxy".to_owned(),
            })?
            .to_vec(),
    };

    let sha256 =
        write_executable_atomic(&plan.dest_path, &new_bytes).map_err(|err| RunnerError::Emit {
            step: plan.dest_path.display().to_string(),
            reason: err.to_string(),
        })?;

    if plan.dest_path != plan.source_path {
        match fs::remove_file(&plan.source_path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(io("removing previous proxy", &plan.source_path, err).into()),
        }
        inventory.forget(&plan.source_file);
    }

    let recorded_cmd = (plan.to_mode == LauncherMode::Script).then_some(plan.command.as_str());
    inventory.record_entry(&plan.dest_file, recorded_cmd, plan.to_mode, &new_bytes);
    Ok(sha256)
}

fn detect_existing_proxy(
    dir: &Path,
    inventory: &Inventory,
    command: &str,
    windows: bool,
) -> (LauncherMode, String) {
    if let Some(entry) = inventory.entry_for_command(command, windows) {
        return (entry.format, entry.name.clone());
    }
    let script_file = proxy_file_name_for_mode(command, LauncherMode::Script, windows);
    let script_path = dir.join(&script_file);
    if let Ok(Some(bytes)) = read_bounded(&script_path, PROXY_MAX_BYTES)
        && is_recognised_proxy_script(&bytes)
    {
        return (LauncherMode::Script, script_file);
    }
    let binary_file = proxy_file_name_for_mode(command, LauncherMode::Binary, windows);
    (LauncherMode::Binary, binary_file)
}

fn resolve_direct_command_spec(settings: &SettingsRoot, command: &str) -> Option<RunnerSpec> {
    let index = Index::load(settings).ok()?;
    let storage = Storage::load(settings).ok()?;
    let slot = reserved_commands(&index).remove(command)?;
    let installation = active_provider_for_command(&index, &slot, command)?;
    let pub_cmd = installation
        .public_commands
        .iter()
        .find(|item| item.name == command)?;
    let decl = installation
        .launchers
        .iter()
        .find(|launcher| launcher.id == pub_cmd.launcher)?;
    let root = app_root(installation, &storage).ok()?;
    let vars = TemplateVars {
        app_root: root,
        vibe_home: settings.path().to_path_buf(),
        project_root: None,
    };
    build_direct_spec(installation, decl, &vars)
}

fn active_provider_for_command<'a>(
    index: &'a Index,
    slot: &str,
    command: &str,
) -> Option<&'a Installation> {
    if let Some(default_key) = index.default_of(slot)
        && let Some(inst) = index.installations.get(default_key)
        && !inst.lifecycle.hidden
        && inst.public_commands.iter().any(|c| c.name == command)
    {
        return Some(inst);
    }
    index.installations.values().find(|inst| {
        inst.slot == slot
            && !inst.lifecycle.hidden
            && inst.public_commands.iter().any(|c| c.name == command)
    })
}

fn build_direct_spec(
    installation: &Installation,
    decl: &LauncherDecl,
    vars: &TemplateVars,
) -> Option<RunnerSpec> {
    let (target, raw_args, working_directory, env_set) = match resolve(decl, vars) {
        Ok(resolved) => (
            resolved.executable.display().to_string(),
            resolved.args,
            resolved
                .working_directory
                .map(|dir| dir.display().to_string()),
            resolved.env,
        ),
        Err(_) => expand_direct_cross_platform(decl, vars)?,
    };
    let mut spec = RunnerSpec::new(target);
    spec.args = raw_args
        .into_iter()
        .filter(|arg| !ARG_PLACEHOLDERS.contains(&arg.as_str()))
        .collect();
    spec.env_set = env_set;
    spec.path_prepend = expand_path_dirs(installation, vars);
    spec.working_directory = working_directory;
    Some(spec)
}

fn expand_direct_cross_platform(
    decl: &LauncherDecl,
    vars: &TemplateVars,
) -> Option<(
    String,
    Vec<String>,
    Option<String>,
    BTreeMap<String, String>,
)> {
    let root = fs::canonicalize(&vars.app_root)
        .map(strip_verbatim)
        .unwrap_or_else(|_| vars.app_root.clone());
    let vars = TemplateVars {
        app_root: root.clone(),
        vibe_home: vars.vibe_home.clone(),
        project_root: None,
    };
    let target = match launcher_command(&decl.executable) {
        Some(cmd) => cmd.to_owned(),
        None => {
            let expanded = expand_template(&decl.executable, &vars).ok()?;
            let path = PathBuf::from(&expanded);
            let full = if path.is_absolute() {
                path
            } else {
                root.join(path)
            };
            full.display().to_string()
        }
    };
    let args = decl
        .args
        .iter()
        .map(|arg| expand_template(arg, &vars))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let working_directory = match &decl.working_directory {
        Some(template) => {
            let expanded = expand_template(template, &vars).ok()?;
            let path = PathBuf::from(&expanded);
            let full = if path.is_absolute() {
                path
            } else {
                root.join(path)
            };
            Some(full.display().to_string())
        }
        None => None,
    };
    let env_set = decl
        .env
        .iter()
        .map(|(k, v)| Ok((k.clone(), expand_template(v, &vars)?)))
        .collect::<Result<BTreeMap<_, _>, String>>()
        .ok()?;
    Some((target, args, working_directory, env_set))
}

fn expand_path_dirs(installation: &Installation, vars: &TemplateVars) -> Vec<String> {
    let root = fs::canonicalize(&vars.app_root)
        .map(strip_verbatim)
        .unwrap_or_else(|_| vars.app_root.clone());
    let vars = TemplateVars {
        app_root: root.clone(),
        vibe_home: vars.vibe_home.clone(),
        project_root: None,
    };
    let mut out = Vec::new();
    for entry in &installation.path_dirs {
        let Ok(expanded) = expand_template(entry, &vars) else {
            continue;
        };
        let path = PathBuf::from(&expanded);
        let full = if path.is_absolute() {
            path
        } else {
            root.join(path)
        };
        let display = full.display().to_string();
        if !out.contains(&display) {
            out.push(display);
        }
    }
    out
}

#[cfg(test)]
#[path = "script_proxy/tests.rs"]
mod tests;
