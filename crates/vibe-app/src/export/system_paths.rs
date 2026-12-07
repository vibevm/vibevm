//! System-wide launcher path resolution and fail-closed write preflight
//! (`PROP-059#launcher-runtime`).
//!
//! All host roots are supplied explicitly through [`SystemTargets`] and
//! [`ExportOptions`] so this crate never reads ambient environment variables.
//! System-scope writes never spawn `sudo`, `pkexec`, or UAC; they fail closed
//! with [`RunnerError::SystemPermissionDenied`] before any file is written.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use specmark::spec;
use tempfile::NamedTempFile;
use vibe_exe_runner_kit::{LauncherMode, LauncherScope};

use super::{SystemPlatform, SystemTargets};
use crate::error_runners::RunnerError;
use crate::settings::SettingsRoot;

/// Additive options controlling OS launcher export scope, emission format,
/// and system-wide directory roots (`PROP-059#launcher-runtime`).
///
/// ```
/// use std::path::PathBuf;
/// use vibe_app::{ExportOptions, LauncherMode, LauncherScope};
///
/// let opts = ExportOptions::default()
///     .with_scope(LauncherScope::System)
///     .with_mode(LauncherMode::Binary)
///     .with_system_menu_root(PathBuf::from("/usr/local/share"))
///     .with_system_cli_dir(PathBuf::from("/usr/local/bin"));
/// assert_eq!(opts.scope, LauncherScope::System);
/// assert_eq!(opts.mode, LauncherMode::Binary);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct ExportOptions {
    /// User or machine-wide installation scope (default: [`LauncherScope::User`]).
    pub scope: LauncherScope,
    /// Native `exe-runner` binary or managed script (default: [`LauncherMode::Binary`]).
    pub mode: LauncherMode,
    /// System-wide OS menu root when `scope == LauncherScope::System`
    /// (Linux `/usr/local/share`, macOS `/Applications`, Windows `%ProgramData%\...\Programs`).
    pub system_menu_root: Option<PathBuf>,
    /// System-wide CLI bin directory when `scope == LauncherScope::System`
    /// (Linux/macOS `/usr/local/bin`, Windows `%ProgramData%\vibevm\bin`).
    pub system_cli_dir: Option<PathBuf>,
    /// Optional Linux system-wide `libexec` directory for `exe-runner` binaries
    /// (defaults to `/usr/local/libexec/vibevm` or `<system_menu_root>/../libexec/vibevm`).
    pub system_libexec_dir: Option<PathBuf>,
    /// Optional custom `exe-runner` stub bytes overriding the embedded host stub.
    pub runner_stub: Option<Vec<u8>>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            scope: LauncherScope::User,
            mode: LauncherMode::Binary,
            system_menu_root: None,
            system_cli_dir: None,
            system_libexec_dir: None,
            runner_stub: None,
        }
    }
}

impl ExportOptions {
    /// Set the export scope (`User` or `System`).
    ///
    /// ```
    /// use vibe_app::{ExportOptions, LauncherScope};
    ///
    /// let opts = ExportOptions::default().with_scope(LauncherScope::System);
    /// assert_eq!(opts.scope, LauncherScope::System);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn with_scope(mut self, scope: LauncherScope) -> Self {
        self.scope = scope;
        self
    }

    /// Set the launcher emission mode (`Binary` or `Script`).
    ///
    /// ```
    /// use vibe_app::{ExportOptions, LauncherMode};
    ///
    /// let opts = ExportOptions::default().with_mode(LauncherMode::Script);
    /// assert_eq!(opts.mode, LauncherMode::Script);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn with_mode(mut self, mode: LauncherMode) -> Self {
        self.mode = mode;
        self
    }

    /// Set the system-wide OS menu root directory.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_app::ExportOptions;
    ///
    /// let opts = ExportOptions::default().with_system_menu_root("/Applications");
    /// assert_eq!(opts.system_menu_root, Some(PathBuf::from("/Applications")));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn with_system_menu_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.system_menu_root = Some(root.into());
        self
    }

    /// Set the system-wide CLI command directory.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_app::ExportOptions;
    ///
    /// let opts = ExportOptions::default().with_system_cli_dir("/usr/local/bin");
    /// assert_eq!(opts.system_cli_dir, Some(PathBuf::from("/usr/local/bin")));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn with_system_cli_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.system_cli_dir = Some(dir.into());
        self
    }

    /// Set the Linux system-wide `libexec` directory for direct `exe-runner` binaries.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_app::ExportOptions;
    ///
    /// let opts = ExportOptions::default().with_system_libexec_dir("/usr/local/libexec/vibevm");
    /// assert_eq!(opts.system_libexec_dir, Some(PathBuf::from("/usr/local/libexec/vibevm")));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn with_system_libexec_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.system_libexec_dir = Some(dir.into());
        self
    }

    /// Supply explicit `exe-runner` stub bytes instead of the embedded host stub.
    ///
    /// ```
    /// use vibe_app::ExportOptions;
    ///
    /// let opts = ExportOptions::default().with_runner_stub(vec![1, 2, 3]);
    /// assert_eq!(opts.runner_stub.as_deref(), Some(&[1, 2, 3][..]));
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
    pub fn with_runner_stub(mut self, stub: Vec<u8>) -> Self {
        self.runner_stub = Some(stub);
        self
    }
}

