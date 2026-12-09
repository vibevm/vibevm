//! Per-disk immutable `vibedeps` CAS store and slot materialisation (`VWT-04`).
//!
//! Layout inside any [`vibe_core::storage::Library`]:
//! `<library.vibedeps_store_root()>/<group>.<name>/<version>/<cas_key>/`.
//! Mutable `in-place` git slots never enter CAS.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use specmark::spec;
use vibe_core::storage::{DEFAULT_LIBRARY, Library, StorageConfig};
use vibe_core::user_config::LinkingModeChoice;
use vibe_reflink::{CapabilityCache, CopyStats, LinkError, LinkMode, LinkOptions};

use crate::WorkspaceError;

/// Lock file coordinating concurrent CAS entry staging inside a store root.
pub const STORE_LOCK_FILENAME: &str = ".vibe-store.lock";

/// Errors produced by per-disk `vibedeps` CAS store operations.
#[derive(Debug, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub enum CasError {
    #[error(
        "vibedeps CAS I/O error at `{path}`: {source} (fix: verify store permissions and disk space; see spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS)"
    )]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "vibedeps CAS link error at `{path}`: {source} (fix: switch `[linking].mode` or check store volume compatibility; see spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS)"
    )]
    Link {
        path: PathBuf,
        #[source]
        source: LinkError,
    },
    #[error(
        "invalid vibedeps CAS path component `{component}`: {reason} (fix: pass a portable single path segment; see spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS)"
    )]
    InvalidComponent { component: String, reason: String },
    #[error(
        "corrupt vibedeps CAS entry at `{path}`: {reason} (fix: remove the corrupt CAS entry and re-run `vibe install`; see spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS)"
    )]
    CorruptEntry { path: PathBuf, reason: String },
    #[error(
        "refused mutable in-place git slot `{path}` in immutable vibedeps CAS store (fix: place `in-place` packages directly in the workspace slot, never CAS; see spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS)"
    )]
    InPlaceDisallowed { path: PathBuf },
    #[error(
        "failed to populate vibedeps CAS stage `{path}`: {reason} (fix: inspect source package integrity and re-run `vibe install`; see spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS)"
    )]
    Populate { path: PathBuf, reason: String },
}

impl From<CasError> for WorkspaceError {
    fn from(error: CasError) -> Self {
        let path = match &error {
            CasError::Io { path, .. }
            | CasError::Link { path, .. }
            | CasError::CorruptEntry { path, .. }
            | CasError::InPlaceDisallowed { path }
            | CasError::Populate { path, .. } => path.clone(),
            CasError::InvalidComponent { component, .. } => PathBuf::from(component),
        };
        Self::SpecMaterialization {
            path,
            reason: error.to_string(),
        }
    }
}

/// The library and `vibedeps` CAS store selected for a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub struct SelectedStore {
    pub library_id: String,
    pub library_root: PathBuf,
    pub store_root: PathBuf,
    pub same_volume: bool,
}

/// Result of [`ensure_cas_entry`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub struct CasEntry {
    pub path: PathBuf,
    pub created: bool,
}

/// Compute the 16-lowercase-hex-char SHA-256 CAS key over length-prefixed,
/// NUL-separated canonical inputs.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn cas_key(
    source_hash: &str,
    spec_format: &str,
    converter_recipe: &str,
    overlay_hash: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"vibedeps-cas-v1\0");
    for field in [source_hash, spec_format, converter_recipe, overlay_hash] {
        hasher.update((field.len() as u64).to_le_bytes());
        hasher.update(field.as_bytes());
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(16);
    for byte in &digest[..8] {
        use fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Return `<store_root>/<pkg_dir_name>/<version>/<cas_key>`.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn cas_entry_path(store_root: &Path, pkg_dir_name: &str, version: &str, key: &str) -> PathBuf {
    store_root.join(pkg_dir_name).join(version).join(key)
}

/// Map [`LinkingModeChoice`] to [`vibe_reflink::LinkMode`].
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub const fn linking_mode_from_choice(choice: LinkingModeChoice) -> LinkMode {
    match choice {
        LinkingModeChoice::Auto => LinkMode::Auto,
        LinkingModeChoice::Reflink => LinkMode::Reflink,
        LinkingModeChoice::Hardlink => LinkMode::Hardlink,
        LinkingModeChoice::Copy => LinkMode::Copy,
        LinkingModeChoice::Symlink => LinkMode::Symlink,
    }
}

/// Probe `storage_cfg` libraries via [`vibe_reflink::same_volume`] and pick the
/// same-volume store for zero-copy CoW reflink, falling back to `default`.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn select_store_for_workspace(
    workspace_root: &Path,
    storage_cfg: &StorageConfig,
) -> SelectedStore {
    let default_root = default_library_root();
    select_store_for_workspace_with_default(workspace_root, storage_cfg, &default_root)
}

/// Deterministic sibling of [`select_store_for_workspace`] with explicit `default_library_root`.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn select_store_for_workspace_with_default(
    workspace_root: &Path,
    storage_cfg: &StorageConfig,
    default_library_root: &Path,
) -> SelectedStore {
    let pick = |lib: &Library, same_volume: bool| SelectedStore {
        library_id: lib.id.clone(),
        library_root: lib.path.clone(),
        store_root: lib.vibedeps_store_root(),
        same_volume,
    };
    if let Some(lib) = storage_cfg
        .libraries
        .iter()
        .find(|lib| vibe_reflink::same_volume(workspace_root, &lib.path).unwrap_or(false))
    {
        return pick(lib, true);
    }
    let default_lib = Library {
        id: DEFAULT_LIBRARY.to_owned(),
        path: default_library_root.to_path_buf(),
    };
    let same = vibe_reflink::same_volume(workspace_root, &default_lib.path).unwrap_or(false);
    pick(&default_lib, same)
}

