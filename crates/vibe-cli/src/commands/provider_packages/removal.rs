//! Provider uninstall hooks execute only before removing an installed payload.
use super::*;
use vibe_app::{Index, OperationContext, Removal, RemoveRequest, Storage};
pub(crate) fn remove(
    ctx: &Context,
    s: &SettingsRoot,
    op: &OperationContext,
    target: &str,
    req: &RemoveRequest,
) -> Result<Removal> {
    let index = Index::load(s)?;
    let (key, _) = vibe_app::installed(s, &index, target)?;
    let rows = trusted(s)?;
    let mut deps = BTreeMap::new();
    let (coordinate, _) = key
        .rsplit_once('@')
        .ok_or_else(|| anyhow!("invalid installation key"))?;
    let mut owns = false;
    for row in rows.values().filter(|r| {
        r.provider
            .as_ref()
            .is_some_and(|p| p.provider_package == key)
    }) {
        owns = true;
        for d in active_dependents_of_provider(
            s,
            &index,
            &row.provider
                .as_ref()
                .ok_or_else(|| anyhow!("missing provider binding"))?
                .provider_id,
        )? {
            deps.insert(d.installation_key.clone(), d);
        }
    }
    if !deps.is_empty() && !req.cascade {
        bail!(
            "cannot uninstall {coordinate}; dependent apps: {} (use --cascade)",
            deps.keys().cloned().collect::<Vec<_>>().join(", ")
        )
    }
    if req.plan_only {
        return Ok(vibe_app::uninstall(op, target, req)?);
    }
    let records = load_provider_installations(s)?;
    for (k, r) in &deps {
        notify(ctx, s, &index, r, req.force)?;
        vibe_app::uninstall(op, k, req)?;
        remove_provider_installation_record(s, k)?;
    }
    if let Some(r) = records.get(key) {
        notify(ctx, s, &index, r, req.force)?;
    }
    let removed = vibe_app::uninstall(op, target, req)?;
    if records.contains_key(key) {
        remove_provider_installation_record(s, key)?;
    }
    if owns {
        unregister_provider_registries(s, &s.path().join("registry.toml"), key)?;
    }
    Ok(removed)
}
fn notify(
    ctx: &Context,
    s: &SettingsRoot,
    index: &Index,
    r: &ProviderInstallationRecord,
    force: bool,
) -> Result<()> {
    let notify = || -> Result<()> {
        let client = bound(s, &r.provider_id)?;
        let (_, installed) = vibe_app::installed(s, index, &r.installation_key)?;
        let root = vibe_app::app_root(installed, &Storage::load(s)?).map_err(anyhow::Error::msg)?;
        client.notify_uninstall(r, &root)?;
        Ok(())
    };
    match notify() {
        Err(error) if force => {
            ctx.decision(&format!(
                "warning: provider uninstall hook unavailable: {error}; forcing local cleanup"
            ));
            Ok(())
        }
        result => result,
    }
}
