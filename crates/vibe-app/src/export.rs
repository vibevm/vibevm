//! The system projection of the launcher catalog (`PROP-059#launcher-runtime`):
//! `vibe app launchers --export-system` writes direct script-free `exe-runner`
//! launchers (or lossless managed scripts under `LauncherMode::Script`) and OS
//! menu metadata across Linux, Windows, and macOS.
//!
//! `<home>/applications/exported.json` (`vibe-app-exported/1`) records menu
//! paths, while `<home>/applications/runners.toml` records exact exported
//! runner and system CLI receipts (`scope`, `format`, `sha256`, `binary_path`,
//! `cli_paths`, and `spec`) for lifecycle refresh.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_wire::generated::application_exported as wire;
use vibe_wire::generated::application_launchers_all as all_wire;

#[path = "export/entries.rs"]
mod entries;
#[path = "export/plan.rs"]
mod plan;
#[path = "export/runner_emit.rs"]
mod runner_emit;
#[path = "export/system_paths.rs"]
mod system_paths;

use crate::catalog::LauncherCatalog;
use crate::error::{AppError, StateError};
use crate::error_catalog::CatalogError;
use crate::error_runners::RunnerError;
use crate::index::{Index, Installation};
use crate::runners::receipts::RunnersLedger;
use crate::settings::{MutationLock, SettingsRoot, io, write_atomic};
use crate::storage::Storage;

pub use system_paths::{
    ExportOptions, default_linux_system_libexec_dir, default_system_cli_dir,
    default_system_menu_root, preflight_writable_dirs, system_cli_path, user_launchers_dir,
};
pub use wire::{ApplicationExported, SystemPlatform};

use plan::{Body, Planned};
use system_paths::{is_permission_error, remove_recorded_path};

/// The protocol tag of the export answers and of `exported.json`.
pub const EXPORTED_PROTOCOL: &str = "vibe-app-exported/1";

/// Where the platform's entries go and how they start a launcher. The CLI
/// fills it from the environment, so this crate reads none.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct SystemTargets {
    pub platform: SystemPlatform,
    /// Linux: the XDG data home (`~/.local/share`); Windows: the Start
    /// Menu's `Programs` folder; macOS: `~/Applications`.
    pub root: PathBuf,
    /// Fallback command line that starts one launcher through vibe when direct
    /// resolution requires a project root.
    pub start: Vec<String>,
}

impl SystemTargets {
    /// The platform this build runs on.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn host_platform() -> SystemPlatform {
        if cfg!(windows) {
            SystemPlatform::Windows
        } else if cfg!(target_os = "macos") {
            SystemPlatform::Macos
        } else {
            SystemPlatform::Linux
        }
    }
}

/// One `--export-system` call.
#[derive(Debug, Clone, Copy)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct ExportRequest<'a> {
    pub settings: &'a SettingsRoot,
    pub targets: &'a SystemTargets,
    /// Only the launchers of this collection.
    pub collection: Option<&'a str>,
    pub project_root: Option<&'a Path>,
    /// Answer what would be written and removed, changing nothing.
    pub dry_run: bool,
}

fn load_record(settings: &SettingsRoot) -> Option<ApplicationExported> {
    fs::read(settings.exported_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ApplicationExported>(&bytes).ok())
}

fn load(settings: &SettingsRoot) -> Vec<wire::Entry> {
    load_record(settings)
        .map(|record| record.entries)
        .unwrap_or_default()
}

fn save(
    settings: &SettingsRoot,
    platform: SystemPlatform,
    entries: &[wire::Entry],
) -> Result<(), StateError> {
    let path = settings.exported_path();
    if entries.is_empty() {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(io("removing", &path, error)),
            _ => Ok(()),
        };
    }
    let record = document(settings, platform, false, entries.to_vec(), Vec::new());
    let mut bytes = serde_json::to_vec_pretty(&record).map_err(|error| StateError::Io {
        action: "encoding",
        path: path.display().to_string(),
        source: std::io::Error::other(error),
    })?;
    bytes.push(b'\n');
    write_atomic(&path, &bytes)
}

fn document(
    settings: &SettingsRoot,
    platform: SystemPlatform,
    dry_run: bool,
    entries: Vec<wire::Entry>,
    removed: Vec<String>,
) -> ApplicationExported {
    ApplicationExported {
        protocol: EXPORTED_PROTOCOL.into(),
        home: settings.path().display().to_string(),
        platform,
        dry_run,
        entries,
        removed,
    }
}

/// `vibe app launchers --export-system` using default [`ExportOptions`]
/// (`LauncherScope::User`, `LauncherMode::Binary`).
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn export_system(request: &ExportRequest<'_>) -> Result<ApplicationExported, AppError> {
    export_system_with_options(request, &ExportOptions::default())
}

