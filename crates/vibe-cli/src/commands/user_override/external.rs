//! External `--vibe-dir` preparation and shared stealth slot binding.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING");

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use vibe_core::cancellation::CancellationToken;
use vibe_safefs::{ExternalStore, Project};
use vibe_workspace::user_project::{
    self,
    bindings::{self, Binding, FILE, OverrideBindings},
    location, stealth,
};

/// Resolve a caller-supplied `--vibe-dir` to a clean absolute path without `..`.
pub(crate) fn absolutize_dir(raw: &Path) -> Result<PathBuf> {
    let abs = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        std::env::current_dir()?.join(raw)
    };
    let mut normalized = PathBuf::new();
    for part in abs.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                ensure!(
                    normalized.pop(),
                    "external --vibe-dir escapes filesystem root: {}",
                    raw.display()
                );
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    ensure!(
        normalized.is_absolute(),
        "external --vibe-dir must resolve to an absolute path: {}",
        raw.display()
    );
    if normalized.exists() {
        normalized = normalized.canonicalize()?;
    } else if let Some(parent) = normalized.parent()
        && parent.exists()
        && let Some(name) = normalized.file_name()
    {
        normalized = parent.canonicalize()?.join(name);
    }
    Ok(normalized)
}

/// Ensure an external `--vibe-dir` does not overlap the target project, its Git
/// common dir, or the internal `<settings>/project-overrides` slots.
pub(crate) fn verify_external_disjoint(
    vibe_dir: &Path,
    settings: &Path,
    target_project: &Project,
    git_common: Option<&Path>,
) -> Result<()> {
    let slots = settings.join("project-overrides");
    ensure!(
        !vibe_dir.starts_with(&slots) && !slots.starts_with(vibe_dir),
        "external --vibe-dir `{}` must live outside `{}`",
        vibe_dir.display(),
        slots.display()
    );
    ExternalStore::open_existing_disjoint(vibe_dir, target_project)?;
    if let Some(common) = git_common {
        ExternalStore::open_existing_disjoint(vibe_dir, &Project::open(common)?)?;
    }
    Ok(())
}

/// Initialize (or adopt an existing valid `[project]` at) `vibe_dir`, ensure
/// `vibevm/vibespecs/boot` when `stealth`, and write `location.toml` in `slot_root`.
pub(crate) fn prepare_and_link_external(
    slot_root: &Path,
    vibe_dir: &Path,
    stealth_mode: bool,
    cancellation: &CancellationToken,
) -> Result<()> {
    let outer = cancellation.clone();
    let token = CancellationToken::new().with_poll(std::sync::Arc::new(move || {
        if outer.is_cancelled() {
            let _ = outer.checkpoint();
            true
        } else {
            false
        }
    }));
    user_project::init(vibe_dir, &token).with_context(|| {
        format!(
            "external override project initialization failed at {}; mapping not published",
            vibe_dir.display()
        )
    })?;
    if stealth_mode {
        ensure_boot_dir(vibe_dir)?;
    }
    location::write_pointer(slot_root, vibe_dir)
}

pub(crate) fn ensure_boot_dir(root: &Path) -> Result<()> {
    let project = Project::open(root)?;
    project
        .root_dir()?
        .ensure_child("vibevm")?
        .ensure_child("vibespecs")?
        .ensure_child("boot")?;
    Ok(())
}

/// Reserve a stealth override slot for `source_dir` (which must be a Git repo)
/// and either return the slot directory itself (when `external_vibe_dir` is
/// `None`) or point the slot to `external_vibe_dir` via `location.toml`.
///
/// The caller initializes/writes the `[project]` manifest at the returned root,
/// then calls [`publish_stealth_binding`] to commit `override-bindings.toml`.
pub(crate) struct ReservedStealth {
    pub settings: PathBuf,
    pub repo: stealth::Repository,
    pub alias: String,
    pub id: String,
    pub slot_root: PathBuf,
    pub project_root: PathBuf,
    pub external: bool,
}

