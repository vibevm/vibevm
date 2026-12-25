//! Read-only discovery; no ambient search paths.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-catalog");
mod cache;
mod known_tui;
mod metadata;
mod windows;
use crate::{Index, LauncherCatalog, LauncherKey, Storage};
pub use cache::{SystemCatalogCache, SystemCatalogSnapshot};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use vibe_wire::generated::application_launchers_all as wire;

/// Inputs in search order. Supply App Paths executable directories in `path_dirs`.
/// ```
/// assert!(vibe_app::SystemScanEnv::default().scan().is_empty());
/// ```
#[derive(Clone, Debug, Default)]
pub struct SystemScanEnv {
    pub path_dirs: Vec<PathBuf>,
    pub xdg_application_dirs: Vec<PathBuf>,
    pub macos_app_dirs: Vec<PathBuf>,
    pub windows_start_menu_dirs: Vec<PathBuf>,
    pub vibe_managed_exes: BTreeSet<PathBuf>,
    pub pathext: Vec<String>,
}
/// Provenance independent of installed launcher declarations.
/// ```
/// let origin = vibe_app::SystemOrigin::PathCommand;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemOrigin {
    DesktopEntry,
    MacApp,
    WindowsShortcut,
    PathCommand,
}

/// A read-only system launch point.
/// ```
/// let entries: Vec<vibe_app::SystemLauncher> = vibe_app::SystemScanEnv::default().scan();
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemLauncher {
    pub key: String,
    pub slug: String,
    pub name: String,
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub origin: SystemOrigin,
    pub terminal: bool,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub description: Option<String>,
}
impl SystemLauncher {
    fn new(origin: SystemOrigin, id: &str, name: &str, executable: PathBuf) -> Self {
        let tag = match origin {
            SystemOrigin::DesktopEntry => "desktop",
            SystemOrigin::MacApp => "mac",
            SystemOrigin::WindowsShortcut => "windows",
            SystemOrigin::PathCommand => "path",
        };
        let slug: String = id
            .chars()
            .map(|c| {
                if c.is_whitespace() || c.is_control() || matches!(c, ':' | '#' | '/' | '\\') {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let key = LauncherKey::System {
            origin: tag.into(),
            slug: slug.clone(),
        }
        .as_key();
        Self {
            key,
            slug,
            name: name.into(),
            executable,
            origin,
            args: vec![],
            working_directory: None,
            terminal: false,
            categories: vec![],
            keywords: vec![],
            description: None,
        }
    }
}
fn files(root: &Path, recursive: bool) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_owned()];
    let mut result = vec![];
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir).into_iter().flatten().flatten() {
            if recursive && item.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(item.path())
            } else {
                result.push(item.path())
            }
        }
    }
    result.sort();
    result
}
fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}
fn executable(path: &Path, exts: &[String]) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    if !exts.is_empty() {
        return exts
            .iter()
            .any(|e| extension(path).eq_ignore_ascii_case(e.trim_start_matches('.')));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        matches!(
            extension(path).to_ascii_lowercase().as_str(),
            "exe" | "com" | "cmd" | "bat"
        )
    }
}
fn basename(path: &Path) -> String {
    let name = path.to_string_lossy();
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    match name.rsplit_once('.') {
        Some((stem, ext))
            if matches!(
                ext.to_ascii_lowercase().as_str(),
                "exe" | "cmd" | "bat" | "com"
            ) =>
        {
            stem.to_ascii_lowercase()
        }
        _ => name.into(),
    }
}
impl SystemScanEnv {
    fn managed(&self, path: &Path) -> bool {
        self.vibe_managed_exes.contains(path)
            || (!self.vibe_managed_exes.is_empty()
                && self.path_dirs.iter().any(|dir| path.parent() == Some(dir))
                && path
                    .canonicalize()
                    .is_ok_and(|p| self.vibe_managed_exes.contains(&p)))
    }
    /// Discover menu items first, then commands not already represented.
    /// ```
    /// let env = vibe_app::SystemScanEnv::default();
    /// assert!(env.scan().is_empty());
    /// ```
    pub fn scan(&self) -> Vec<SystemLauncher> {
        let mut commands = BTreeMap::new();
        for root in &self.path_dirs {
            for path in files(root, false) {
                if executable(&path, &self.pathext) {
                    commands.entry(basename(&path)).or_insert(path);
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut result = vec![];
        let mut add = |mut row: SystemLauncher| {
            let name = basename(&row.executable);
            if name.is_empty() || row.slug.is_empty() {
                return;
            }
            if row.executable.components().count() == 1
                && let Some(path) = commands.get(&name)
            {
                row.executable = path.clone()
            }
            if !self.managed(&row.executable) && seen.insert(row.key.clone()) {
                result.push(row)
            }
        };
        let mut ids = BTreeSet::new();
        for root in &self.xdg_application_dirs {
            for path in files(root, true) {
                if extension(&path) == "desktop"
                    && ids.insert(path.file_stem().unwrap_or_default().to_owned())
                    && let Some(row) = metadata::desktop(&path)
                {
                    add(row)
                }
            }
        }
        for root in &self.macos_app_dirs {
            for path in files(root, false) {
                if extension(&path) == "app"
                    && !path.is_symlink()
                    && let Some(row) = metadata::bundle(&path)
                {
                    add(row)
                }
            }
        }
        for root in &self.windows_start_menu_dirs {
            for path in files(root, true) {
                if let Some(row) = windows::shortcut(&path) {
                    add(row)
                }
            }
        }
        let represented: BTreeSet<_> = result.iter().map(|row| basename(&row.executable)).collect();
        for (name, path) in commands {
            if name.is_empty() || represented.contains(&name) || self.managed(&path) {
                continue;
            }
            let mut row = SystemLauncher::new(SystemOrigin::PathCommand, &name, &name, path);
            row.terminal = known_tui::contains(&name);
            if seen.insert(row.key.clone()) {
                result.push(row)
            }
        }
        result
    }
}

/// Opt in to system discovery alongside the installed catalog.
/// ```
/// let list = vibe_app::listing_all_with_system;
/// ```
pub fn listing_all_with_system(
    index: &Index,
    storage: &Storage,
    catalog: &LauncherCatalog,
    project_root: Option<&Path>,
    menu_only: bool,
    system_env: Option<&SystemScanEnv>,
) -> wire::ApplicationLaunchersAll {
    let mut listing = crate::launcher_listing_all(index, storage, catalog, project_root, menu_only);
    listing.system = system_env.map(|env| catalog.system_rows(env));
    listing
}
pub use listing_all_with_system as launcher_listing_all_with_system;