/// `vibe app launchers --export-system` with explicit [`ExportOptions`].
///
/// Preflights write access on every target directory before writing any file or
/// updating `exported.json` / `runners.toml`.
///
/// ```
/// use vibe_app::{
///     ExportOptions, ExportRequest, SettingsRoot, SystemPlatform, SystemTargets,
///     export_system_with_options,
/// };
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(&dir.path().join("home"));
/// let targets = SystemTargets {
///     platform: SystemPlatform::Linux, root: dir.path().join("share"),
///     start: vec!["vibe".into()],
/// };
/// let answer = export_system_with_options(&ExportRequest {
///     settings: &settings, targets: &targets, collection: None, project_root: None, dry_run: true,
/// }, &ExportOptions::default()).unwrap();
/// assert!(answer.dry_run && answer.entries.is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn export_system_with_options(
    request: &ExportRequest<'_>,
    options: &ExportOptions,
) -> Result<ApplicationExported, AppError> {
    let settings = request.settings;
    let lock = if request.dry_run {
        None
    } else {
        Some(settings.lock()?)
    };
    let catalog = LauncherCatalog::load(settings)?;
    if let Some(name) = request.collection
        && catalog.layer().collection(name).is_none()
    {
        return Err(CatalogError::CollectionMissing {
            name: name.to_owned(),
            home: settings.home_name(),
        }
        .into());
    }
    let index = Index::load(settings)?;
    let storage = Storage::load(settings)?;
    let listing =
        crate::launch::listing_all(&index, &storage, &catalog, request.project_root, true);
    let planned = plan::plan(&listing, &index, &storage, request, options)?;
    let entries: Vec<wire::Entry> = planned.entries.iter().map(Planned::entry).collect();
    let written: BTreeSet<String> = entries
        .iter()
        .flat_map(|entry| entry.paths.iter().cloned())
        .chain(
            planned
                .cli_files
                .iter()
                .map(|(path, _)| path.display().to_string()),
        )
        .collect();
    let prior_ledger = RunnersLedger::load(settings)?;
    let mut removed_set: BTreeSet<String> = load(settings)
        .iter()
        .flat_map(|entry| entry.paths.iter().cloned())
        .filter(|path| !written.contains(path))
        .collect();
    for receipt in &prior_ledger.exported {
        if !written.contains(&receipt.binary_path) {
            removed_set.insert(receipt.binary_path.clone());
        }
        for cli in &receipt.cli_paths {
            if !written.contains(cli) {
                removed_set.insert(cli.clone());
            }
        }
    }
    let removed: Vec<String> = removed_set.into_iter().collect();
    let platform = request.targets.platform.clone();
    if request.dry_run {
        return Ok(document(settings, platform, true, entries, removed));
    }

    preflight_writable_dirs(&planned.target_dirs)?;

    let menu_root = system_paths::effective_menu_root(request.targets, options);
    let is_windows = request.targets.platform == SystemPlatform::Windows;
    for entry in &planned.entries {
        write(entry, &menu_root, is_windows)?;
    }
    for (cli_path, bytes) in &planned.cli_files {
        runner_emit::emit_executable_bytes(cli_path, bytes)?;
    }
    let mut first_remove_err: Option<RunnerError> = None;
    for path in &removed {
        if let Err(err) = remove_recorded_path(Path::new(path), Some(&menu_root), is_windows)
            && first_remove_err.is_none()
        {
            first_remove_err = Some(err);
        }
    }
    save(settings, platform.clone(), &entries)?;
    if let Some(lock) = lock.as_ref()
        && (!planned.receipts.is_empty() || settings.runners_path().exists())
    {
        let mut ledger = prior_ledger;
        ledger.replace_exported(planned.receipts);
        ledger.save_locked(settings, lock)?;
    }
    if let Some(err) = first_remove_err {
        return Err(err.into());
    }
    Ok(document(settings, platform, false, entries, removed))
}

/// `vibe app launchers --remove-system`: remove everything the record names
/// and the record itself, surfacing permission errors instead of ignoring them.
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn remove_system(
    settings: &SettingsRoot,
    targets: &SystemTargets,
    dry_run: bool,
) -> Result<ApplicationExported, AppError> {
    remove_system_with_options(settings, targets, &ExportOptions::default(), dry_run)
}