/// Collect trusted boundary roots from configured libraries, optional default
/// library, and optional `linking.vibedeps_target`.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn trusted_roots_for_storage(
    storage_cfg: &StorageConfig,
    default_library_root: Option<&Path>,
    vibedeps_target: Option<&Path>,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = storage_cfg
        .libraries
        .iter()
        .map(Library::vibedeps_store_root)
        .collect();
    if let Some(default_root) = default_library_root {
        roots.push(default_root.join("store/vibedeps"));
    }
    if let Some(target) = vibedeps_target {
        roots.push(target.to_path_buf());
    }
    roots
}

/// Ensure `<store_root>/<pkg_dir_name>/<version>/<cas_key>/` exists atomically
/// under `<store_root>/.vibe-store.lock`. Refuses mutable `.git` trees.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn ensure_cas_entry<F, E>(
    store_root: &Path,
    pkg_dir_name: &str,
    version: &str,
    key: &str,
    populate_fn: F,
) -> Result<CasEntry, CasError>
where
    F: FnOnce(&Path) -> Result<(), E>,
    E: fmt::Display,
{
    for comp in [pkg_dir_name, version, key] {
        validate_cas_component(comp)?;
    }
    real_directory(store_root)?;
    real_directory(&store_root.join(pkg_dir_name).join(version))?;

    let final_dir = cas_entry_path(store_root, pkg_dir_name, version, key);
    if is_real_dir(&final_dir)? {
        return Ok(CasEntry {
            path: final_dir,
            created: false,
        });
    }

    let version_dir = store_root.join(pkg_dir_name).join(version);

    let stage = tempfile::Builder::new()
        .prefix(&format!(".{key}.stage-"))
        .tempdir_in(&version_dir)
        .map_err(|s| cas_io(&version_dir, s))?;

    populate_fn(stage.path()).map_err(|e| CasError::Populate {
        path: stage.path().to_path_buf(),
        reason: e.to_string(),
    })?;
    if fs::symlink_metadata(stage.path().join(".git")).is_ok() {
        return Err(CasError::InPlaceDisallowed { path: final_dir });
    }

    let _lock = acquire_store_lock(store_root)?;
    if is_real_dir(&final_dir)? {
        return Ok(CasEntry {
            path: final_dir,
            created: false,
        });
    }
    set_image_permissions(stage.path(), false)?;
    // Keep the TempDir armed until publication succeeds. remove_dir_all on
    // Windows uses POSIX delete with IGNORE_READONLY_ATTRIBUTE: never chmod
    // a shared hardlink just to remove one name.
    if let Err(s) = fs::rename(stage.path(), &final_dir) {
        if is_real_dir(&final_dir).unwrap_or(false) {
            return Ok(CasEntry {
                path: final_dir,
                created: false,
            });
        }
        return Err(cas_io(&final_dir, s));
    }
    Ok(CasEntry {
        path: final_dir,
        created: true,
    })
}

