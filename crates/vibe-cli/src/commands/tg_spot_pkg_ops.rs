//! Package maintenance works only with bytes and message IDs verified at the selected peer.
use super::*;
use vibe_registry::spot::manager::{
    add_package_redirect, buffer_update_cover, buffer_update_description, delete_plan,
    execute_physical_message_delete,
};
pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    path: &Path,
    cmd: TgSpotPkgSubcommand,
    offline: bool,
) -> Result<()> {
    use TgSpotPkgSubcommand::*;
    let repo = match &cmd {
        DeleteMessages { repo, .. } | UpdateMeta { repo, .. } | AddRedirect { repo, .. } => repo,
        _ => bail!("unsupported package operation"),
    };
    let (c, t) = super::ops::client(settings, path, repo, offline)?;
    let result = match cmd {
        DeleteMessages {
            group,
            name,
            version,
            yes,
            ..
        } => {
            let plan = delete_plan(&c, &group, &name, &version, t.as_ref())?;
            ensure_confirmed(
                ctx,
                yes,
                &format!(
                    "delete {} verified Telegram messages for {group}/{name}@{version}",
                    plan.msg_ids.len()
                ),
            )?;
            serde_json::to_value(execute_physical_message_delete(
                &c.account,
                &plan,
                true,
                offline,
                t.as_ref(),
            )?)?
        }
        UpdateMeta {
            group,
            name,
            version,
            cover,
            description,
            ..
        } => {
            let generation = if let Some(cover) = cover {
                let f = c.fetch_package_default(&group, &name, &version, None)?;
                let stage = vibe_registry::spot::wire::extract_verified_package(
                    &f.archive_bytes,
                    Some(&group),
                    Some(&name),
                    Some(&version),
                    Some(&f.content_sha256),
                )?;
                buffer_update_cover(
                    &c.account,
                    &c.storage,
                    &c.peer.id,
                    &c.repo_id,
                    &c.key,
                    stage.root().into(),
                    Some(cover),
                    description.or(f.entry.description),
                    offline,
                    t.as_ref(),
                )?
                .meta_generation
            } else {
                if description.is_none() {
                    bail!("supply --cover or --description");
                }
                buffer_update_description(
                    &c.account,
                    &c.storage,
                    &c.peer.id,
                    &c.repo_id,
                    &c.key,
                    &group,
                    &name,
                    &version,
                    description,
                    offline,
                    t.as_ref(),
                )?
                .meta_generation
            };
            serde_json::json!({"generation":generation,"updated":true})
        }
        AddRedirect {
            group,
            name,
            version,
            target_url,
            description,
            ..
        } => {
            let generation = add_package_redirect(
                &c,
                &group,
                &name,
                &version,
                &target_url,
                description,
                t.as_ref(),
            )?;
            serde_json::json!({"generation":generation,"redirect":true})
        }
        _ => bail!("unsupported package operation"),
    };
    if ctx.is_json() {
        ctx.emit_json(&result)
    } else {
        println!("{result}");
        Ok(())
    }
}
