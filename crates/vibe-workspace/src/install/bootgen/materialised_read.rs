//! Strict durable-lock projection for Fresh/check/analyze boot work.
//!
//! The root lock is read once, then only the slots it names are read, in exact
//! lock order. The dependency root is never enumerated, so orphan slots remain
//! outside the world. Lock identity/hash/edges are authoritative; the one slot
//! manifest supplies package declarations, controls and boot content.

use super::*;
use specmark::spec;

/// Read the command's durable world exactly once and project its named slots.
/// Missing lock is the explicit empty durable epoch. Every present malformed
/// or non-regular lock and every missing/disagreeing named slot refuses.
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#install")]
pub(crate) fn read_durable_resolution(
    workspace_root: &Path,
) -> Result<Vec<ResolvedDep>, WorkspaceError> {
    let lock_path = workspace_root.join(vibe_core::manifest::Lockfile::FILENAME);
    let metadata = match fs::symlink_metadata(&lock_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_err(&lock_path, error)),
    };
    if !metadata.file_type().is_file() {
        return Err(super::owner_plans::world_error(
            crate::extension_world::ExtensionWorldError::NonRegularLock { path: lock_path },
        ));
    }
    // Only this caller-selected workspace may be admitted through an alias.
    // All lock-derived slot components below it are no-follow descendants.
    let physical = workspace_root
        .canonicalize()
        .map_err(|error| io_err(workspace_root, error))?;
    let project = vibe_safefs::Project::open(&physical).map_err(|error| WorkspaceError::Io {
        path: workspace_root.to_owned(),
        reason: error.to_string(),
    })?;
    let bytes = project
        .read_source_bytes(vibe_core::manifest::Lockfile::FILENAME)
        .map_err(|error| WorkspaceError::Io {
            path: lock_path.clone(),
            reason: error.to_string(),
        })?
        .ok_or_else(|| WorkspaceError::Io {
            path: lock_path.clone(),
            reason: "durable lock disappeared during held read".into(),
        })?;
    let text = std::str::from_utf8(&bytes).map_err(|error| WorkspaceError::Io {
        path: lock_path.clone(),
        reason: error.to_string(),
    })?;
    let lock = vibe_core::manifest::Lockfile::parse_str(text).map_err(|error| {
        super::owner_plans::world_error(crate::extension_world::ExtensionWorldError::InvalidLock {
            path: lock_path.clone(),
            reason: error.to_string(),
        })
    })?;

    let policy = vibedeps::resolve_trusted_policy(&project)?;
    lock.packages
        .iter()
        .map(|package| durable_row(workspace_root, package, &lock, &project, &policy))
        .collect()
}