/// Materialise an immutable CAS entry into `slot_dest` using `vibe_reflink::link_tree`
/// across all five modes (`auto`, `reflink`, `hardlink`, `copy`, `symlink`).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
pub fn materialize_slot_from_cas(
    cas_entry: &Path,
    slot_dest: &Path,
    mode: LinkMode,
    cache: &mut CapabilityCache,
) -> Result<CopyStats, CasError> {
    let meta = fs::symlink_metadata(cas_entry).map_err(|s| cas_io(cas_entry, s))?;
    if vibe_reflink::is_symlink_or_junction(&meta) || !meta.is_dir() {
        return Err(CasError::CorruptEntry {
            path: cas_entry.to_path_buf(),
            reason: "CAS source entry must be a real directory".to_owned(),
        });
    }
    if fs::symlink_metadata(cas_entry.join(".git")).is_ok() {
        return Err(CasError::InPlaceDisallowed {
            path: cas_entry.to_path_buf(),
        });
    }
    let opts = |mode| LinkOptions {
        readonly_hardlink_source: mode == LinkMode::Hardlink,
        ..LinkOptions::with_link_mode(mode)
    };
    let link_err = |source| CasError::Link {
        path: slot_dest.to_path_buf(),
        source,
    };

    let parent = slot_dest
        .parent()
        .ok_or_else(|| CasError::InvalidComponent {
            component: slot_dest.display().to_string(),
            reason: "slot destination must have a parent directory".to_owned(),
        })?;
    real_directory(parent)?;
    if mode == LinkMode::Symlink {
        return vibe_reflink::link_tree(cas_entry, slot_dest, opts(mode), cache).map_err(link_err);
    }
    // Only CAS entries are immutable. Never use this ladder for donor slots or target/.
    let mut attempt = match mode {
        LinkMode::Auto if matches!(vibe_reflink::same_volume(cas_entry, parent), Ok(true)) => {
            LinkMode::Reflink
        }
        LinkMode::Auto => LinkMode::Copy,
        explicit => explicit,
    };
    let (stage, stats) = loop {
        let stage = tempfile::Builder::new()
            .prefix(".vibe-slot-stage-")
            .tempdir_in(parent)
            .map_err(|s| cas_io(parent, s))?;
        match vibe_reflink::link_tree(cas_entry, stage.path(), opts(attempt), cache) {
            Ok(stats) => break (stage, stats),
            Err(err) => {
                discard_stage(stage)?;
                attempt = match (mode, attempt, &err) {
                    (LinkMode::Auto, LinkMode::Reflink, LinkError::ReflinkUnsupported { .. }) => {
                        LinkMode::Hardlink
                    }
                    (LinkMode::Auto, LinkMode::Hardlink, e) if hardlink_unavailable(e) => {
                        LinkMode::Copy
                    }
                    _ => return Err(link_err(err)),
                };
            }
        }
    };

    let publish = || {
        // Reflinks and copies are private working files, unlike hardlinks.
        if stats.hardlinked_files == 0 {
            set_image_permissions(stage.path(), true)?;
        }
        tempfile::TempPath::try_from_path(stage.path())
            .and_then(|path| path.persist_noclobber(slot_dest).map_err(|e| e.error))
            .map_err(|e| cas_io(slot_dest, e))
    };
    if let Err(err) = publish() {
        discard_stage(stage)?;
        return Err(err);
    }
    Ok(stats)
}

fn hardlink_unavailable(error: &LinkError) -> bool {
    match error {
        LinkError::CrossVolume { .. } => true,
        LinkError::Io { source, .. } => {
            if source.kind() == io::ErrorKind::Unsupported {
                return true;
            }
            #[cfg(unix)]
            return matches!(
                source.raw_os_error(),
                Some(libc::EPERM | libc::EOPNOTSUPP | libc::ENOSYS)
            );
            #[cfg(windows)] // ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED
            return matches!(source.raw_os_error(), Some(1 | 50));
            #[cfg(not(any(unix, windows)))]
            false
        }
        _ => false,
    }
}

fn discard_stage(stage: tempfile::TempDir) -> Result<(), CasError> {
    // link_tree can restore read-only directory permissions even on failure.
    // Only directories are private: never chmod a file to unlink a CAS hardlink.
    // Windows std::fs::remove_dir_all (TempDir::close) ignores the read-only attribute.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut pending = vec![stage.path().to_owned()];
        while let Some(dir) = pending.pop() {
            let perms = fs::symlink_metadata(&dir)
                .map_err(|e| cas_io(&dir, e))?
                .permissions();
            if perms.mode() & 0o700 != 0o700 {
                fs::set_permissions(&dir, fs::Permissions::from_mode(perms.mode() | 0o700))
                    .map_err(|e| cas_io(&dir, e))?;
            }
            for entry in fs::read_dir(&dir).map_err(|e| cas_io(&dir, e))? {
                let entry = entry.map_err(|e| cas_io(&dir, e))?;
                if entry
                    .file_type()
                    .map_err(|e| cas_io(&entry.path(), e))?
                    .is_dir()
                {
                    pending.push(entry.path());
                }
            }
        }
    }
    let path = stage.path().to_owned();
    stage.close().map_err(|e| cas_io(&path, e))
}

