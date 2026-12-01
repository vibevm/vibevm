//! Pin destructive operations to the registry and peer shown before approval.
use super::super::actions::{self, ActionTarget};
use anyhow::{Context, Result, ensure};
use vibe_core::{global_registry::GlobalRegistryConfig, manifest::RegistrySection};

pub(super) fn load_repo_declaration(target: &ActionTarget) -> Result<RegistrySection> {
    ensure!(
        target.is_spot && matches!(target.scope.as_str(), "user" | "global"),
        "unsupported repository scope"
    );
    let settings = crate::commands::secrets::admitted_settings()?;
    GlobalRegistryConfig::load_from(&settings.join("registry.toml"))
        .map_err(|_| anyhow::anyhow!("cannot verify selected repository"))?
        .registries
        .into_iter()
        .find(|r| r.name == target.repo)
        .context("selected repository is no longer available")
}
pub(super) fn validate_repo_target(target: &ActionTarget) -> Result<()> {
    let (_, registry) = selected(target)?;
    ensure!(
        registry.r#type == Some(vibe_core::manifest::RegistryType::Spot),
        "selected repository is not Spot"
    );
    Ok(())
}
fn selected(target: &ActionTarget) -> Result<(std::path::PathBuf, RegistrySection)> {
    ensure!(
        target.is_spot && matches!(target.scope.as_str(), "user" | "global"),
        "unsupported repository scope"
    );
    let settings = crate::commands::secrets::admitted_settings()?;
    let config = GlobalRegistryConfig::load_from(&settings.join("registry.toml"))
        .map_err(|_| anyhow::anyhow!("cannot verify selected repository"))?;
    let registry = config
        .registries
        .into_iter()
        .find(|r| r.name == target.repo)
        .context("selected repository is no longer available")?;
    let expected = target
        .registry_identity
        .as_deref()
        .context("missing selected repository identity")?;
    ensure!(
        actions::registry_identity(&registry).as_deref() == Some(expected),
        "repository changed; reload and approve the destination again"
    );
    Ok((settings, registry))
}

pub(super) fn validate_profile_target(target: &ActionTarget) -> Result<()> {
    let (_, registry) = selected(target)?;
    ensure!(
        registry.r#type == Some(vibe_core::manifest::RegistryType::Spot) && registry.enabled,
        "selected repository is not an enabled Spot repository"
    );
    Ok(())
}

pub(super) fn validate_delete_target(target: &ActionTarget) -> Result<()> {
    ensure!(
        target.peer_id.as_ref().is_some_and(|p| !p.is_empty()),
        "resolve the destination before approving deletion"
    );
    selected(target)?;
    Ok(())
}

/// Read-only preparation MUST finish before the danger modal is displayed.
/// The returned title is untrusted metadata: callers must apply `safe_text`.
/// This does not approve any write or satisfy a daemon write-gate challenge.
pub(in crate::commands::workspace_tui) fn prepare_delete_target(
    target: &mut ActionTarget,
    offline: bool,
) -> Result<String> {
    let (settings, registry) = selected(target)?;
    ensure!(
        !offline,
        "remote destination verification requires online access"
    );
    let transport = crate::commands::tg::open_spot_transport(&settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(
        &settings,
        registry.spot.as_ref().and_then(|s| s.account.as_deref()),
        transport.as_ref(),
    )
    .map_err(|_| anyhow::anyhow!("cannot authenticate destination verification"))?;
    let client = vibe_registry::spot::catalog::SpotCatalogClient::open(
        &registry, &settings, transport, offline, None,
    )
    .map_err(|_| anyhow::anyhow!("cannot verify the selected remote destination"))?;
    if let Some(expected) = &target.peer_id {
        ensure!(
            *expected == client.peer.id.0,
            "remote destination changed; reload before approving deletion"
        );
    }
    let title = client.peer.title.clone();
    target.peer_id = Some(client.peer.id.0.clone());
    // Re-check the declaration after authenticated resolution, before any UI approval.
    selected(target)?;
    Ok(title)
}
