//! Lossless bidirectional `binary <-> script` conversion across all managed
//! launcher surfaces (in-payload wrappers, exported OS launchers, `<settings>/opt/bin`
//! PATH proxies, and standalone `--path` files) (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specmark::spec;
use vibe_exe_runner_kit::LauncherMode;

use crate::error::AppError;
use crate::error_runners::RunnerError;
use crate::runners::receipts::RunnersLedger;
use crate::runners::standalone::{
    canonical_script_bytes, emit_launcher_bytes, hex_sha256, inspect_bytes, is_windows_script_path,
    read_launcher_bytes, write_launcher_atomic,
};
use crate::settings::{SettingsRoot, io};

#[path = "convert/managed.rs"]
mod managed;

/// Scope of a bidirectional `binary <-> script` conversion
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use std::path::PathBuf;
/// use vibe_app::runners::ConvertTarget;
///
/// let t = ConvertTarget::Path(PathBuf::from("/tmp/demo"));
/// assert!(matches!(t, ConvertTarget::Path(_)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub enum ConvertTarget {
    /// Convert wrappers, exported launchers, and PATH proxies of one installed package.
    Package(String),
    /// Convert every managed launcher across the application home.
    All,
    /// Convert one standalone `exe-runner` binary or managed vibe script on disk.
    Path(PathBuf),
}

/// Options governing one [`convert`] invocation (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::LauncherMode;
/// use vibe_app::runners::{ConvertOptions, ConvertTarget};
///
/// let opts = ConvertOptions {
///     target: ConvertTarget::All,
///     to: LauncherMode::Script,
///     force: false,
///     dry_run: true,
/// };
/// assert!(opts.dry_run && !opts.force);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct ConvertOptions {
    /// Target surface(s) to convert.
    pub target: ConvertTarget,
    /// Desired launcher mode (`Binary` or `Script`).
    pub to: LauncherMode,
    /// Overwrite managed launchers whose live SHA-256 differs from their receipt.
    pub force: bool,
    /// Plan every action and verify safety without writing to disk.
    pub dry_run: bool,
}

/// Managed surface targeted by one [`ConvertAction`] (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::runners::ConvertSurface;
///
/// assert_ne!(ConvertSurface::Proxy, ConvertSurface::Standalone);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub enum ConvertSurface {
    /// In-payload wrapper recorded in `applications/runners.toml` `[[runner]]`.
    Wrapper,
    /// Exported OS launcher or system CLI recorded in `applications/runners.toml` `[[exported]]`.
    Exported,
    /// PATH proxy in `<settings>/opt/bin` recorded in `applications/proxies.toml`.
    Proxy,
    /// Standalone `exe-runner` binary or managed script converted via `ConvertTarget::Path`.
    Standalone,
}

/// One planned or completed conversion action (`PROP-059#launcher-runtime`).
///
/// ```
/// use std::path::PathBuf;
/// use vibe_app::LauncherMode;
/// use vibe_app::runners::{ConvertAction, ConvertSurface};
///
/// let action = ConvertAction {
///     surface: ConvertSurface::Standalone,
///     key: "/tmp/demo".into(),
///     from_path: PathBuf::from("/tmp/demo"),
///     to_path: PathBuf::from("/tmp/demo"),
///     from_mode: LauncherMode::Binary,
///     to_mode: LauncherMode::Script,
///     previous_sha256: "a".repeat(64),
///     new_sha256: None,
///     changed: true,
/// };
/// assert!(action.changed);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct ConvertAction {
    /// Surface kind of this launcher.
    pub surface: ConvertSurface,
    /// Logical key (installation key, exported launcher key, proxy command, or standalone path).
    pub key: String,
    /// Source file path on disk prior to conversion.
    pub from_path: PathBuf,
    /// Destination file path on disk after conversion.
    pub to_path: PathBuf,
    /// Mode before conversion.
    pub from_mode: LauncherMode,
    /// Requested target mode.
    pub to_mode: LauncherMode,
    /// Live SHA-256 digest observed before mutation.
    pub previous_sha256: String,
    /// SHA-256 digest written after mutation (`None` on `dry_run` or unchanged items).
    pub new_sha256: Option<String>,
    /// `true` if the launcher was (or would be) converted.
    pub changed: bool,
}

/// Structured report returned by [`convert`] (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::LauncherMode;
/// use vibe_app::runners::ConvertReport;
///
/// let report = ConvertReport {
///     to: LauncherMode::Script,
///     dry_run: true,
///     actions: Vec::new(),
/// };
/// assert!(report.dry_run && report.actions.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct ConvertReport {
    /// Target format requested.
    pub to: LauncherMode,
    /// Whether the operation ran in dry-run mode without writing to disk.
    pub dry_run: bool,
    /// Planned or executed conversion actions.
    pub actions: Vec<ConvertAction>,
}