/// Default system-wide menu root for `platform`, using caller-supplied
/// `program_data` (`%ProgramData%`) on Windows (`PROP-059#launcher-runtime`).
///
/// ```
/// use std::path::{Path, PathBuf};
/// use vibe_app::{SystemPlatform, default_system_menu_root};
///
/// assert_eq!(
///     default_system_menu_root(&SystemPlatform::Linux, None),
///     Some(PathBuf::from("/usr/local/share"))
/// );
/// assert_eq!(
///     default_system_menu_root(&SystemPlatform::Macos, None),
///     Some(PathBuf::from("/Applications"))
/// );
/// assert_eq!(
///     default_system_menu_root(&SystemPlatform::Windows, Some(Path::new("C:/ProgramData"))),
///     Some(PathBuf::from("C:/ProgramData/Microsoft/Windows/Start Menu/Programs"))
/// );
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn default_system_menu_root(
    platform: &SystemPlatform,
    program_data: Option<&Path>,
) -> Option<PathBuf> {
    match platform {
        SystemPlatform::Linux => Some(PathBuf::from("/usr/local/share")),
        SystemPlatform::Macos => Some(PathBuf::from("/Applications")),
        SystemPlatform::Windows => program_data.map(|pd| {
            pd.join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
        }),
    }
}

/// Default system-wide CLI bin directory for `platform`, using caller-supplied
/// `program_data` (`%ProgramData%`) on Windows (`PROP-059#launcher-runtime`).
///
/// ```
/// use std::path::{Path, PathBuf};
/// use vibe_app::{SystemPlatform, default_system_cli_dir};
///
/// assert_eq!(
///     default_system_cli_dir(&SystemPlatform::Linux, None),
///     Some(PathBuf::from("/usr/local/bin"))
/// );
/// assert_eq!(
///     default_system_cli_dir(&SystemPlatform::Macos, None),
///     Some(PathBuf::from("/usr/local/bin"))
/// );
/// assert_eq!(
///     default_system_cli_dir(&SystemPlatform::Windows, Some(Path::new("C:/ProgramData"))),
///     Some(PathBuf::from("C:/ProgramData/vibevm/bin"))
/// );
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn default_system_cli_dir(
    platform: &SystemPlatform,
    program_data: Option<&Path>,
) -> Option<PathBuf> {
    match platform {
        SystemPlatform::Linux | SystemPlatform::Macos => Some(PathBuf::from("/usr/local/bin")),
        SystemPlatform::Windows => program_data.map(|pd| pd.join("vibevm").join("bin")),
    }
}

/// Derive the Linux system-wide `libexec/vibevm` directory from `menu_root`
/// (`/usr/local/share` -> `/usr/local/libexec/vibevm`).
///
/// ```
/// use std::path::{Path, PathBuf};
/// use vibe_app::default_linux_system_libexec_dir;
///
/// assert_eq!(
///     default_linux_system_libexec_dir(Path::new("/usr/local/share")),
///     PathBuf::from("/usr/local/libexec/vibevm")
/// );
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn default_linux_system_libexec_dir(menu_root: &Path) -> PathBuf {
    if menu_root.file_name() == Some(OsStr::new("share"))
        && let Some(parent) = menu_root.parent()
    {
        return parent.join("libexec").join("vibevm");
    }
    menu_root.join("libexec").join("vibevm")
}