/// `vibe app launchers --remove-system` with explicit [`ExportOptions`].
///
/// ```
/// use vibe_app::{
///     ExportOptions, SettingsRoot, SystemPlatform, SystemTargets, remove_system_with_options,
/// };
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(&dir.path().join("home"));
/// let targets = SystemTargets {
///     platform: SystemPlatform::Linux, root: dir.path().join("share"), start: vec!["vibe".into()],
/// };
/// let ans = remove_system_with_options(&settings, &targets, &ExportOptions::default(), true).unwrap();
/// assert!(ans.dry_run && ans.removed.is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn remove_system_with_options(
    settings: &SettingsRoot,
    targets: &SystemTargets,
    options: &ExportOptions,
    dry_run: bool,
) -> Result<ApplicationExported, AppError> {
    let lock = if dry_run {
        None
    } else {
        Some(settings.lock()?)
    };
    let entries = load(settings);
    let mut ledger = RunnersLedger::load(settings)?;
    let mut removed_set: BTreeSet<String> = entries
        .iter()
        .flat_map(|entry| entry.paths.iter().cloned())
        .collect();
    for receipt in &ledger.exported {
        removed_set.insert(receipt.binary_path.clone());
        for cli in &receipt.cli_paths {
            removed_set.insert(cli.clone());
        }
    }
    let removed: Vec<String> = removed_set.into_iter().collect();
    if dry_run {
        return Ok(document(
            settings,
            targets.platform.clone(),
            true,
            Vec::new(),
            removed,
        ));
    }

    let menu_root = system_paths::effective_menu_root(targets, options);
    let is_windows = targets.platform == SystemPlatform::Windows;
    let mut failed_paths: BTreeSet<String> = BTreeSet::new();
    let mut first_err: Option<RunnerError> = None;
    for path in &removed {
        if let Err(err) = remove_recorded_path(Path::new(path), Some(&menu_root), is_windows) {
            failed_paths.insert(path.clone());
            if first_err.is_none() {
                first_err = Some(err);
            }
        }
    }

    let remaining_entries: Vec<wire::Entry> = entries
        .into_iter()
        .filter_map(|mut entry| {
            entry.paths.retain(|p| failed_paths.contains(p));
            (!entry.paths.is_empty()).then_some(entry)
        })
        .collect();
    save(settings, targets.platform.clone(), &remaining_entries)?;

    if settings.runners_path().exists() || !ledger.exported.is_empty() {
        ledger.exported.retain(|receipt| {
            failed_paths.contains(&receipt.binary_path)
                || receipt.cli_paths.iter().any(|p| failed_paths.contains(p))
        });
        if let Some(lock) = lock.as_ref() {
            ledger.save_locked(settings, lock)?;
        }
    }

    if let Some(err) = first_err {
        return Err(err.into());
    }
    Ok(document(
        settings,
        targets.platform.clone(),
        false,
        Vec::new(),
        removed,
    ))
}

/// Remove exported system entries and runner receipts of an uninstalled
/// installation under `lock`, surfacing permission errors instead of discarding them.
pub(crate) fn forget_installation_locked(
    settings: &SettingsRoot,
    installation: &Installation,
    lock: &MutationLock,
) -> Result<(), AppError> {
    let package = installation.package.key();
    let keys: BTreeSet<String> = installation
        .launchers
        .iter()
        .map(|launcher| crate::catalog::launcher_key(&package, &launcher.id))
        .collect();

    let mut entries = load(settings);
    let before_entries = entries.clone();
    let platform =
        load_record(settings).map_or_else(SystemTargets::host_platform, |record| record.platform);
    let is_windows = platform == SystemPlatform::Windows;
    let mut first_err: Option<RunnerError> = None;

    entries.retain_mut(|entry| {
        if !keys.contains(&entry.key) {
            return true;
        }
        entry.paths.retain(|path| {
            !remove_recording_error(Path::new(path), None, is_windows, &mut first_err)
        });
        !entry.paths.is_empty()
    });
    if entries != before_entries {
        save(settings, platform, &entries)?;
    }

    if settings.runners_path().exists() {
        let mut ledger = RunnersLedger::load(settings)?;
        let before_exported = ledger.exported.clone();
        ledger.exported.retain(|receipt| {
            if receipt.installation_key != package && !keys.contains(&receipt.key) {
                return true;
            }
            let mut keep = !remove_recording_error(
                Path::new(&receipt.binary_path),
                None,
                is_windows,
                &mut first_err,
            );
            for cli in &receipt.cli_paths {
                if cli != &receipt.binary_path
                    && !remove_recording_error(Path::new(cli), None, is_windows, &mut first_err)
                {
                    keep = true;
                }
            }
            keep
        });
        if ledger.exported != before_exported {
            ledger.save_locked(settings, lock)?;
        }
    }

    if let Some(err) = first_err {
        return Err(err.into());
    }
    Ok(())
}

