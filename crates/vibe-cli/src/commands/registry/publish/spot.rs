//! Spot publication through the same verified publisher as `tg spot pkg publish`.
use super::*;
use vibe_registry::spot::{
    catalog::SpotCatalogClient, manager::buffer_publish_package, publish::PublishPackageRequest,
};
pub(super) fn run(
    ctx: &output::Context,
    args: &RegistryPublishArgs,
    reg: &vibe_core::manifest::RegistrySection,
    source: &std::path::Path,
    offline: bool,
) -> Result<()> {
    if !reg.enabled {
        bail!("Spot registry `{}` is disabled", reg.name);
    }
    let spot = reg
        .spot
        .as_ref()
        .ok_or_else(|| anyhow!("missing Spot repository configuration"))?;
    let repo = spot
        .repo_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| anyhow!("Spot publication requires an enrolled repository ID"))?;
    if args.replace || args.push_index || args.index_checkout.is_some() {
        bail!("Git index and replacement flags do not apply to Spot publication");
    }
    let man = Manifest::read(source.join(Manifest::FILENAME))?;
    let pkg = man.require_package()?;
    if args.dry_run {
        if let Some(path) = &args.cover {
            vibe_registry::spot::wire::validate_custom_png(&std::fs::read(path)?)?;
        }
        if ctx.is_json() {
            return ctx.emit_json(&serde_json::json!({"dry_run":true,"registry":reg.name,"repo_id":repo,"group":pkg.group,"name":pkg.name,"version":pkg.version}));
        }
        println!(
            "Would publish {}/{}@{} to Spot registry `{}`",
            pkg.group, pkg.name, pkg.version, reg.name
        );
        return Ok(());
    }
    let settings = crate::commands::secrets::admitted_settings()?;
    let t = crate::commands::tg::open_spot_transport(&settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(&settings, spot.account.as_deref(), t.as_ref())?;
    let c = SpotCatalogClient::open(reg, &settings, t.clone(), offline, None)?;
    let o = buffer_publish_package(
        &c.account,
        &c.storage,
        &c.key,
        &PublishPackageRequest {
            repo_id: c.repo_id,
            peer_id: c.peer.id,
            package_dir: source.into(),
            custom_cover_png: args.cover.clone(),
            description: args.description.clone(),
            max_chunk_plaintext: 1024 * 1024,
            op_id: None,
            presentation_only_update: false,
        },
        offline,
        t.as_ref(),
    )?;
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"dry_run":false,"registry":reg.name,"group":o.group,"name":o.name,"version":o.version,"content_sha256":o.content_sha256,"generation":o.meta_generation}))
    } else {
        println!(
            "Published {}/{}@{} to Spot registry `{}` (META generation {})",
            o.group, o.name, o.version, reg.name, o.meta_generation
        );
        Ok(())
    }
}
