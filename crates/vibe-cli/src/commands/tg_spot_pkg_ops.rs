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
    let (repo, parts, target_url) = match &cmd {
        DeleteMessages {
            repo, coordinate, ..
        }
        | UpdateMeta {
            repo, coordinate, ..
        } => (repo, coordinate.as_slice(), None),
        AddRedirect {
            repo, coordinate, ..
        } => {
            let (url, parts) = coordinate
                .split_last()
                .ok_or_else(|| anyhow::anyhow!("missing redirect URL"))?;
            (repo, parts, Some(url.as_str()))
        }
        _ => bail!(
            "{}",
            tr(
                "unsupported package operation",
                "Операция с пакетом не поддерживается"
            )
        ),
    };
    let (group, name, version) = parse_coordinate(parts)?;
    if let UpdateMeta {
        cover: Some(path), ..
    } = &cmd
    {
        crate::commands::tg_message::validate_image_file(path, false)?;
    }
    let (c, t) = super::ops::client(settings, path, repo, offline)?;
    let repository = repo.clone();
    let title = match &cmd {
        DeleteMessages { .. } => tr("Message deletion result", "Результат удаления сообщений"),
        UpdateMeta { .. } => tr("Package metadata updated", "Описание пакета обновлено"),
        _ => tr("Package redirect added", "Перенаправление добавлено"),
    };
    let result = match &cmd {
        DeleteMessages { yes, .. } => {
            let plan = delete_plan(&c, group, name, version, t.as_ref())?;
            ensure_confirmed(
                ctx,
                *yes,
                &format!(
                    "{}: {} · {group}/{name}@{version}",
                    tr(
                        "Delete verified Telegram messages",
                        "Удалить проверенные сообщения Telegram"
                    ),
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
            new_meta,
            cover,
            description,
            ..
        } => {
            let (generation, reused, id) = if let Some(cover) = cover {
                let f = c.fetch_package_default(group, name, version, None)?;
                let stage = vibe_registry::spot::wire::extract_verified_package(
                    &f.archive_bytes,
                    Some(group),
                    Some(name),
                    Some(version),
                    Some(&f.content_sha256),
                )?;
                let r = buffer_update_cover(
                    &c.account,
                    &c.storage,
                    &c.peer.id,
                    &c.repo_id,
                    &c.key,
                    stage.root().into(),
                    Some(cover.clone()),
                    description.clone().or(f.entry.description),
                    *new_meta,
                    offline,
                    t.as_ref(),
                )?;
                (r.meta_generation, r.meta_reused, r.meta_msg_id)
            } else {
                if description.is_none() {
                    bail!(
                        "{}",
                        tr(
                            "supply --cover or --description",
                            "Укажите --cover или --description"
                        )
                    );
                }
                let r = buffer_update_description(
                    &c.account,
                    &c.storage,
                    &c.peer.id,
                    &c.repo_id,
                    &c.key,
                    group,
                    name,
                    version,
                    description.clone(),
                    *new_meta,
                    offline,
                    t.as_ref(),
                )?;
                (
                    r.meta_generation,
                    r.meta_reused,
                    r.meta_msg_ids.first().copied(),
                )
            };
            serde_json::json!({"generation":generation,"updated":true,"meta_reused":reused,"meta_msg_id":id})
        }
        AddRedirect {
            new_meta,
            description,
            ..
        } => {
            let generation = add_package_redirect(
                &c,
                group,
                name,
                version,
                target_url.ok_or_else(|| anyhow::anyhow!("missing redirect URL"))?,
                description.clone(),
                *new_meta,
                t.as_ref(),
            )?;
            serde_json::json!({"generation":generation.meta_generation,"redirect":true,"meta_reused":generation.meta_reused,"meta_msg_id":generation.meta_msg_ids.first()})
        }
        _ => bail!(
            "{}",
            tr(
                "unsupported package operation",
                "Операция с пакетом не поддерживается"
            )
        ),
    };
    if ctx.is_json() {
        ctx.emit_json(&result)
    } else {
        let mut fields = vec![(tr("Repository", "Репозиторий"), repository)];
        if let Some(n) = result["generation"].as_u64() {
            fields.push((
                tr("Generation", "Поколение META"),
                crate::commands::tg_ui::meta_status(n, result["meta_reused"] == true),
            ))
        }
        for (k, label) in [
            ("deleted", tr("Deleted messages", "Удалено сообщений")),
            ("refused", tr("Refused deletions", "Отклонено удалений")),
        ] {
            if let Some(a) = result[k].as_array() {
                fields.push((label, a.len().to_string()))
            }
        }
        ui::done(ctx, title, &fields);
        Ok(())
    }
}