pub(crate) fn reserve_stealth_for_init(
    source_dir: &Path,
    external_vibe_dir: Option<&Path>,
    explicit_alias: Option<&str>,
) -> Result<ReservedStealth> {
    let settings = super::settings()?;
    let repo = stealth::Repository::discover(source_dir)?;
    repo.verify_settings(&settings)?;
    let target_project = Project::open(repo.selected_dir())?;
    let identity = repo.identity()?;
    let alias = match explicit_alias {
        Some(a) => {
            bindings::validate_alias(a)?;
            a.to_owned()
        }
        None => {
            use sha2::{Digest, Sha256};
            format!("git-{:x}", Sha256::digest(identity.root.as_bytes()))
        }
    };
    let store = ExternalStore::open_or_create_disjoint(&settings, &target_project)?;
    let _lock = store.open_and_lock_project("user-override-bindings")?;
    let mapping = bindings::read(&store)?;
    if let Some(existing) = mapping
        .bindings
        .iter()
        .find(|row| row.identities.contains(&identity))
    {
        let existing_root = bindings::resolve_override_root(&settings, existing)?;
        bail!(
            "override_already_bound: this repository is already bound to override `{}` at {} (run `vibe user override status`)",
            existing.alias,
            existing_root.display()
        );
    }
    if mapping.bindings.iter().any(|row| row.alias == alias) {
        bail!("override_alias_taken: override alias `{alias}` already belongs to another project");
    }

    let external_root = match external_vibe_dir {
        Some(raw) => {
            let abs = absolutize_dir(raw)?;
            verify_external_disjoint(&abs, &settings, &target_project, Some(&repo.common))?;
            location::validate_external_target(&abs)?;
            Some(abs)
        }
        None => None,
    };

    let parent = store.root()?.ensure_child("project-overrides")?;
    let allocation = tempfile::Builder::new()
        .prefix("")
        .rand_bytes(32)
        .disable_cleanup(true)
        .make_in(parent.join("."), |path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| std::io::Error::other("opaque id unavailable"))?;
            use sha2::{Digest, Sha256};
            let id = format!("{:x}", Sha256::digest(name.as_bytes()))[..32].to_owned();
            let dir = parent
                .create_child_exclusive(&id)
                .map_err(std::io::Error::other)?;
            Ok::<_, std::io::Error>((id, dir))
        })?;
    let (id, _) = allocation.as_file();
    let slot_root = settings.join("project-overrides").join(id);
    let (project_root, external) = match external_root {
        Some(ext) => (ext, true),
        None => (slot_root.clone(), false),
    };
    Ok(ReservedStealth {
        settings,
        repo,
        alias,
        id: id.clone(),
        slot_root,
        project_root,
        external,
    })
}

/// Finalize a [`ReservedStealth`] after its `[project]` manifest has been
/// written at `reserved.project_root`: writes `location.toml` (when external),
/// ensures `vibevm/vibespecs/boot`, and publishes `override-bindings.toml`.
pub(crate) fn publish_stealth_binding(reserved: &ReservedStealth) -> Result<()> {
    ensure_boot_dir(&reserved.project_root)?;
    if reserved.external {
        location::write_pointer(&reserved.slot_root, &reserved.project_root)?;
    }
    let target_project = Project::open(reserved.repo.selected_dir())?;
    let store = ExternalStore::open_or_create_disjoint(&reserved.settings, &target_project)?;
    let _lock = store.open_and_lock_project("user-override-bindings")?;
    let mut mapping: OverrideBindings = bindings::read(&store)?;
    let identity = reserved.repo.identity()?;
    ensure!(
        !mapping
            .bindings
            .iter()
            .any(|row| row.identities.contains(&identity)),
        "repository was concurrently bound to another override"
    );
    mapping.schema = 2;
    mapping.bindings.push(Binding {
        stealth: Some(true),
        alias: reserved.alias.clone(),
        id: reserved.id.clone(),
        enabled: true,
        identities: vec![identity],
    });
    let bytes = toml::to_string(&mapping)?;
    store.write_durable(FILE, bytes.as_bytes())?;
    Ok(())
}
