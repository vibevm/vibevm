//! Read-only selection of one concrete local release.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND");

use super::{Release, inventory, inventory_installed, inventory_legacy_slot};
use anyhow::{Context, Result, ensure};
use semver::Version;
use specmark::spec;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use vibe_core::{
    Group, PackageName,
    manifest::{Lockfile, Manifest},
    user_config::UserConfig,
};
use vibe_registry::{LocalRegistry, RegistryError, store};
use vibe_spec::{FileResolver, InstalledSourceExpectation, SelectedPackage, SelfCoordinate};
use vibe_workspace::vibedeps;

const UNAVAILABLE: &str = "replay-target-not-found: previous release unavailable";

enum Source {
    Original(PathBuf),
    Installed,
}

/// Read an exact version or package path, or the greatest locally available predecessor.
/// `local_roots` are directory registries in precedence order; `slot_root` is the
/// workspace containing `vibe.lock` and the installed dependency tree.
///
/// ```no_run
/// use std::path::{Path, PathBuf};
/// use vibe_publish::compat::{inventory, local_baseline};
/// let candidate = inventory(Path::new("package"))?;
/// let previous = local_baseline(&candidate, None, &[PathBuf::from("registry")], Path::new("."))?;
/// assert_eq!(previous.coordinate, candidate.coordinate);
/// # Ok::<(), anyhow::Error>(())
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND")]
pub fn local_baseline(
    candidate: &Release,
    against: Option<&str>,
    local_roots: &[PathBuf],
    slot_root: &Path,
) -> Result<Release> {
    select(candidate, against, local_roots, slot_root).map_err(|_| anyhow::anyhow!(UNAVAILABLE))
}

fn select(
    candidate: &Release,
    against: Option<&str>,
    roots: &[PathBuf],
    workspace: &Path,
) -> Result<Release> {
    let (group, name) = candidate
        .coordinate
        .split_once('/')
        .context("unqualified coordinate")?;
    let (group, name) = (Group::parse(group)?, PackageName::parse(name)?);
    let slots = vibedeps::in_place_slot_abs_path(workspace, &group, &name);
    let exact = match against {
        None => None,
        Some(value) => match Version::parse(value) {
            Ok(version) => Some(version),
            Err(_) => {
                ensure!(!value.is_empty(), "empty path");
                let absolute = std::path::absolute(value)?;
                let path = absolute.as_path();
                let dir = if path.is_file()
                    && path.file_name().is_some_and(|s| s == Manifest::FILENAME)
                {
                    path.parent().context("missing package directory")?
                } else {
                    path
                };
                let canonical = dir.canonicalize()?;
                if let Ok(slots) = slots.canonicalize()
                    && canonical.parent() == Some(&slots)
                {
                    let version = Version::parse(
                        canonical
                            .file_name()
                            .and_then(|s| s.to_str())
                            .context("invalid slot")?,
                    )?;
                    return checked(
                        installed(workspace, &group, &name, &version)?,
                        candidate,
                        Some(&version),
                    );
                }
                return checked(inventory(dir)?, candidate, None);
            }
        },
    };

    // Keep the first advertisement of each exact identity. Opening payloads here
    // would make an unrelated, unselected release a prerequisite for comparison.
    let mut sources = BTreeMap::new();
    for root in roots {
        let registry = match LocalRegistry::new(root) {
            Ok(registry) => registry.with_templates(None),
            Err(RegistryError::MissingRoot(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let versions = match registry.list_versions(&group, &name) {
            Ok(versions) => versions,
            Err(RegistryError::UnknownPackage { .. }) => continue,
            Err(e) => return Err(e.into()),
        };
        for version in versions {
            // Address the listed directory itself, not a version requirement
            // (which would discard build metadata during resolution).
            let path = store::entry_dir(registry.root(), &group, &name, &version);
            sources.entry(version).or_insert(Source::Original(path));
        }
    }
    if let Ok(root) = store::store_root() {
        for version in store::list_versions(&group, &name) {
            let path = store::entry_dir(&root, &group, &name, &version);
            sources.entry(version).or_insert(Source::Original(path));
        }
    }
    match fs::read_dir(slots) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && let Some(version) = entry
                        .file_name()
                        .to_str()
                        .and_then(|s| Version::parse(s).ok())
                {
                    sources.entry(version).or_insert(Source::Installed);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let (version, source) = sources
        .into_iter()
        .rev()
        .find(|(v, _)| match &exact {
            Some(exact) => v == exact,
            None => v.cmp_precedence(&candidate.version).is_lt(),
        })
        .context("no selected release")?;
    let release = match source {
        Source::Original(path) => inventory(&path)?,
        Source::Installed => installed(workspace, &group, &name, &version)?,
    };
    checked(release, candidate, Some(&version))
}

fn checked(release: Release, candidate: &Release, version: Option<&Version>) -> Result<Release> {
    ensure!(
        release.coordinate == candidate.coordinate && version.is_none_or(|v| v == &release.version),
        "baseline identity mismatch"
    );
    Ok(release)
}

fn installed(
    workspace: &Path,
    group: &Group,
    name: &PackageName,
    version: &Version,
) -> Result<Release> {
    let project = Arc::new(vibe_safefs::Project::open(workspace)?);
    let bytes = project
        .read_source_bytes(Lockfile::FILENAME)?
        .context("missing lock")?;
    let lock = Lockfile::parse_str(std::str::from_utf8(&bytes)?)?;
    let mut rows = lock
        .packages
        .iter()
        .filter(|r| &r.group == group && &r.name == name);
    let row = rows.next().context("missing lock selection")?;
    ensure!(
        rows.next().is_none() && &row.version == version && !row.materialization.is_in_place(),
        "not the locked versioned slot"
    );
    let relative = vibedeps::slot_rel_path(group, name, version);
    let slot = project.dir(&relative.split('/').collect::<Vec<_>>(), false)?;
    let policy = vibe_spec::source_policy::observe_package_policy_in(&project, &slot)?;
    let release = if policy
        .package()
        .is_some_and(|p| p.has_explicit_source_policy())
    {
        let manifest = project
            .read_source_bytes(Manifest::FILENAME)?
            .context("missing consumer manifest")?;
        let host = Manifest::parse_str(std::str::from_utf8(&manifest)?)?;
        let format = match host.consumer_node().and_then(|p| p.spec_format) {
            Some(format) => format,
            None => UserConfig::load()?.install.spec_format.unwrap_or_default(),
        };
        let expected = InstalledSourceExpectation {
            group: group.clone(),
            name: name.to_string(),
            version: version.to_string(),
            kind: row.kind,
            source_hash: row.content_hash.clone(),
            materialized_format: format,
        };
        let binding = vibedeps::prepare_declared_query_read(&project, &slot, &relative, &expected)?
            .context("missing declared binding")?;
        let world = BTreeMap::from([(
            (group.to_string(), name.to_string()),
            SelectedPackage::new(version.to_string(), slot.path()),
        )]);
        let resolver = FileResolver::with_selected_world(
            workspace,
            workspace,
            world,
            SelfCoordinate::new(None, String::new()),
        )
        .with_installed_source_bindings(project.clone(), vec![binding], None)?;
        inventory_installed(&resolver, row)?
    } else {
        inventory_legacy_slot(workspace, row)?
    };
    policy.recheck_in(&project, &slot)?;
    ensure!(
        project.read_source_bytes(Lockfile::FILENAME)?.as_deref() == Some(&bytes),
        "lock changed during selection"
    );
    Ok(release)
}
