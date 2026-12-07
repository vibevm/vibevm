//! Direct `exe-runner` binary and lossless managed script emission for OS
//! menu launchers and system CLI commands (`PROP-059#launcher-runtime`).
//!
//! Emits native `exe-runner` binaries (ELF on Linux, PE with subsystem + `.rsrc`
//! icon cascade on Windows, ad-hoc signed Mach-O + `.icns` on macOS) without
//! invoking shell shims or Windows PowerShell `WScript.Shell`, and supports
//! explicit `LauncherMode::Script` fallback as well as lifecycle target refresh.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use vibe_core::manifest::{ARG_PLACEHOLDERS, LauncherDecl, launcher_command};
use vibe_exe_runner_kit::{
    KitError, LauncherMode, LauncherScope, RunnerSpec, build_runner_binary, embedded_host_stub,
    render_posix_script, render_windows_cmd, resolve_icon, write_executable_atomic,
};

use super::SystemPlatform;
use super::system_paths::{is_permission_error, remove_recorded_path};
use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::index::Installation;
use crate::launch::{TemplateVars, app_root, expand_template, resolve};
use crate::resolve::strip_verbatim;
use crate::runners::receipts::{ExportedRunnerReceipt, RunnersLedger};
use crate::settings::{MutationLock, SettingsRoot};
use crate::storage::Storage;

/// One rendered runner executable/script plus any macOS `.icns` icon bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EmittedArtifact {
    pub(super) bytes: Vec<u8>,
    pub(super) sha256: String,
    pub(super) icns_bytes: Option<Vec<u8>>,
}

/// Inputs for resolving a direct [`RunnerSpec`] from an installation launcher.
pub(super) struct SpecInputs<'a> {
    pub(super) settings: &'a SettingsRoot,
    pub(super) installation: Option<&'a Installation>,
    pub(super) storage: &'a Storage,
    pub(super) launcher_id: &'a str,
    pub(super) launcher_key: &'a str,
    pub(super) unversioned_key: &'a str,
    pub(super) gui: bool,
    pub(super) scope: LauncherScope,
    pub(super) project_root: Option<&'a Path>,
    pub(super) fallback_start: &'a [String],
    pub(super) explicit_icon: Option<&'a Path>,
}

/// Resolve a direct [`RunnerSpec`] pointing straight at the installation's
/// executable with expanded fixed `args`, `env`, `working_directory`, and
/// `path_prepend`. Falls back to `fallback_start` only when direct resolution
/// cannot expand (for example, a launcher requiring `$project_root`).
pub(super) fn resolve_launcher_spec(inputs: &SpecInputs<'_>) -> RunnerSpec {
    let direct = inputs.installation.and_then(|inst| {
        let decl = inst.launchers.iter().find(|l| l.id == inputs.launcher_id)?;
        let root = app_root(inst, inputs.storage).ok()?;
        let vars = TemplateVars {
            app_root: root,
            vibe_home: inputs.settings.path().to_path_buf(),
            project_root: inputs.project_root.map(Path::to_path_buf),
        };
        build_direct_spec(inst, decl, &vars)
    });

    let mut spec = direct.unwrap_or_else(|| {
        fallback_runner_spec(inputs.fallback_start, inputs.unversioned_key, inputs.gui)
    });
    spec.gui = inputs.gui;
    spec.launcher_key = Some(inputs.launcher_key.to_owned());
    spec.vibe_home = Some(inputs.settings.path().display().to_string());
    spec.scope = inputs.scope;
    spec.icon_hint = inputs.explicit_icon.map(|p| p.display().to_string());
    spec.target_relative = false;
    spec.cwd_relative = false;
    spec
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

    let fixed_args = filter_operand_placeholders(raw_args);
    let path_prepend = expand_path_dirs(installation, vars);

    let mut spec = RunnerSpec::new(target);
    spec.args = fixed_args;
    spec.env_set = env_set;
    spec.path_prepend = path_prepend;
    spec.working_directory = working_directory;
    Some(spec)
}