fn durable_row(
    workspace_root: &Path,
    package: &vibe_core::manifest::LockedPackage,
    lock: &vibe_core::manifest::Lockfile,
    project: &vibe_safefs::Project,
    policy: &vibe_safefs::TrustedVibedepsPolicy,
) -> Result<ResolvedDep, WorkspaceError> {
    let slot = match package.materialization {
        vibe_core::manifest::Materialization::InPlace => {
            vibedeps::in_place_slot_abs_path(workspace_root, &package.group, &package.name)
        }
        vibe_core::manifest::Materialization::Copy
        | vibe_core::manifest::Materialization::Hardlink => vibedeps::slot_abs_path(
            workspace_root,
            &package.group,
            &package.name,
            &package.version,
        ),
    };
    let locked = format!(
        "{}:{}/{}@{}",
        package.kind, package.group, package.name, package.version
    );
    let relative = slot
        .strip_prefix(workspace_root)
        .map_err(|_| WorkspaceError::Io {
            path: slot.clone(),
            reason: "selected slot escaped workspace".into(),
        })?;
    let spelling = crate::path_to_slash(relative);
    let pinned = if package.materialization.is_in_place() {
        project
            .dir(&spelling.split('/').collect::<Vec<_>>(), false)
            .map_err(|error| WorkspaceError::Io {
                path: slot.clone(),
                reason: format!("selected slot no-follow admission refused: {error}"),
            })?
    } else {
        vibedeps::open_declared_slot_with_policy(project, &spelling, policy)?
    };
    let manifest_path = slot.join(Manifest::FILENAME);
    let manifest_bytes = project
        .read_source_bytes_in(&pinned, Manifest::FILENAME)
        .map_err(|error| WorkspaceError::Io {
            path: manifest_path.clone(),
            reason: error.to_string(),
        })?
        .ok_or_else(|| {
            super::owner_plans::world_error(
                crate::extension_world::ExtensionWorldError::MissingSlot {
                    package: locked.clone(),
                    slot: slot.clone(),
                },
            )
        })?;
    let manifest_text =
        std::str::from_utf8(&manifest_bytes).map_err(|error| WorkspaceError::Io {
            path: manifest_path.clone(),
            reason: error.to_string(),
        })?;
    let manifest =
        Manifest::parse_str(manifest_text).map_err(|source| WorkspaceError::Manifest {
            path: manifest_path,
            source: Box::new(source),
        })?;
    let declared = manifest.package.as_ref().ok_or_else(|| {
        super::owner_plans::world_error(
            crate::extension_world::ExtensionWorldError::SlotWithoutPackage { slot: slot.clone() },
        )
    })?;
    if declared.group != package.group
        || declared.name != package.name
        || declared.version != package.version
        || declared.kind != package.kind
    {
        return Err(super::owner_plans::world_error(
            crate::extension_world::ExtensionWorldError::SlotIdentityMismatch {
                slot,
                declared: format!(
                    "{}:{}/{}@{}",
                    declared.kind, declared.group, declared.name, declared.version
                ),
                locked,
            },
        ));
    }
    if declared.materialization != package.materialization {
        return Err(super::owner_plans::world_error(
            crate::extension_world::ExtensionWorldError::SlotMaterializationMismatch {
                slot,
                declared: crate::extension_world::materialization_name(declared.materialization),
                locked: crate::extension_world::materialization_name(package.materialization),
            },
        ));
    }

    let declared_source_names = manifest
        .embedded_sources
        .iter()
        .map(|source| source.name.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let locked_source_names = package
        .embedded_sources
        .iter()
        .map(|source| source.name.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    if manifest.embedded_sources.len() != package.embedded_sources.len()
        || declared_source_names != locked_source_names
    {
        return Err(WorkspaceError::SlotLifecycle {
            phase: "durable-world",
            package: locked,
            reason: "materialised [[embedded_source]] names/cardinality disagree with vibe.lock; rerun `vibe install`"
                .to_string(),
        });
    }
    for declaration in &manifest.embedded_sources {
        let Some(locked_source) = package
            .embedded_sources
            .iter()
            .find(|source| source.name == declaration.name)
        else {
            return Err(WorkspaceError::SlotLifecycle {
                phase: "durable-world",
                package: locked,
                reason: format!(
                    "materialised [[embedded_source]] `{}` has no authenticated vibe.lock row; rerun `vibe install`",
                    declaration.name
                ),
            });
        };
        if !locked_source.matches_declaration(declaration) {
            return Err(WorkspaceError::SlotLifecycle {
                phase: "durable-world",
                package: locked,
                reason: format!(
                    "materialised [[embedded_source]] `{}` disagrees with its authenticated vibe.lock row; rerun `vibe install`",
                    declaration.name
                ),
            });
        }
    }

    let requires = package
        .dependencies
        .iter()
        .map(|dependency| {
            let group = dependency.group.clone().ok_or_else(|| {
                super::owner_plans::world_error(
                    crate::extension_world::ExtensionWorldError::UngroupedEdge {
                        owner: format!("{}/{}", package.group, package.name),
                        edge: dependency.name.to_string(),
                    },
                )
            })?;
            Ok((group, dependency.name.to_string()))
        })
        .collect::<Result<Vec<_>, WorkspaceError>>()?;

    let configuration = lock
        .configuration_for(package, &manifest)
        .map_err(|source| WorkspaceError::Manifest {
            path: slot.join(Manifest::FILENAME),
            source: Box::new(source),
        })?;
    Ok(ResolvedDep {
        kind: package.kind,
        group: package.group.clone(),
        name: package.name.to_string(),
        version: package.version.clone(),
        content_dir: pinned.path().to_owned(),
        source_hash: Some(package.content_hash.clone()),
        embedded_sources: package.embedded_sources.clone(),
        manifest,
        requires,
        admitted_by: package.admitted_by.clone(),
        via_override: package.via_override.clone(),
        source_mutable: false,
        in_place_changed: None,
        configuration,
    })
}
