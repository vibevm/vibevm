//! Spot publication through the same verified publisher as `tg spot pkg publish`.
use super::*;
use crate::commands::{tg_i18n::tr, tg_ui as ui};
use vibe_registry::spot::{
    catalog::SpotCatalogClient,
    publish::PublishPackageRequest,
    publish::{package_caption, publish_with_repo_label},
};
#[path = "spot_compat.rs"]
mod spot_compat;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
pub(super) fn run(
    ctx: &output::Context,
    args: &RegistryPublishArgs,
    reg: &vibe_core::manifest::RegistrySection,
    source: &std::path::Path,
    offline: bool,
) -> Result<()> {
    if !reg.enabled {
        bail!(
            "{}: {}",
            tr("Spot registry disabled", "Репозиторий Spot отключён"),
            reg.name
        );
    }
    let spot = reg.spot.as_ref().ok_or_else(|| {
        anyhow!(
            "{}",
            tr(
                "missing Spot repository configuration",
                "Не найдены настройки репозитория Spot"
            )
        )
    })?;
    if args.zip && spot.carrier.is_none() {
        bail!("--zip requires raw archives")
    }
    if let Some(f) = &args.filename {
        vibe_registry::spot::wire::validate_spot_filename(f)?;
    }
    let repo = spot
        .repo_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            anyhow!(
                "{}",
                tr(
                    "Spot publication requires an enrolled repository ID",
                    "Для публикации нужен ID подключённого репозитория Spot"
                )
            )
        })?;
    if args.push_index || args.index_checkout.is_some() {
        bail!(
            "{}",
            tr(
                "Git index flags do not apply to Spot publication",
                "Флаги индекса Git неприменимы к публикации в Spot"
            )
        );
    }
    let stage = {
        use vibe_registry::spot::wire::{extract_verified_package, pack_package_dir};
        let (archive, digest) = pack_package_dir(source)?;
        extract_verified_package(&archive, None, None, None, Some(&digest))?
    };
    let coordinate = format!("{}/{}@{}", stage.group(), stage.name(), stage.version());
    let settings = crate::commands::secrets::admitted_settings()?;
    let t = crate::commands::tg::open_spot_transport(&settings, offline)
        .context(vibe_publish::PublishError::AnchorBaselineUnavailable)?;
    crate::commands::tg_auth::ensure_for_command(&settings, spot.account.as_deref(), t.as_ref())
        .context(vibe_publish::PublishError::AnchorBaselineUnavailable)?;
    let c = SpotCatalogClient::open(reg, &settings, t.clone(), offline, None)
        .map_err(|_| vibe_publish::PublishError::AnchorBaselineUnavailable)?;
    let comparison = match spot_compat::check(&c, stage.root(), args.allow_breaking_anchors) {
        Ok(comparison) => comparison,
        Err(err) => {
            if ctx.is_json()
                && let Some(vibe_publish::PublishError::AnchorBreaking(report)) = err.downcast_ref()
            {
                ctx.emit_json(&serde_json::json!({"anchor_compat":report}))?;
            }
            return Err(err);
        }
    };
    let note =
        crate::commands::tg_message::load(args.message.as_deref(), args.message_file.as_deref())?;
    let description = note
        .as_ref()
        .map(|n| n.text.as_str())
        .or(args.description.as_deref());
    let entities = note.as_ref().map(|n| n.entities.as_slice());
    if let Some(path) = &args.cover {
        crate::commands::tg_message::validate_image_file(path, spot.carrier.is_some())?;
    }
    if args.dry_run {
        package_caption(&coordinate, description, entities)?;
        if ctx.is_json() {
            let mut report = serde_json::json!({"dry_run":true,"registry":reg.name,"repo_id":repo,"group":stage.group(),"name":stage.name(),"version":stage.version()});
            if let Some(comparison) = comparison {
                report["anchor_compat"] = serde_json::to_value(comparison)?;
            }
            return ctx.emit_json(&report);
        }
        let mut fields = vec![
            (tr("Repository", "Репозиторий"), reg.name.clone()),
            (tr("Package", "Пакет"), coordinate),
        ];
        if let Some(comparison) = comparison {
            fields.push(("anchor_compat", comparison.text()));
        }
        ui::done(
            ctx,
            tr("Publication preview", "Предпросмотр публикации"),
            &fields,
        );
        return Ok(());
    }
    let target = c.repo_context();
    let torrent = crate::commands::tg_spot::torrent::publish_target(&settings, reg, None)?;
    let o = publish_with_repo_label(
        &c.account,
        &c.storage,
        &c.key,
        &PublishPackageRequest {
            torrent: torrent.clone(),
            replace: args.replace,
            delete_old: args.delete_old,
            filename: args.filename.clone(),
            new_meta: args.new_meta,
            zip: args.zip,
            repo_id: c.repo_id.clone(),
            peer_id: c.peer.id,
            package_dir: stage.root().into(),
            custom_cover_png: args.cover.clone(),
            description: description.map(str::to_owned),
            max_chunk_plaintext: 1024 * 1024,
            op_id: None,
            presentation_only_update: false,
        },
        entities,
        offline,
        t.as_ref(),
        Some(&target),
    )?;
    let torrent = crate::commands::tg_spot::torrent::publication(
        &settings,
        torrent.as_ref(),
        &c.repo_id,
        &o,
    )?;
    if ctx.is_json() {
        let mut report = serde_json::json!({"dry_run":false,"registry":reg.name,"group":o.group,"name":o.name,"version":o.version,"content_sha256":o.content_sha256,"replaced":o.replaced_existing,"deleted_old_msg_ids":o.deleted_old_msg_ids,"old_delete_error":o.old_delete_error,"generation":o.meta_generation,"meta_reused":o.meta_reused,"meta_msg_id":o.meta_msg_id});
        if let Some(comparison) = comparison {
            report["anchor_compat"] = serde_json::to_value(comparison)?;
        }
        crate::commands::tg_spot::torrent::json_fields(&mut report, torrent.as_ref());
        ctx.emit_json(&report)
    } else {
        let mut fields = vec![
            ("META", ui::meta_status(o.meta_generation, o.meta_reused)),
            (tr("Repository", "Репозиторий"), reg.name.clone()),
            (
                tr("Package", "Пакет"),
                format!("{}/{}@{}", o.group, o.name, o.version),
            ),
        ];
        if let Some(chat) = target.chat {
            fields.insert(2, (tr("Channel", "Канал"), chat));
        }
        crate::commands::tg_spot::torrent::human_fields(&mut fields, torrent.as_ref());
        if let Some(comparison) = comparison {
            fields.push(("anchor_compat", comparison.text()));
        }
        ui::replacement_fields(&mut fields, &o);
        ui::done(ctx, tr("Package published", "Пакет опубликован"), &fields);
        Ok(())
    }
}