fn remove_recording_error(
    path: &Path,
    menu_root: Option<&Path>,
    is_windows: bool,
    first_err: &mut Option<RunnerError>,
) -> bool {
    match remove_recorded_path(path, menu_root, is_windows) {
        Ok(()) => true,
        Err(err) => {
            if first_err.is_none() {
                *first_err = Some(err);
            }
            false
        }
    }
}

/// Follow launcher keys that changed on `update` or `rollback`, removing
/// vanished launchers and refreshing direct `exe-runner` targets from
/// `runners.toml`. The caller holds the home's mutation lock.
pub(crate) fn rekey_and_refresh(
    settings: &SettingsRoot,
    to: &Installation,
    rewrite: &[(String, Option<String>)],
) -> Result<(), AppError> {
    let mut entries = load(settings);
    let before = entries.clone();
    let platform =
        load_record(settings).map_or_else(SystemTargets::host_platform, |record| record.platform);
    let is_windows = platform == SystemPlatform::Windows;
    let mut first_err: Option<RunnerError> = None;

    entries.retain_mut(
        |entry| match rewrite.iter().find(|(old, _)| *old == entry.key) {
            Some((_, Some(new))) => {
                entry.key = new.clone();
                true
            }
            Some((_, None)) => {
                entry.paths.retain(|path| {
                    !remove_recording_error(Path::new(path), None, is_windows, &mut first_err)
                });
                !entry.paths.is_empty()
            }
            None => true,
        },
    );
    if entries != before {
        save(settings, platform.clone(), &entries)?;
    }

    if let Some(err) = runner_emit::rekey_exported_receipts(settings, to, &platform, rewrite)?
        && first_err.is_none()
    {
        first_err = Some(err);
    }

    if let Some(err) = first_err {
        return Err(err.into());
    }
    Ok(())
}

/// Refresh direct exported `exe-runner` binaries after `vibe storage move`
/// relocates `key` from `old_root` to `new_root`.
pub(crate) fn refresh_for_move_locked(
    settings: &SettingsRoot,
    key: &str,
    old_root: &Path,
    new_root: &Path,
    lock: &MutationLock,
) -> Result<Vec<String>, AppError> {
    let platform =
        load_record(settings).map_or_else(SystemTargets::host_platform, |record| record.platform);
    runner_emit::refresh_exported_for_move(settings, key, old_root, new_root, &platform, lock)
}

fn write(entry: &Planned, menu_root: &Path, is_windows: bool) -> Result<(), AppError> {
    if entry.bundle {
        remove_recorded_path(&entry.record, Some(menu_root), is_windows)?;
    }
    for (path, body) in &entry.files {
        let parent = path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|source| map_write_io("creating", parent, source))?;
        match body {
            Body::Text { text, executable } => {
                write_bytes_checked(path, text.as_bytes())?;
                if *executable {
                    make_executable(path)?;
                }
            }
            Body::Binary { bytes, executable } => {
                if *executable {
                    runner_emit::emit_executable_bytes(path, bytes)?;
                } else {
                    write_bytes_checked(path, bytes)?;
                }
            }
            Body::Copy(source) => {
                fs::copy(source, path).map_err(|error| map_write_io("copying", path, error))?;
            }
        }
    }
    Ok(())
}

fn write_bytes_checked(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    match write_atomic(path, bytes) {
        Ok(()) => Ok(()),
        Err(StateError::Io { source, .. }) if is_permission_error(&source) => {
            Err(RunnerError::SystemPermissionDenied {
                path: path.display().to_string(),
            }
            .into())
        }
        Err(err) => Err(err.into()),
    }
}

fn map_write_io(action: &'static str, path: &Path, source: std::io::Error) -> AppError {
    if is_permission_error(&source) {
        RunnerError::SystemPermissionDenied {
            path: path.display().to_string(),
        }
        .into()
    } else {
        io(action, path, source).into()
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), AppError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|source| map_write_io("marking executable", path, source))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), AppError> {
    Ok(())
}

/// The launcher rows of one listing an export projects.
pub(crate) fn exported_rows<'a>(
    listing: &'a all_wire::ApplicationLaunchersAll,
    collection: Option<&'a str>,
) -> impl Iterator<Item = (&'a all_wire::Installation, &'a all_wire::Launcher)> + 'a {
    listing
        .installations
        .iter()
        .flat_map(|installation| {
            installation
                .launchers
                .iter()
                .map(move |launcher| (installation, launcher))
        })
        .filter(|(_, launcher)| launcher.menu && launcher.hidden_by.is_none())
        .filter(move |(_, launcher)| {
            collection.is_none_or(|name| launcher.collections.iter().any(|held| held == name))
        })
}
