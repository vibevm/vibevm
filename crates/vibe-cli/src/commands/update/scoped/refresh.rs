//! Preserve held bytes when a selected update discovers same-version drift.
use crate::cli::{InstallArgs, UpdateArgs};
use crate::commands::install::{self, InstallResolver};
use crate::output;
use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;
use vibe_core::PackageRef;
use vibe_core::manifest::{Lockfile, Manifest};
use vibe_install::InstallSource;
use vibe_registry::{CachedPackage, RegistryError};

pub(super) struct Held {
    source: InstallResolver,
    warned: std::cell::Cell<bool>,
    drift: HashMap<String, String>,
}

#[allow(clippy::too_many_arguments)]
fn held_source(
    args: &UpdateArgs,
    install_args: &InstallArgs,
    manifest: &Manifest,
    embedded: Option<&Path>,
    project: &Path,
    workspace: &Path,
    offline: bool,
    lock: &Lockfile,
    roots: &[PackageRef],
) -> Result<Option<Held>> {
    if args.refresh || args.reselect_source || args.sources_only || offline {
        return Ok(None);
    }
    let source = install::build_install_resolver_deferred(
        install_args,
        manifest,
        embedded,
        project,
        offline,
        &lock.packages,
    )?
    .with_locked_checkouts(vibe_install::locked_checkout_paths(
        workspace,
        &lock.packages,
    ));
    let mut drift = HashMap::new();
    for row in &lock.packages {
        let key = format!("{}/{}", row.group, row.name);
        if roots.iter().any(|root| root.qualified_name() == key)
            && let Ok(Some(hash)) = source.inspect_locked_drift(row)
        {
            drift.insert(key, hash);
        }
    }
    Ok(Some(Held {
        source,
        drift,
        warned: Default::default(),
    }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sources(
    args: &UpdateArgs,
    install_args: &InstallArgs,
    manifest: &Manifest,
    embedded: Option<&Path>,
    project: &Path,
    workspace: &Path,
    offline: bool,
    lock: &Lockfile,
    roots: &[PackageRef],
    every: bool,
) -> Result<(Option<Held>, InstallResolver)> {
    let held = held_source(
        args,
        install_args,
        manifest,
        embedded,
        project,
        workspace,
        offline,
        lock,
        roots,
    )?;
    let mut source = install::build_install_resolver_deferred(
        install_args,
        manifest,
        embedded,
        project,
        offline,
        &lock.packages,
    )?
    .with_locked_checkouts(vibe_install::locked_checkout_paths(
        workspace,
        &lock.packages,
    ))
    .with_locked_updates();
    if args.reselect_source || args.sources_only {
        let keys: Vec<String> = if every {
            lock.packages
                .iter()
                .map(|row| format!("{}/{}", row.group, row.name))
                .collect()
        } else {
            roots.iter().map(PackageRef::qualified_name).collect()
        };
        source = source.with_reselected_sources(&keys);
    } else if args.refresh && !offline {
        source = source.with_forced_refetch().with_refresh_store(true);
    }
    Ok((held, source))
}

pub(super) fn fetch(
    ctx: &output::Context,
    held: &Option<Held>,
    source: &impl InstallSource,
    pkg: &PackageRef,
    version: &str,
    store: &Path,
    lock: &Lockfile,
) -> Result<CachedPackage, RegistryError> {
    if let Some(held) = held
        && let Some(group) = &pkg.group
        && let Some(row) = lock.find(group, &pkg.name)
        && row.version.to_string() == version
        && let Some(hash) = held.drift.get(&pkg.qualified_name())
    {
        held.warned.set(true);
        install::refresh::warn(
            ctx,
            row,
            hash,
            &format!("vibe update {} --refresh", pkg.qualified_name()),
        );
        return held.source.resolve_and_fetch(pkg, store, None);
    }
    source.resolve_and_fetch(pkg, store, None)
}

pub(super) fn warned(held: &Option<Held>) -> bool {
    held.as_ref().is_some_and(|h| h.warned.get())
}