/// User-scope Linux `exe-runner` directory under `<home>/applications/launchers`.
///
/// ```
/// use vibe_app::{SettingsRoot, user_launchers_dir};
///
/// let dir = tempfile::tempdir().unwrap();
/// let settings = SettingsRoot::new(dir.path());
/// assert_eq!(user_launchers_dir(&settings), dir.path().join("applications/launchers"));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn user_launchers_dir(settings: &SettingsRoot) -> PathBuf {
    settings.applications_dir().join("launchers")
}

/// Compute the full path of one system-wide CLI launcher command.
///
/// ```
/// use std::path::{Path, PathBuf};
/// use vibe_app::{LauncherMode, SystemPlatform, system_cli_path};
///
/// assert_eq!(
///     system_cli_path(&SystemPlatform::Linux, Path::new("/usr/local/bin"), "demo", LauncherMode::Binary),
///     PathBuf::from("/usr/local/bin/demo")
/// );
/// assert_eq!(
///     system_cli_path(&SystemPlatform::Windows, Path::new("C:/ProgramData/vibevm/bin"), "demo", LauncherMode::Binary),
///     PathBuf::from("C:/ProgramData/vibevm/bin/demo.exe")
/// );
/// assert_eq!(
///     system_cli_path(&SystemPlatform::Windows, Path::new("C:/ProgramData/vibevm/bin"), "demo", LauncherMode::Script),
///     PathBuf::from("C:/ProgramData/vibevm/bin/demo.cmd")
/// );
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn system_cli_path(
    platform: &SystemPlatform,
    cli_dir: &Path,
    command: &str,
    mode: LauncherMode,
) -> PathBuf {
    match platform {
        SystemPlatform::Windows => match mode {
            LauncherMode::Binary => cli_dir.join(format!("{command}.exe")),
            LauncherMode::Script => cli_dir.join(format!("{command}.cmd")),
        },
        SystemPlatform::Linux | SystemPlatform::Macos => cli_dir.join(command),
    }
}

/// Resolve the effective OS menu root for this export call.
pub(super) fn effective_menu_root(targets: &SystemTargets, options: &ExportOptions) -> PathBuf {
    match options.scope {
        LauncherScope::User => targets.root.clone(),
        LauncherScope::System => options
            .system_menu_root
            .clone()
            .unwrap_or_else(|| targets.root.clone()),
    }
}

/// Resolve the Linux `exe-runner` directory for this export call.
pub(super) fn effective_linux_runner_dir(
    settings: &SettingsRoot,
    targets: &SystemTargets,
    options: &ExportOptions,
) -> PathBuf {
    match options.scope {
        LauncherScope::User => user_launchers_dir(settings),
        LauncherScope::System => options.system_libexec_dir.clone().unwrap_or_else(|| {
            default_linux_system_libexec_dir(&effective_menu_root(targets, options))
        }),
    }
}

/// Resolve the effective system-wide CLI directory, if system scope is active.
pub(super) fn effective_cli_dir(options: &ExportOptions) -> Option<PathBuf> {
    match options.scope {
        LauncherScope::User => None,
        LauncherScope::System => options.system_cli_dir.clone(),
    }
}

/// Fail-closed write preflight over every target directory before any file is
/// created or modified (`PROP-059#launcher-runtime`).
///
/// Probes each directory (or its nearest existing ancestor when it does not yet
/// exist) without creating directories or invoking privilege escalation.
///
/// ```
/// use vibe_app::preflight_writable_dirs;
///
/// let dir = tempfile::tempdir().unwrap();
/// preflight_writable_dirs(&[dir.path().join("nested/applications")]).unwrap();
/// assert!(!dir.path().join("nested").exists(), "preflight never creates directories");
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn preflight_writable_dirs(dirs: &[PathBuf]) -> Result<(), RunnerError> {
    let unique: BTreeSet<&Path> = dirs.iter().map(PathBuf::as_path).collect();
    for dir in unique {
        probe_dir_writable(dir)?;
    }
    Ok(())
}