// The unpublished stage is private; never descend through a link or chmod its target.
fn set_image_permissions(stage: &Path, private_copy: bool) -> Result<(), CasError> {
    let mut pending = vec![stage.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| cas_io(&dir, e))? {
            let path = entry.map_err(|e| cas_io(&dir, e))?.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| cas_io(&path, e))?;
            if vibe_reflink::is_symlink_or_junction(&meta) || !(meta.is_dir() || meta.is_file()) {
                return Err(CasError::CorruptEntry {
                    path,
                    reason: "not a regular CAS member".into(),
                });
            }
            if meta.is_dir() {
                pending.push(path);
            } else {
                let mut perms = meta.permissions();
                if private_copy {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        perms.set_mode(perms.mode() | 0o200);
                    }
                    #[cfg(not(unix))]
                    perms.set_readonly(false);
                } else {
                    perms.set_readonly(true);
                }
                fs::set_permissions(&path, perms).map_err(|e| cas_io(&path, e))?;
            }
        }
    }
    Ok(())
}

// Every ancestor is checked no-follow before using a path for staging or publication.
fn real_directory(path: &Path) -> Result<(), CasError> {
    let abs = std::path::absolute(path).map_err(|e| cas_io(path, e))?;
    let mut current = PathBuf::new();
    for component in abs.components() {
        current.push(component);
        if !matches!(component, std::path::Component::Normal(_)) {
            continue;
        }
        if !is_real_dir(&current)? {
            match fs::create_dir(&current) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && is_real_dir(&current)? => (),
                Err(e) => return Err(cas_io(&current, e)),
            }
        }
    }
    Ok(())
}

