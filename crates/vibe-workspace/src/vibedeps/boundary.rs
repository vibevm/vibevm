//! Resolve the read boundary independently of the link mode for future writes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");
use super::cas;
use crate::WorkspaceError;
use specmark::spec;
use std::{collections::BTreeSet, path::PathBuf};
use vibe_core::{
    storage::StorageConfig,
    user_config::{LinkingConfig, UserConfig},
};
use vibe_safefs::{Project, TrustedVibedepsPolicy};

fn configured_roots() -> anyhow::Result<Vec<PathBuf>> {
    let storage = vibe_core::settings::settings_dir()
        .map(|dir| StorageConfig::load_from_path(&dir.join("storage.toml")))
        .transpose()?
        .unwrap_or_default();
    let user = UserConfig::load_own()?;
    Ok(cas::trusted_roots_for_storage(
        &storage,
        Some(&cas::default_library_root()),
        user.linking.vibedeps_target.as_deref(),
    ))
}

/// Resolve the project's selected data-store boundary; all other components remain no-follow.
pub fn resolve_trusted_policy(project: &Project) -> Result<TrustedVibedepsPolicy, WorkspaceError> {
    #[derive(serde::Deserialize, Default)]
    struct Settings {
        #[serde(default)]
        linking: LinkingConfig,
    }
    let resolve = || -> anyhow::Result<_> {
        let mut roots = configured_roots()?;
        for file in [".vibe/settings.local.toml", "vibe.toml"] {
            if let Some(bytes) = project.read_source_bytes(file)? {
                let settings: Settings = toml::from_str(std::str::from_utf8(&bytes)?)?;
                if let Some(path) = settings.linking.vibedeps_target {
                    roots.push(project.root_path().join(path));
                    break;
                }
            }
        }
        Ok(TrustedVibedepsPolicy::with_trusted_roots(roots))
    };
    resolve().map_err(|e| WorkspaceError::Io {
        path: project.root_path().into(),
        reason: e.to_string(),
    })
}

/// Refuse unrecorded links and special files as well as links in selected inputs.
/// Walk only a linked image, from a held handle at each level.
pub(super) fn validate_linked_tree(
    project: &Project,
    root: &vibe_safefs::Pinned,
) -> anyhow::Result<()> {
    fn walk(
        project: &Project,
        dir: &vibe_safefs::Pinned,
        pending: &mut Vec<vibe_safefs::Pinned>,
    ) -> anyhow::Result<()> {
        for name in project.child_names(dir)? {
            match dir.child_kind(&name)? {
                Some(vibe_safefs::ChildKind::Regular) => (),
                Some(vibe_safefs::ChildKind::Directory) => pending.push(dir.open_child(&name)?),
                _ => anyhow::bail!(
                    "refused non-regular member inside linked slot: {}",
                    dir.join(&name).display()
                ),
            }
        }
        Ok(())
    }
    let mut pending = Vec::new();
    walk(project, root, &mut pending)?;
    while let Some(dir) = pending.pop() {
        walk(project, &dir, &mut pending)?;
    }
    Ok(())
}

/// Discover only external stores authorized by the user. Repository declarations
/// may describe a layout, but cannot grant an agent access to arbitrary host directories.
pub fn external_store_access_roots(project: &Project) -> anyhow::Result<Vec<PathBuf>> {
    let policy = TrustedVibedepsPolicy::with_trusted_roots(configured_roots()?);
    let deps = vibe_core::layout::current_vibedeps_root();
    let spelling = crate::path_to_slash(&deps);
    let parts: Vec<_> = spelling.split('/').collect();
    let mut found = BTreeSet::new();
    let roots: Vec<_> = policy
        .trusted_roots()
        .iter()
        .filter_map(|r| r.canonicalize().ok())
        .collect();
    let mut record = |path: &std::path::Path| {
        if !path.starts_with(project.root_path())
            && let Some(root) = roots
                .iter()
                .filter(|r| path.starts_with(r))
                .max_by_key(|r| r.components().count())
        {
            found.insert(root.clone());
        }
    };
    let Ok(root) = policy.open_vibedeps_root(project, &parts) else {
        return Ok(Vec::new());
    };
    if root.path() != project.root_path().join(deps) {
        record(root.path());
    } else {
        for name in project.child_names(&root)? {
            let Ok(pkg) = root.open_child(&name) else {
                continue;
            };
            for version in project.child_names(&pkg)? {
                if version.parse::<semver::Version>().is_ok()
                    && let Ok(slot) = policy.open_vibedeps_slot(project, &parts, &name, &version)
                {
                    record(slot.path());
                }
            }
        }
    }
    Ok(found.into_iter().collect())
}

