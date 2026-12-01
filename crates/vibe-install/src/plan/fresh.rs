//! Shared source-free eligibility for the existing Fresh installation owner.
use super::*;
use vibe_workspace::freshness::Freshness;

/// Project the exact roots admitted by the existing source-free Fresh owner.
/// No inventory, solver or acquisition is constructed.
#[allow(clippy::too_many_arguments)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-011#skip-resolution"
)]
pub fn project_fresh_node_roots(
    project_root: &Path,
    manifest: &Manifest,
    workspace: &Workspace,
    request: &InstallRequest,
    lock: &Lockfile,
    spec_format: SpecFormat,
) -> Result<NodeRootProjection> {
    // Remap-only worlds have no package root declarations. Their dedicated
    // owner admits remaps separately; they grant no package reference authority.
    if request.roots.is_empty() && !roots::has_declarations(workspace) && lock.packages.is_empty() {
        return Ok(workspace
            .iter_nodes()
            .map(|(node, _)| (node.into(), Vec::new()))
            .collect());
    }
    if !freshness_prepared(
        project_root,
        manifest,
        workspace,
        request,
        lock,
        spec_format,
    )?
    .is_fresh()
    {
        return Err(Error::Solve(
            vibe_resolver::DepProviderError::Other(
                "root projection requires ordinary Fresh admission".into(),
            )
            .into(),
        ));
    }
    let selected = roots::selected_node(workspace, project_root)?;
    let requirements = roots::RootRequirements::collect(workspace, &selected, &[])?;
    let mut roots = requirements.locked_node_roots(lock)?;
    for (node, _) in workspace.iter_nodes() {
        roots.entry(node.into()).or_default();
    }
    Ok(roots)
}

/// Determine whether the prepared authored world can use its materialized lock
/// without constructing a registry. The caller still admits and uses its held
/// durable world before publication; this is not an alternative apply path.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-011#skip-resolution"
)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#LF-CONFIGURED-STATE"
)]
pub fn freshness_prepared(
    project_root: &Path,
    manifest: &Manifest,
    workspace: &Workspace,
    request: &InstallRequest,
    lock: &Lockfile,
    spec_format: SpecFormat,
) -> Result<Freshness> {
    if !request.roots.is_empty() {
        return Ok(Freshness::Stale("explicit roots require resolution".into()));
    }
    crate::configuration_admission::workspace_inputs_for_install(
        workspace,
        project_root,
        manifest,
    )?;
    // Missing declarations may need the existing in-memory legacy migration;
    // this pre-source query does not invent those declarations or their input.
    if !roots::has_declarations(workspace) {
        return Ok(Freshness::Stale(
            "no authored root declarations are available for Fresh admission".into(),
        ));
    }
    let selected = roots::selected_node(workspace, project_root)?;
    let requirements = roots::RootRequirements::collect(workspace, &selected, &request.roots)?;
    let configured = requirements
        .configuration_inputs()
        .values()
        .any(|c| c.values().any(Option::is_some));
    if configured
        && (request.features.all
            || request.features.no_defaults
            || !request.features.explicit.is_empty())
    {
        return Err(configured::mixed_flags());
    }
    if request.features.all || request.features.no_defaults || !request.features.explicit.is_empty()
    {
        return Ok(Freshness::Stale(
            "legacy feature flags require resolution".into(),
        ));
    }
    crate::submission::verify_submitted_replay(project_root, manifest, lock)?;
    let freshness = vibe_workspace::freshness::check(workspace, lock);
    if !freshness.is_fresh() {
        return Ok(freshness);
    }
    if !super::selection::slots_match_spec_format(&workspace.root, lock, spec_format) {
        return Ok(Freshness::Stale(format!(
            "materialised spec representation is not {}",
            spec_format.as_str()
        )));
    }
    requirements.check_locked_kinds(lock)?;
    crate::configuration_admission::locked_packages(workspace, lock)?;
    crate::configuration_admission::host_path::check_locked_sources(lock)?;
    let checks = crate::configuration_admission::host_path::capture(
        workspace,
        project_root,
        manifest,
        lock.configurations
            .iter()
            .map(|(key, record)| (key.as_str(), record)),
    )?;
    for check in checks {
        check.recheck()?;
    }
    Ok(Freshness::Fresh)
}