fn probe_dir_writable(target: &Path) -> Result<(), RunnerError> {
    let existing = target
        .ancestors()
        .find(|ancestor| ancestor.exists())
        .ok_or_else(|| RunnerError::SystemPermissionDenied {
            path: target.display().to_string(),
        })?;
    let meta = fs::metadata(existing).map_err(|err| map_probe_error(target, err))?;
    if !meta.is_dir() {
        return Err(RunnerError::Emit {
            step: "export-preflight".into(),
            reason: format!(
                "expected directory at `{}` while preparing `{}`",
                existing.display(),
                target.display()
            ),
        });
    }
    #[cfg(unix)]
    if meta.permissions().readonly() {
        return Err(RunnerError::SystemPermissionDenied {
            path: target.display().to_string(),
        });
    }
    match NamedTempFile::new_in(existing) {
        Ok(probe) => {
            drop(probe);
            Ok(())
        }
        Err(err) => Err(map_probe_error(target, err)),
    }
}

fn map_probe_error(target: &Path, err: std::io::Error) -> RunnerError {
    if is_permission_error(&err) {
        RunnerError::SystemPermissionDenied {
            path: target.display().to_string(),
        }
    } else {
        RunnerError::Emit {
            step: "export-preflight".into(),
            reason: format!("cannot write to `{}`: {err}", target.display()),
        }
    }
}

pub(super) fn collect_target_dirs<'a>(
    settings: &SettingsRoot,
    targets: &SystemTargets,
    options: &ExportOptions,
    file_paths: impl Iterator<Item = &'a Path>,
) -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    let menu_root = effective_menu_root(targets, options);
    dirs.insert(menu_root.clone());
    if targets.platform == SystemPlatform::Linux {
        dirs.insert(menu_root.join("applications"));
        dirs.insert(effective_linux_runner_dir(settings, targets, options));
    }
    if let Some(cli_dir) = effective_cli_dir(options) {
        dirs.insert(cli_dir);
    }
    for path in file_paths {
        if let Some(parent) = path.parent() {
            dirs.insert(parent.to_path_buf());
        }
    }
    dirs.into_iter().collect()
}

pub(super) fn is_permission_error(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    )
}

/// Remove one recorded path when it is still vibe's, propagating OS permission
/// errors instead of silently ignoring them.
pub(super) fn remove_recorded_path(
    path: &Path,
    menu_root: Option<&Path>,
    is_windows: bool,
) -> Result<(), RunnerError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) if is_permission_error(&err) => {
            return Err(RunnerError::SystemPermissionDenied {
                path: path.display().to_string(),
            });
        }
        Err(err) => {
            return Err(RunnerError::SystemRemovalFailed {
                path: path.display().to_string(),
                reason: err.to_string(),
            });
        }
    };
    let is_dir = meta.is_dir();
    let ours = if is_dir {
        if !path.extension().is_some_and(|ext| ext == "app") {
            false
        } else {
            match fs::read_to_string(path.join("Contents/Info.plist")) {
                Ok(plist) => plist.contains("<key>VibeKey</key>"),
                Err(err) if is_permission_error(&err) => {
                    return Err(RunnerError::SystemPermissionDenied {
                        path: path.display().to_string(),
                    });
                }
                Err(_) => false,
            }
        }
    } else if path.extension().is_some_and(|ext| ext == "desktop") {
        match fs::read_to_string(path) {
            Ok(text) => text.contains("\nX-Vibe-Key="),
            Err(err) if is_permission_error(&err) => {
                return Err(RunnerError::SystemPermissionDenied {
                    path: path.display().to_string(),
                });
            }
            Err(_) => false,
        }
    } else {
        true
    };
    if !ours {
        return Ok(());
    }
    let outcome = if is_dir {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(err) = outcome {
        if err.kind() == ErrorKind::NotFound {
            return Ok(());
        }
        if is_permission_error(&err) {
            return Err(RunnerError::SystemPermissionDenied {
                path: path.display().to_string(),
            });
        }
        return Err(RunnerError::SystemRemovalFailed {
            path: path.display().to_string(),
            reason: err.to_string(),
        });
    }
    if is_windows
        && let Some(root) = menu_root
        && let Some(parent) = path.parent()
        && parent != root
        && parent.starts_with(root)
    {
        // Expected to fail while the folder holds other shortcuts.
        let _ = fs::remove_dir(parent);
    }
    Ok(())
}

#[cfg(test)]
#[path = "system_paths/tests.rs"]
mod tests;