/// Expand launcher templates without host-OS executable-extension checks so
/// cross-platform exports and unit tests resolve `.exe`/`.app` targets cleanly.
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
        project_root: vars.project_root.clone(),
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

fn filter_operand_placeholders(args: Vec<String>) -> Vec<String> {
    args.into_iter()
        .filter(|arg| !ARG_PLACEHOLDERS.contains(&arg.as_str()))
        .collect()
}

fn expand_path_dirs(installation: &Installation, vars: &TemplateVars) -> Vec<String> {
    let root = fs::canonicalize(&vars.app_root)
        .map(strip_verbatim)
        .unwrap_or_else(|_| vars.app_root.clone());
    let vars = TemplateVars {
        app_root: root.clone(),
        vibe_home: vars.vibe_home.clone(),
        project_root: vars.project_root.clone(),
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

fn fallback_runner_spec(start: &[String], unversioned_key: &str, gui: bool) -> RunnerSpec {
    let (target, rest) = match start.split_first() {
        Some((first, rest)) => (first.clone(), rest),
        None => ("vibe".to_owned(), &[][..]),
    };
    let mut args: Vec<String> = rest.to_vec();
    if gui {
        args.push("--json".to_owned());
    }
    args.push(unversioned_key.to_owned());
    let mut spec = RunnerSpec::new(target);
    spec.args = args;
    spec
}

/// Build an in-memory runner binary (`LauncherMode::Binary`) or lossless
/// managed script (`LauncherMode::Script`), running the pure-Rust icon cascade
/// (PE `.rsrc` on Windows, `.icns` on macOS, ad-hoc Mach-O signing on macOS).
pub(super) fn build_runner_artifact(
    spec: &RunnerSpec,
    mode: LauncherMode,
    platform: &SystemPlatform,
    explicit_icon: Option<&Path>,
    ident: &str,
    custom_stub: Option<&[u8]>,
) -> Result<EmittedArtifact, RunnerError> {
    spec.validate().map_err(|err| RunnerError::Emit {
        step: ident.to_owned(),
        reason: err.to_string(),
    })?;
    let explicit = explicit_icon.filter(|path| path.is_file());
    let target_path = Path::new(&spec.target);
    let resolved_icon =
        resolve_icon(explicit, Some(target_path)).map_err(|err| map_kit_error(ident, err))?;

    let icns_bytes = if *platform == SystemPlatform::Macos {
        resolved_icon
            .to_icns_bytes()
            .map_err(|err| map_kit_error(ident, err))?
    } else {
        None
    };

    let bytes = match mode {
        LauncherMode::Binary => {
            let owned_stub;
            let stub: &[u8] = match custom_stub {
                Some(bytes) => bytes,
                None => {
                    owned_stub = embedded_host_stub().map_err(|err| map_kit_error(ident, err))?;
                    &owned_stub
                }
            };
            build_runner_binary(stub, spec, &resolved_icon, ident)
                .map_err(|err| map_kit_error(ident, err))?
        }
        LauncherMode::Script => match platform {
            SystemPlatform::Windows => render_windows_cmd(spec).into_bytes(),
            SystemPlatform::Linux | SystemPlatform::Macos => render_posix_script(spec).into_bytes(),
        },
    };
    let sha256 = hex_sha256(&bytes);
    Ok(EmittedArtifact {
        bytes,
        sha256,
        icns_bytes,
    })
}

/// Atomically write an executable runner binary or script to `dest`, mapping
/// OS permission denials to [`RunnerError::SystemPermissionDenied`].
pub(super) fn emit_executable_bytes(dest: &Path, bytes: &[u8]) -> Result<String, RunnerError> {
    write_executable_atomic(dest, bytes).map_err(|err| match err {
        KitError::Io { source, .. } if is_permission_error(&source) => {
            RunnerError::SystemPermissionDenied {
                path: dest.display().to_string(),
            }
        }
        other => RunnerError::Emit {
            step: dest.display().to_string(),
            reason: other.to_string(),
        },
    })
}

/// Rewrite every occurrence of `old_root` (raw or canonicalized) to `new_root`
/// across `spec`; returns `true` if any field changed.
pub(super) fn rewrite_spec_app_root(
    spec: &mut RunnerSpec,
    old_root: &Path,
    new_root: &Path,
) -> bool {
    let mut old_variants = vec![old_root.display().to_string()];
    if let Ok(canon) = fs::canonicalize(old_root).map(strip_verbatim) {
        let s = canon.display().to_string();
        if !old_variants.contains(&s) {
            old_variants.push(s);
        }
    }
    let new_str = fs::canonicalize(new_root)
        .map(strip_verbatim)
        .unwrap_or_else(|_| new_root.to_path_buf())
        .display()
        .to_string();

    let mut changed = false;
    let mut rewrite = |value: &mut String| {
        for old in &old_variants {
            if value == old {
                *value = new_str.clone();
                changed = true;
                return;
            }
            if let Some(rest) = value.strip_prefix(old)
                && (rest.starts_with('/') || rest.starts_with('\\'))
            {
                *value = format!("{new_str}{rest}");
                changed = true;
                return;
            }
        }
    };

    rewrite(&mut spec.target);
    for arg in &mut spec.args {
        rewrite(arg);
    }
    for val in spec.env_set.values_mut() {
        rewrite(val);
    }
    for dir in &mut spec.path_prepend {
        rewrite(dir);
    }
    if let Some(cwd) = &mut spec.working_directory {
        rewrite(cwd);
    }
    if let Some(icon) = &mut spec.icon_hint {
        rewrite(icon);
    }
    changed
}

/// Re-emit one exported runner receipt's binary and system CLI paths from its
/// updated `spec`, refreshing `receipt.sha256`.
pub(super) fn refresh_receipt_on_disk(
    receipt: &mut ExportedRunnerReceipt,
    platform: &SystemPlatform,
    custom_stub: Option<&[u8]>,
) -> Result<(), RunnerError> {
    let ident = format!("org.vibevm.launcher.{}", super::entries::slug(&receipt.key));
    let explicit_icon = receipt.spec.icon_hint.as_deref().map(Path::new);
    let artifact = build_runner_artifact(
        &receipt.spec,
        receipt.format,
        platform,
        explicit_icon,
        &ident,
        custom_stub,
    )?;
    let dest = Path::new(&receipt.binary_path);
    let sha = emit_executable_bytes(dest, &artifact.bytes)?;
    receipt.sha256 = sha;

    for cli_path_str in &receipt.cli_paths {
        if cli_path_str == &receipt.binary_path {
            continue;
        }
        let mut cli_spec = receipt.spec.clone();
        cli_spec.gui = false;
        let cli_artifact = build_runner_artifact(
            &cli_spec,
            receipt.format,
            platform,
            explicit_icon,
            &ident,
            custom_stub,
        )?;
        emit_executable_bytes(Path::new(cli_path_str), &cli_artifact.bytes)?;
    }
    Ok(())
}

pub(super) fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn map_kit_error(ident: &str, err: KitError) -> RunnerError {
    match err {
        KitError::Io { context, source } if is_permission_error(&source) => {
            RunnerError::SystemPermissionDenied { path: context }
        }
        other => RunnerError::Emit {
            step: ident.to_owned(),
            reason: other.to_string(),
        },
    }
}

/// Update and re-emit exported runner receipts in `runners.toml` across an
/// update or rollback (`catalog/carry.rs`). Caller holds the home lock.
pub(super) fn rekey_exported_receipts(
    settings: &SettingsRoot,
    to: &Installation,
    platform: &SystemPlatform,
    rewrite: &[(String, Option<String>)],
) -> Result<Option<RunnerError>, AppError> {
    if !settings.runners_path().exists() {
        return Ok(None);
    }
    let mut ledger = RunnersLedger::load(settings)?;
    let before_exported = ledger.exported.clone();
    let storage = Storage::load(settings)?;
    let is_windows = *platform == SystemPlatform::Windows;
    let mut first_err: Option<RunnerError> = None;
    let mut kept = Vec::with_capacity(ledger.exported.len());
    for mut receipt in ledger.exported.drain(..) {
        match rewrite.iter().find(|(old, _)| *old == receipt.key) {
            Some((_, Some(new_key))) => {
                let launcher_id = crate::catalog::split_launcher_key(new_key)
                    .map(|(_, id)| id)
                    .unwrap_or("");
                let unv = super::entries::unversioned(new_key);
                let icon_hint = receipt.spec.icon_hint.as_deref().map(PathBuf::from);
                receipt.spec = resolve_launcher_spec(&SpecInputs {
                    settings,
                    installation: Some(to),
                    storage: &storage,
                    launcher_id,
                    launcher_key: new_key,
                    unversioned_key: &unv,
                    gui: receipt.spec.gui,
                    scope: receipt.scope,
                    project_root: None,
                    fallback_start: &[],
                    explicit_icon: icon_hint.as_deref(),
                });
                receipt.key = new_key.clone();
                receipt.installation_key = to.package.key();
                if let Err(err) = refresh_receipt_on_disk(&mut receipt, platform, None)
                    && first_err.is_none()
                {
                    first_err = Some(err);
                }
                kept.push(receipt);
            }
            Some((_, None)) => {
                let mut remove_failed = false;
                if let Err(err) =
                    remove_recorded_path(Path::new(&receipt.binary_path), None, is_windows)
                {
                    remove_failed = true;
                    if first_err.is_none() {
                        first_err = Some(err);
                    }
                }
                for cli in &receipt.cli_paths {
                    if cli != &receipt.binary_path
                        && let Err(err) = remove_recorded_path(Path::new(cli), None, is_windows)
                    {
                        remove_failed = true;
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
                if remove_failed {
                    kept.push(receipt);
                }
            }
            None => kept.push(receipt),
        }
    }
    ledger.exported = kept;
    if ledger.exported != before_exported {
        ledger.save_under_held_lock(settings)?;
    }
    Ok(first_err)
}

/// Re-emit exported runner binaries after `vibe storage move` relocates `key`.
pub(super) fn refresh_exported_for_move(
    settings: &SettingsRoot,
    key: &str,
    old_root: &Path,
    new_root: &Path,
    platform: &SystemPlatform,
    lock: &MutationLock,
) -> Result<Vec<String>, AppError> {
    if !settings.runners_path().exists() {
        return Ok(Vec::new());
    }
    let mut ledger = RunnersLedger::load(settings)?;
    let mut dirty = false;
    let mut notices = Vec::new();
    for receipt in &mut ledger.exported {
        if receipt.installation_key != key {
            continue;
        }
        let mut updated = receipt.clone();
        if !rewrite_spec_app_root(&mut updated.spec, old_root, new_root) {
            continue;
        }
        match refresh_receipt_on_disk(&mut updated, platform, None) {
            Ok(()) => {
                *receipt = updated;
                dirty = true;
            }
            Err(RunnerError::SystemPermissionDenied { path })
                if receipt.scope == LauncherScope::System =>
            {
                notices.push(format!(
                    "system launcher `{path}` requires elevated refresh after moving `{key}`: \
                     run `vibe app launchers --export-system --system` from an elevated shell"
                ));
            }
            Err(err) => return Err(err.into()),
        }
    }
    if dirty {
        ledger.save_locked(settings, lock)?;
    }
    Ok(notices)
}

#[cfg(test)]
#[path = "runner_emit/tests.rs"]
mod tests;