fn is_real_dir(path: &Path) -> Result<bool, CasError> {
    match fs::symlink_metadata(path) {
        Ok(m) if !vibe_reflink::is_symlink_or_junction(&m) && m.is_dir() => Ok(true),
        Ok(_) => Err(CasError::CorruptEntry {
            path: path.to_path_buf(),
            reason: "expected a real directory at CAS entry path".to_owned(),
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(s) => Err(cas_io(path, s)),
    }
}

pub(crate) fn unlink_symlink_or_junction(path: &Path) -> io::Result<()> {
    if cfg!(windows) {
        fs::remove_dir(path).or_else(|_| fs::remove_file(path))
    } else {
        fs::remove_file(path).or_else(|_| fs::remove_dir(path))
    }
}

fn cas_io(path: &Path, source: io::Error) -> CasError {
    CasError::Io {
        path: path.to_path_buf(),
        source,
    }
}

struct StoreLockGuard(File);
impl Drop for StoreLockGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn acquire_store_lock(store_root: &Path) -> Result<StoreLockGuard, CasError> {
    let lock_path = store_root.join(STORE_LOCK_FILENAME);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|s| cas_io(&lock_path, s))?;
    file.lock().map_err(|s| cas_io(&lock_path, s))?;
    Ok(StoreLockGuard(file))
}

fn validate_cas_component(component: &str) -> Result<(), CasError> {
    if component.is_empty()
        || component == "."
        || component == ".."
        || component.contains(['/', '\\', '\0'])
    {
        return Err(CasError::InvalidComponent {
            component: component.to_owned(),
            reason: "must be a single non-empty portable path segment".to_owned(),
        });
    }
    Ok(())
}

pub(super) fn default_library_root() -> PathBuf {
    let env_dir = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
    if let Some(settings) = env_dir("VIBE_SETTINGS") {
        return PathBuf::from(settings).join("opt");
    }
    if let Some(home) = env_dir("HOME") {
        return PathBuf::from(home).join(".vibe/opt");
    }
    #[cfg(windows)]
    if let Some(profile) = env_dir("USERPROFILE") {
        return PathBuf::from(profile).join(".vibe/opt");
    }
    PathBuf::from(".vibe/opt")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    };
    use std::thread;

    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
    fn cas_key_mode_mapping_and_same_volume_store_selection() {
        let k1 = cas_key("sha256:aaa", "xml", "recipe-v1", "");
        let k2 = cas_key("sha256:aa", "axml", "recipe-v1", "");
        assert_eq!(k1.len(), 16);
        assert!(k1.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        assert_ne!(k1, k2);
        let pairs = [
            (LinkingModeChoice::Auto, LinkMode::Auto),
            (LinkingModeChoice::Reflink, LinkMode::Reflink),
            (LinkingModeChoice::Hardlink, LinkMode::Hardlink),
            (LinkingModeChoice::Copy, LinkMode::Copy),
            (LinkingModeChoice::Symlink, LinkMode::Symlink),
        ];
        for (c, want) in pairs {
            assert_eq!(linking_mode_from_choice(c), want);
        }

        let tmp = tempfile::tempdir().unwrap();
        let (ws, lib, def) = (
            tmp.path().join("ws"),
            tmp.path().join("lib"),
            tmp.path().join("def"),
        );
        for p in [&ws, &lib, &def] {
            fs::create_dir_all(p).unwrap();
        }
        let mk = |id: &str, path: PathBuf| Library {
            id: id.into(),
            path,
        };
        let (data, fast) = (Path::new("/data"), Path::new("/fast"));
        if data.is_dir()
            && fast.is_dir()
            && vibe_reflink::same_volume(data, fast).ok() == Some(false)
        {
            let cfg = StorageConfig {
                libraries: vec![
                    mk("data-lib", data.join("vibe-probe")),
                    mk("fast-lib", fast.join("vibe-probe")),
                ],
            };
            let d = select_store_for_workspace_with_default(data, &cfg, &def);
            let f = select_store_for_workspace_with_default(fast, &cfg, &def);
            assert_eq!((d.library_id.as_str(), d.same_volume), ("data-lib", true));
            assert_eq!((f.library_id.as_str(), f.same_volume), ("fast-lib", true));
            if vibe_reflink::same_volume(&ws, data).ok() == Some(false)
                && vibe_reflink::same_volume(&ws, fast).ok() == Some(false)
            {
                let fb = select_store_for_workspace_with_default(&ws, &cfg, &def);
                assert_eq!(
                    (fb.library_id.as_str(), fb.store_root),
                    (DEFAULT_LIBRARY, def.join("store/vibedeps"))
                );
            }
        }
        let cfg = StorageConfig {
            libraries: vec![mk("local", lib.clone())],
        };
        let sel = select_store_for_workspace_with_default(&ws, &cfg, &def);
        assert_eq!(
            (sel.library_id.as_str(), sel.same_volume, sel.store_root),
            ("local", true, lib.join("store/vibedeps"))
        );
        assert_eq!(
            select_store_for_workspace_with_default(&ws, &StorageConfig::default(), &def)
                .library_id,
            DEFAULT_LIBRARY
        );
    }

    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS")]
    fn ensure_cas_entry_is_atomic_idempotent_under_concurrency_and_rejects_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("store/vibedeps");
        let key = cas_key("sha256:1234", "mixed", "", "");
        let err = ensure_cas_entry(&store, "org.demo.git", "1.0.0", &key, |stage| {
            fs::create_dir_all(stage.join(".git"))?;
            fs::write(stage.join("README.md"), b"git")
        })
        .unwrap_err();
        assert!(matches!(err, CasError::InPlaceDisallowed { .. }));
        assert!(
            err.to_string()
                .contains("PROP-072#VIBEDEPS-HYGIENE-AND-CAS")
        );

        let (barrier, calls) = (Arc::new(Barrier::new(6)), Arc::new(AtomicUsize::new(0)));
        let entries: Vec<_> = (0..6)
            .map(|_| {
                let (s, k, b, c) = (store.clone(), key.clone(), barrier.clone(), calls.clone());
                thread::spawn(move || {
                    b.wait();
                    ensure_cas_entry(&s, "org.demo.pkg", "1.0.0", &k, |stage| {
                        c.fetch_add(1, Ordering::SeqCst);
                        fs::write(stage.join("payload.txt"), b"immutable")
                    })
                    .unwrap()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        assert!((1..=6).contains(&calls.load(Ordering::SeqCst)));
        assert_eq!(entries.iter().filter(|e| e.created).count(), 1);
        assert!(
            entries[0]
                .path
                .join("payload.txt")
                .metadata()
                .unwrap()
                .permissions()
                .readonly()
        );

        let mut cache = CapabilityCache::new();
        for (i, mode) in [
            LinkMode::Auto,
            LinkMode::Copy,
            LinkMode::Hardlink,
            LinkMode::Symlink,
        ]
        .into_iter()
        .enumerate()
        {
            let dst = tmp.path().join(format!("slot-{i}"));
            let stats =
                materialize_slot_from_cas(&entries[0].path, &dst, mode, &mut cache).unwrap();
            assert_eq!(fs::read(dst.join("payload.txt")).unwrap(), b"immutable");
            if mode == LinkMode::Symlink {
                assert_eq!(stats.symlinked_entries, 1);
            } else {
                assert_eq!(stats.files, 1);
            }
        }
    }
}