/// Convert managed launchers or a standalone launcher file between
/// `LauncherMode::Binary` and `LauncherMode::Script` (`PROP-059#launcher-runtime`).
///
/// Computes live SHA-256 digests before any mutation, refuses modified or foreign
/// launchers unless `force == true` (and always refuses standalone scripts without
/// a valid `vibe-managed-launcher: 1` header), supports zero-write `dry_run`, and
/// atomically updates both executables and receipts (`runners.toml`, `proxies.toml`).
///
/// ```
/// use vibe_app::runners::{ConvertOptions, ConvertTarget, convert};
/// use vibe_app::{LauncherMode, RunnerSpec, SettingsRoot, create_standalone, inspect_path};
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(&dir.path().join("home"));
/// let launcher = dir.path().join("demo");
/// let spec = RunnerSpec::new("/bin/echo");
/// create_standalone(&spec, &launcher, LauncherMode::Binary, None).unwrap();
///
/// let report = convert(&settings, &ConvertOptions {
///     target: ConvertTarget::Path(launcher.clone()),
///     to: LauncherMode::Script,
///     force: false,
///     dry_run: false,
/// }, None).unwrap();
/// assert_eq!(report.actions.len(), 1);
/// assert!(report.actions[0].changed);
/// assert_eq!(inspect_path(&launcher).unwrap().format, LauncherMode::Script);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn convert(
    settings: &SettingsRoot,
    options: &ConvertOptions,
    proxy_image: Option<&Path>,
) -> Result<ConvertReport, AppError> {
    match &options.target {
        ConvertTarget::Path(path) => convert_standalone(settings, path, options),
        ConvertTarget::Package(_) | ConvertTarget::All => {
            managed::convert_managed(settings, options, proxy_image)
        }
    }
}

fn convert_standalone(
    settings: &SettingsRoot,
    path: &Path,
    options: &ConvertOptions,
) -> Result<ConvertReport, AppError> {
    let bytes = read_launcher_bytes(path)?;
    let inspected = inspect_bytes(path, &bytes)?;

    let mut modified = false;
    if inspected.format == LauncherMode::Script {
        let canonical = canonical_script_bytes(&inspected.spec, &bytes);
        if bytes != canonical {
            modified = true;
            if !options.force {
                return Err(RunnerError::ModifiedLauncher {
                    path: path.display().to_string(),
                    expected_sha256: hex_sha256(&canonical),
                    actual_sha256: inspected.sha256,
                }
                .into());
            }
        }
    }

    if let Some(expected) = recorded_receipt_sha(settings, path)
        && expected != inspected.sha256
    {
        modified = true;
        if !options.force {
            return Err(RunnerError::ModifiedLauncher {
                path: path.display().to_string(),
                expected_sha256: expected,
                actual_sha256: inspected.sha256,
            }
            .into());
        }
    }

    let to_path = swap_launcher_path(path, inspected.format, options.to, cfg!(windows));
    if to_path != path {
        preflight_destination(&to_path, options.force)?;
    }

    let changed = inspected.format != options.to || (options.force && modified);
    let mut action = ConvertAction {
        surface: ConvertSurface::Standalone,
        key: path.display().to_string(),
        from_path: path.to_path_buf(),
        to_path: to_path.clone(),
        from_mode: inspected.format,
        to_mode: options.to,
        previous_sha256: inspected.sha256,
        new_sha256: None,
        changed,
    };

    if !changed || options.dry_run {
        return Ok(ConvertReport {
            to: options.to,
            dry_run: options.dry_run,
            actions: vec![action],
        });
    }

    let emitted = emit_launcher_bytes(
        &inspected.spec,
        options.to,
        None,
        &to_path,
        is_windows_script_path(&to_path),
    )?;
    let new_sha = write_launcher_atomic(&to_path, &emitted.bytes)?;
    if to_path != path {
        remove_if_exists(path)?;
    }
    action.new_sha256 = Some(new_sha);

    Ok(ConvertReport {
        to: options.to,
        dry_run: false,
        actions: vec![action],
    })
}

pub(crate) fn swap_launcher_path(
    path: &Path,
    from_mode: LauncherMode,
    to_mode: LauncherMode,
    windows: bool,
) -> PathBuf {
    if !windows || from_mode == to_mode {
        return path.to_path_buf();
    }
    match to_mode {
        LauncherMode::Script => path.with_extension("cmd"),
        LauncherMode::Binary => path.with_extension("exe"),
    }
}

pub(super) fn swap_relative_path(
    path_rel: &str,
    from_mode: LauncherMode,
    to_mode: LauncherMode,
    windows: bool,
) -> String {
    if !windows || from_mode == to_mode {
        return path_rel.to_owned();
    }
    swap_launcher_path(Path::new(path_rel), from_mode, to_mode, windows)
        .to_string_lossy()
        .replace('\\', "/")
}

pub(super) fn preflight_destination(dest: &Path, force: bool) -> Result<(), AppError> {
    if !dest.exists() {
        return Ok(());
    }
    let bytes = read_launcher_bytes(dest)?;
    let inspected = inspect_bytes(dest, &bytes)?;
    if inspected.format == LauncherMode::Script && !force {
        let canonical = canonical_script_bytes(&inspected.spec, &bytes);
        if bytes != canonical {
            return Err(RunnerError::ModifiedLauncher {
                path: dest.display().to_string(),
                expected_sha256: hex_sha256(&canonical),
                actual_sha256: inspected.sha256,
            }
            .into());
        }
    }
    Ok(())
}

fn recorded_receipt_sha(settings: &SettingsRoot, path: &Path) -> Option<String> {
    if !settings.runners_path().exists() {
        return None;
    }
    let ledger = RunnersLedger::load(settings).ok()?;
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    for exported in &ledger.exported {
        let candidate = PathBuf::from(&exported.binary_path);
        let canon = fs::canonicalize(&candidate).unwrap_or(candidate);
        if canon == target {
            return Some(exported.sha256.clone());
        }
    }
    None
}

pub(super) fn remove_if_exists(path: &Path) -> Result<(), AppError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(io("removing previous launcher", path, err).into()),
    }
}

#[cfg(test)]
#[path = "convert/tests.rs"]
mod tests;
