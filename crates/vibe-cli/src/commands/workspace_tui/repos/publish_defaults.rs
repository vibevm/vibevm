//! Publish-only local defaults. Call detection from event handling, never drawing.
use std::path::{Path, PathBuf};

use super::data::PackageRow;
use vibe_core::manifest::Manifest;

mod storage;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DetectedPackage {
    pub group: String,
    pub name: String,
    pub version: String,
    pub kind: String,
}
impl DetectedPackage {
    pub(super) fn coordinate(&self) -> String {
        format!("{}/{}@{}", self.group, self.name, self.version)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct PublishDefaults {
    pub package_dir: String,
    pub detected: Option<DetectedPackage>,
    pub text_buffer: String,
    pub message_source: String,
    pub message_file: String,
    /// Absolute local path; pass to PreviewState::form for off-thread decoding.
    pub image: String,
    pub filename: String,
    pub zip: bool,
    pub replace: bool,
    pub delete_old: bool,
    pub new_meta: bool,
    pub replace_hint: Option<String>,
    cache_path: Option<PathBuf>,
    legacy_path: Option<PathBuf>,
    identity: Option<(String, String)>,
    root: PathBuf,
}

impl PublishDefaults {
    pub(super) fn open(
        root: &Path,
        repo: &str,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
    ) -> Self {
        let settings = vibe_core::settings::settings_dir();
        Self::open_in(settings.as_deref(), root, repo, selected, rows)
    }

    fn open_in(
        settings: Option<&Path>,
        root: &Path,
        repo: &str,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
    ) -> Self {
        let layout = settings.map(super::super::tui_store::TuiStoreLayout::from_settings_dir);
        let cache = layout.map(|p| p.publish_defaults_file());
        let legacy = settings.map(|p| p.join("cache/tui-publish-defaults.json"));
        Self::open_with_paths(
            cache.as_deref(),
            legacy.as_deref(),
            root,
            repo,
            selected,
            rows,
        )
    }

    #[cfg(test)]
    pub(super) fn open_at(
        cache_path: Option<&Path>,
        root: &Path,
        repo: &str,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
    ) -> Self {
        Self::open_with_paths(cache_path, None, root, repo, selected, rows)
    }

    fn open_with_paths(
        cache_path: Option<&Path>,
        legacy_path: Option<&Path>,
        root: &Path,
        repo: &str,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
    ) -> Self {
        let cache = storage::load_migrating(cache_path, legacy_path);
        let selected = selected.filter(|r| r.repo == repo);
        let recent = selected
            .and_then(|r| cache.find(repo, &r.group, &r.name))
            .or_else(|| {
                (selected.is_none() && !root.join("vibe.toml").is_file())
                    .then(|| cache.last(repo))
                    .flatten()
            });
        let dir = recent.map_or_else(|| ".".into(), |r| r.preferences.package_dir.clone());
        let mut defaults = Self {
            cache_path: cache_path.map(Path::to_path_buf),
            legacy_path: legacy_path.map(Path::to_path_buf),
            root: root.into(),
            ..Self::default()
        };
        defaults.detect(root, &dir, repo, selected, rows, true);
        defaults
    }

    /// Rebuild all automatic values, clearing stale caption, identity and toggles.
    /// The caller can preserve independently user-edited buffers when applying this result.
    pub(super) fn redetect(
        &mut self,
        root: &Path,
        package_dir: &str,
        repo: &str,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
    ) {
        self.detect(root, package_dir, repo, selected, rows, false);
    }

    fn detect(
        &mut self,
        root: &Path,
        dir: &str,
        repo: &str,
        selected: Option<&PackageRow>,
        rows: &[PackageRow],
        opening: bool,
    ) {
        let path = resolve(root, dir);
        let manifest = read_text(&path.join("vibe.toml"), 256 * 1024)
            .and_then(|text| Manifest::parse_str(&text).ok());
        let package = manifest.as_ref().and_then(|m| m.package.as_ref());
        let detected = package.map(|p| DetectedPackage {
            group: p.group.to_string(),
            name: p.name.clone(),
            version: p.version.to_string(),
            kind: p.kind.to_string(),
        });
        let matches = |r: &&PackageRow| {
            r.repo == repo
                && detected
                    .as_ref()
                    .is_some_and(|p| p.group == r.group && p.name == r.name)
        };
        let selected = selected.filter(|r| r.repo == repo);
        let existing = selected
            .filter(matches)
            .or_else(|| {
                rows.iter()
                    .filter(matches)
                    .find(|r| detected.as_ref().is_some_and(|p| p.version == r.version))
                    .or_else(|| rows.iter().find(matches))
            })
            .or_else(|| {
                (opening && detected.is_none())
                    .then_some(selected)
                    .flatten()
            });
        let identity = detected
            .as_ref()
            .map(|p| (p.group.clone(), p.name.clone()))
            .or_else(|| existing.map(|r| (r.group.clone(), r.name.clone())));
        let description = package
            .and_then(|p| p.description.as_deref())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| readme_paragraph(&path));
        let same_version = detected.as_ref().is_some_and(|p| {
            rows.iter().chain(selected).any(|r| {
                r.repo == repo && r.group == p.group && r.name == p.name && r.version == p.version
            })
        });
        let cache_path = self.cache_path.clone();
        let legacy_path = self.legacy_path.clone();
        *self = Self {
            package_dir: dir.into(),
            detected,
            text_buffer: existing.map_or(description, |r| r.description.clone()),
            message_source: "text".into(),
            image: ["icon.png", "cover.png", "assets/cover.png"]
                .iter()
                .map(|p| path.join(p))
                .find(|p| local_cover(p))
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            cache_path,
            legacy_path,
            identity,
            root: root.into(),
            ..Self::default()
        };
        let cache =
            storage::load_migrating(self.cache_path.as_deref(), self.legacy_path.as_deref());
        if let Some((group, name)) = &self.identity
            && let Some(entry) = cache.find(repo, group, name)
        {
            // Directory being edited is authoritative; never jump back to a cached dir.
            let p = &entry.preferences;
            self.message_source = p.message_source.clone();
            self.message_file = p.message_file.clone();
            if !p.image.is_empty() {
                self.image = p.image.clone();
            }
            self.filename = p.filename.clone();
            self.zip = p.zip;
            self.replace = p.replace;
            self.delete_old = p.delete_old;
            self.new_meta = p.new_meta;
        }
        if same_version {
            self.replace = true;
            self.replace_hint = self
                .detected
                .as_ref()
                .map(|p| format!("Version {} already published — Replace enabled", p.version));
        }
        if !self.replace {
            self.delete_old = false;
        }
    }

    /// Call only after a successful publish, after copying submitted fields here.
    pub(super) fn remember_success(&self, repo: &str) {
        let Some((group, name)) = &self.identity else {
            return;
        };
        let Some(path) = self.cache_path.as_deref() else {
            return;
        };
        let mut cache = storage::load_migrating(Some(path), self.legacy_path.as_deref());
        cache.remember(repo, group, name, self);
        storage::save(path, &cache);
    }
}

fn resolve(root: &Path, dir: &str) -> PathBuf {
    if dir == "." {
        return root.to_owned();
    }
    let path = Path::new(dir);
    if path.is_absolute() {
        path.into()
    } else {
        root.join(path)
    }
}

/// Refuse symlinks, devices, pipes and oversized files before bounded reads.
fn read_text(path: &Path, max: u64) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > max {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?.take(max + 1);
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    (text.len() as u64 <= max).then_some(text)
}

fn local_cover(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.file_type().is_file() && m.len() <= 8 * 1024 * 1024)
}

fn readme_paragraph(dir: &Path) -> String {
    let Some(text) = read_text(&dir.join("README.md"), 128 * 1024) else {
        return String::new();
    };
    let mut paragraph = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if line.is_empty() {
            if !paragraph.is_empty() {
                break;
            }
        } else if !line.starts_with('#') && !line.starts_with("![") && !line.starts_with("<!--") {
            paragraph.push(line);
        }
    }
    paragraph.join(" ").chars().take(4096).collect()
}
