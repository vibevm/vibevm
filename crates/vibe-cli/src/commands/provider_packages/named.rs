//! A named native registry is an explicit source, not a path or a fallback hint.
use super::*;
use crate::commands::{install, remap, repo_packages, short_name};
use vibe_core::{
    PackageKind,
    manifest::{Lockfile, Manifest},
};
use vibe_install::InstallSource;
pub(super) fn acquire(
    ctx: &Context,
    args: &InstallArgs,
    row: &RegistrySection,
    offline: bool,
    installing: bool,
) -> Result<Option<(vibe_registry::CachedPackage, tempfile::TempDir)>> {
    let scratch = tempfile::tempdir()?;
    let mut opts = install::resolver::package_source_options(args);
    opts.registry = None;
    opts.storage = Some(vibe_package_source::SourceStorage {
        acquisition_root: scratch.path().to_owned(),
        read_only_store: None,
    });
    let config = GlobalRegistryConfig {
        registries: vec![row.clone()],
        ..Default::default()
    };
    let manifest = Manifest::default();
    let req = vibe_package_source::InstallResolverRequest {
        options: &opts,
        manifest: &manifest,
        embedded_root: None,
        project_root: scratch.path(),
        offline,
        locked: &[],
        progress: &ctx.progress(),
    };
    let resolver =
        install::resolver::build_with_login(req, vibe_core::GlobalRegistrySource::ready(config))?;
    let (reference, decision) = short_name::qualify_for_route(
        &resolver,
        &vibe_core::PackageRef::parse(&args.packages[0])?,
        &Lockfile::empty("registry selection", "0"),
    )?;
    let candidate = resolver.select_top_level(&reference)?;
    if candidate.source_evidence().registry.as_deref() != Some(&row.name) {
        bail!(
            "package did not resolve from the selected registry {}",
            row.name
        )
    }
    if let Some(decision) = decision {
        decision.publish();
    }
    if installing
        && candidate.manifest().require_package()?.kind == PackageKind::Repo
        && repo_packages::enroll_selected_spot(ctx, args, offline, &candidate)?
    {
        return Ok(None);
    }
    let store =
        if candidate.manifest().require_package()?.kind == PackageKind::Repo || args.plan_only {
            scratch.path().join("store")
        } else {
            vibe_registry::store_root()?
        };
    let acquired = resolver.acquire_candidate_for_install(
        &candidate,
        &store,
        None,
        &scratch.path().join("slot"),
        &ctx.progress(),
    )?;
    let vibe_registry::PackageAcquisition::Cached(cached) = acquired else {
        bail!("selected registry package requires a verified tree")
    };
    Ok(Some((*cached, scratch)))
}
pub(super) fn install(
    ctx: &Context,
    args: &InstallArgs,
    row: &RegistrySection,
    embedded: Option<&Path>,
    offline: bool,
) -> Result<()> {
    let Some((p, _scratch)) = acquire(ctx, args, row, offline || args.offline, true)? else {
        return Ok(());
    };
    let spelling = format!(
        "{}/{}@={}",
        p.resolved.group, p.resolved.name, p.resolved.version
    );
    let mut args = args.clone();
    args.registry = None;
    args.packages = vec![spelling.clone()];
    match p.manifest.require_package()?.kind {
        PackageKind::Repo => repo_packages::enroll(
            ctx,
            &args,
            offline,
            &p.cache_dir,
            &p.manifest,
            &p.content_hash,
            &p.source_uri,
        ),
        PackageKind::App => global::install_with_selected(
            ctx,
            args,
            embedded.map(Path::to_owned),
            offline,
            Some(vibe_app::ResolvedPackage::from_cached(p, &spelling)?),
        ),
        PackageKind::Remap if !args.plan_only => {
            remap::packages::install_cached(ctx, &p, &spelling)
        }
        k => bail!("unsupported global registry selection for {k}"),
    }
}