/// Open a dependency slot under an explicit [`vibe_safefs::TrustedVibedepsPolicy`].
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn open_declared_slot_with_policy(
    project: &vibe_safefs::Project,
    slot_relative: &str,
    policy: &vibe_safefs::TrustedVibedepsPolicy,
) -> Result<vibe_safefs::Pinned, WorkspaceError> {
    let logical = project.root_path().join(slot_relative);
    let held = policy
        .open_slot_relative(project, slot_relative)
        .map_err(|err| super::declared_read::refused_policy_err(&logical, err))?;
    if held.path() != logical {
        validate_linked_tree(project, &held)
            .map_err(|err| super::declared_read::refused_policy_err(&logical, err))?;
    }
    Ok(held)
}

/// Opt-in sibling of `prepare_declared_slot_read` pinning `slot_relative` via `policy`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn prepare_declared_slot_read_with_policy(
    project: &vibe_safefs::Project,
    slot_relative: &str,
    selected: &crate::install::ResolvedDep,
    format: Option<vibe_core::manifest::SpecFormat>,
    policy: &vibe_safefs::TrustedVibedepsPolicy,
) -> Result<Option<vibe_spec::PreparedInstalledSource>, WorkspaceError> {
    with_trusted_slot(project, slot_relative, policy, |p, s, bv| {
        Ok(super::declared_read::prepare_declared_slot_read_inner(
            p,
            s,
            slot_relative,
            selected,
            format,
            bv,
        )?
        .map(|b| b.with_slot_boundary(policy.clone())))
    })
}

/// Opt-in sibling of [`super::prepare_declared_query_read`] pinning `slot_relative` via `policy`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn prepare_declared_query_read_with_policy(
    project: &vibe_safefs::Project,
    slot_relative: &str,
    expected: &vibe_spec::InstalledSourceExpectation,
    policy: &vibe_safefs::TrustedVibedepsPolicy,
) -> Result<Option<vibe_spec::PreparedInstalledSource>, WorkspaceError> {
    with_trusted_slot(project, slot_relative, policy, |p, s, bv| {
        Ok(super::declared_read::prepare_declared_query_read_inner(
            p,
            s,
            slot_relative,
            expected,
            bv,
        )?
        .map(|b| b.with_slot_boundary(policy.clone())))
    })
}

fn with_trusted_slot<T>(
    project: &vibe_safefs::Project,
    slot_relative: &str,
    policy: &vibe_safefs::TrustedVibedepsPolicy,
    run: impl FnOnce(&vibe_safefs::Project, &vibe_safefs::Pinned, bool) -> Result<T, WorkspaceError>,
) -> Result<T, WorkspaceError> {
    let slot = open_declared_slot_with_policy(project, slot_relative, policy)?;
    let err = |e: anyhow::Error| super::declared_read::refused_policy_err(slot.path(), e);
    let id = slot.identity().map_err(err)?;
    let out = if project.root_path().join(slot_relative) == slot.path() {
        run(project, &slot, false)?
    } else {
        let target = vibe_safefs::Project::open(slot.path()).map_err(err)?;
        let root = target.root_dir().map_err(err)?;
        if root.identity().map_err(err)? != id {
            return Err(super::declared_read::refused_policy_err(
                slot.path(),
                "trusted boundary target changed identity",
            ));
        }
        run(&target, &root, true)?
    };
    let reopened = open_declared_slot_with_policy(project, slot_relative, policy)?;
    if reopened.identity().map_err(err)? != id {
        return Err(super::declared_read::refused_policy_err(
            slot.path(),
            "trusted boundary target changed during read",
        ));
    }
    Ok(out)
}
