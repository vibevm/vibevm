//! Spot package commands.
use super::*;
use vibe_registry::spot::progress::{self, Phase};

pub(super) fn run_pkg_cmd(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    cmd: TgSpotPkgSubcommand,
    offline: bool,
) -> Result<()> {
    match cmd {
        TgSpotPkgSubcommand::EditMessage {
            repo,
            coordinate,
            message,
            message_file,
        } => {
            let (group, name, version) = parse_coordinate(&coordinate)?;
            let note =
                crate::commands::tg_message::load(message.as_deref(), message_file.as_deref())?
                    .ok_or_else(|| anyhow::anyhow!("--message or --message-file required"))?;
            let (client, t) = super::ops::client(settings, reg_path, &repo, offline)?;
            let id = vibe_registry::spot::manager::edit_package_caption(
                &client,
                group,
                name,
                version,
                &note,
                t.as_ref(),
            )?;
            if ctx.is_json() {
                return ctx.emit_json(&serde_json::json!({"repo":repo,"group":group,"name":name,"version":version,"message_id":id}));
            }
            let mut fields = vec![
                (tr("Repository", "Репозиторий"), repo),
                (tr("Package", "Пакет"), format!("{group}/{name}@{version}")),
                (tr("Message", "Сообщение"), format!("#{id}")),
            ];
            if let Some(chat) = client.chat_label() {
                fields.insert(1, (tr("Channel", "Канал"), chat));
            }
            ui::done(
                ctx,
                tr("Post caption updated", "Подпись сообщения обновлена"),
                &fields,
            );
            Ok(())
        }
        cmd @ (TgSpotPkgSubcommand::DeleteMessages { .. }
        | TgSpotPkgSubcommand::UpdateMeta { .. }
        | TgSpotPkgSubcommand::AddRedirect { .. }) => {
            extra::run(ctx, settings, reg_path, cmd, offline)
        }
        TgSpotPkgSubcommand::List { repo } => {
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                transport.as_ref(),
            )?;
            let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
            let head = client.resolve_head(None).ok();
            if !offline {
                progress::emit(Phase::ScanHistory {
                    repo: progress::safe_label(&reg.name),
                    chat: client.chat_label(),
                });
            }
            let window = scan_history_window(
                &client.account,
                &client.peer.id,
                client.configured_depth,
                50,
                false,
                None,
                Some(&client.storage),
                offline,
                transport.as_ref(),
            )?;
            let proj = project_package_buffer(
                &repo,
                &client.account,
                &client.peer.id,
                &client.repo_id,
                &window,
                head.as_ref(),
                (!offline).then_some(transport.as_ref()),
            )?;
            if ctx.is_json() {
                ctx.emit_json(&proj)?;
                return Ok(());
            }
            ui::packages(ctx, &proj);
            Ok(())
        }
        TgSpotPkgSubcommand::Publish {
            tracker,
            replace,
            delete_old,
            filename,
            new_meta,
            zip,
            repo,
            package_dirs,
            delay_min_ms,
            delay_max_ms,
            message,
            message_file,
            cover,
            description,
        } => {
            if let Some(url) = tracker.as_deref() {
                crate::commands::torrent_output::validate_tracker(url)?;
                if package_dirs.len() > 1 {
                    bail!("--tracker requires one package per operation");
                }
            }
            if package_dirs.len() > 1 {
                let reg = load_spot_registry_section(reg_path, &repo)?;
                if vibe_registry::spot::publish::TorrentPublishTarget::from_endpoint(
                    settings,
                    &reg.name,
                    reg.spot.as_ref().and_then(|s| s.data.as_ref()),
                )?
                .is_some()
                {
                    anyhow::bail!(
                        "BitTorrent publication currently requires one package per operation"
                    );
                }
                let items = batch::shared_items(
                    package_dirs,
                    filename,
                    cover,
                    description,
                    message,
                    message_file,
                    replace,
                    delete_old,
                    zip,
                )?;
                return batch::run(
                    ctx,
                    settings,
                    reg_path,
                    repo,
                    items,
                    new_meta,
                    delay_min_ms,
                    delay_max_ms,
                    offline,
                );
            }
            let package_dir = package_dirs
                .into_iter()
                .next()
                .ok_or_else(|| anyhow::anyhow!("at least one package directory is required"))?;
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let torrent = super::torrent::publish_target(settings, &reg, tracker.as_deref())?;
            let manifest = vibe_core::manifest::Manifest::read(package_dir.join("vibe.toml"))?;
            let _ = manifest.require_package()?;
            if let Some(name) = filename.as_deref() {
                vibe_registry::spot::wire::validate_spot_filename(name)?;
            }
            let note =
                crate::commands::tg_message::load(message.as_deref(), message_file.as_deref())?;
            if let Some(path) = cover.as_deref() {
                let is_raw = reg.spot.as_ref().and_then(|s| s.carrier).is_some();
                crate::commands::tg_message::validate_image_file(path, is_raw)?;
            }
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                transport.as_ref(),
            )?;
            let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
            let req = PublishPackageRequest {
                torrent,
                replace,
                delete_old,
                filename,
                new_meta,
                zip,
                repo_id: client.repo_id.clone(),
                peer_id: client.peer.id.clone(),
                package_dir,
                custom_cover_png: cover,
                description: note.as_ref().map(|n| n.text.clone()).or(description),
                max_chunk_plaintext: 1024 * 1024,
                op_id: None,
                presentation_only_update: false,
            };
            let outcome = vibe_registry::spot::publish::publish_with_repo_label(
                &client.account,
                &client.storage,
                &client.key,
                &req,
                note.as_ref().map(|n| n.entities.as_slice()),
                offline,
                transport.as_ref(),
                Some(&client.repo_context()),
            )?;
            let torrent = super::torrent::publication(
                settings,
                req.torrent.as_ref(),
                &req.repo_id,
                &outcome,
            )?;
            if ctx.is_json() {
                let mut report = serde_json::json!({
                    "repo": repo,
                    "pub_id": outcome.pub_id,
                    "group": outcome.group,
                    "name": outcome.name,
                    "version": outcome.version,
                    "replaced":outcome.replaced_existing,"deleted_old_msg_ids":outcome.deleted_old_msg_ids,"old_delete_error":outcome.old_delete_error,
                    "parts": outcome.part_msg_ids.len(),
                    "meta_generation": outcome.meta_generation,"meta_reused":outcome.meta_reused,"meta_msg_id":outcome.meta_msg_id,
                    "content_sha256": outcome.content_sha256,
                });
                super::torrent::json_fields(&mut report, torrent.as_ref());
                ctx.emit_json(&report)?;
                return Ok(());
            }
            let mut fields = vec![
                (
                    "META",
                    crate::commands::tg_ui::meta_status(
                        outcome.meta_generation,
                        outcome.meta_reused,
                    ),
                ),
                (tr("Repository", "Репозиторий"), repo.clone()),
                (
                    tr("Package", "Пакет"),
                    format!("{}/{}@{}", outcome.group, outcome.name, outcome.version),
                ),
                (tr("Parts", "Части"), outcome.part_msg_ids.len().to_string()),
                ("SHA-256", outcome.content_sha256.clone()),
            ];
            if let Some(chat) = client.chat_label() {
                fields.insert(2, (tr("Channel", "Канал"), chat));
            }
            super::torrent::human_fields(&mut fields, torrent.as_ref());
            ui::replacement_fields(&mut fields, &outcome);
            ui::done(ctx, tr("Package published", "Пакет опубликован"), &fields);
            Ok(())
        }
        TgSpotPkgSubcommand::PublishBatch {
            repo,
            batch_file,
            delay_min_ms,
            delay_max_ms,
            new_meta,
        } => {
            let items = batch::load_items(&batch_file)?;
            batch::run(
                ctx,
                settings,
                reg_path,
                repo,
                items,
                new_meta,
                delay_min_ms,
                delay_max_ms,
                offline,
            )
        }
        TgSpotPkgSubcommand::Remove {
            new_meta,
            repo,
            coordinate,
        } => {
            let (group, name, version) = parse_coordinate(&coordinate)?;
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                transport.as_ref(),
            )?;
            let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
            let report = buffer_remove_from_index(
                &client.account,
                &client.storage,
                &client.peer.id,
                &client.repo_id,
                &client.key,
                group,
                name,
                version,
                true,
                new_meta,
                offline,
                transport.as_ref(),
            )?;
            if ctx.is_json() {
                ctx.emit_json(&serde_json::json!({
                    "repo": repo,
                    "group": group,
                    "name": name,
                    "version": version,
                    "meta_generation": report.meta_generation,"meta_reused":report.meta_reused,"meta_msg_id":report.meta_msg_ids.first(),
                    "meta_doc_sha256": report.meta_doc_sha256,
                }))?;
                return Ok(());
            }
            ui::done(
                ctx,
                tr(
                    "Removed from index; Telegram posts preserved",
                    "Версия удалена из индекса; сообщения сохранены",
                ),
                &[
                    (tr("Repository", "Репозиторий"), repo.clone()),
                    (tr("Package", "Пакет"), format!("{group}/{name}@{version}")),
                    (
                        "META",
                        crate::commands::tg_ui::meta_status(
                            report.meta_generation,
                            report.meta_reused,
                        ),
                    ),
                ],
            );
            Ok(())
        }
        TgSpotPkgSubcommand::Install {
            repo,
            coordinate,
            dest_dir,
        } => {
            let (group, name, version) = parse_coordinate(&coordinate)?;
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                transport.as_ref(),
            )?;
            let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
            let fetched = client.fetch_package_default(group, name, version, None)?;
            let materialized = materialize_verified_package(&fetched, &dest_dir)?;
            if ctx.is_json() {
                ctx.emit_json(&serde_json::json!({
                    "repo": repo,
                    "group": group,
                    "name": name,
                    "version": version,
                    "content_sha256": materialized.content_sha256,
                    "file_count": materialized.file_count,
                    "from_cache": fetched.from_cache,
                    "dest_dir": dest_dir.display().to_string(),
                }))?;
                return Ok(());
            }
            ui::done(
                ctx,
                tr("Package installed", "Пакет установлен"),
                &[
                    (tr("Repository", "Репозиторий"), repo.clone()),
                    (tr("Package", "Пакет"), format!("{group}/{name}@{version}")),
                    (tr("Destination", "Каталог"), dest_dir.display().to_string()),
                    ("SHA-256", materialized.content_sha256),
                ],
            );
            Ok(())
        }
    }
}

#[path = "tg_spot_pkg_batch.rs"]
mod batch;
#[path = "tg_spot_pkg_ops.rs"]
mod extra;

fn parse_coordinate(parts: &[String]) -> Result<(&str, &str, &str)> {
    if let [group, name, version] = parts {
        return Ok((group, name, version));
    }
    if let [target] = parts
        && let Some((package, version)) = target.split_once('@')
        && let Some((group, name)) = package.split_once('/')
        && !group.is_empty()
        && !name.is_empty()
        && !name.contains('/')
    {
        let version = version.strip_prefix('=').unwrap_or(version);
        if semver::Version::parse(version).is_ok() {
            return Ok((group, name, version));
        }
    }
    bail!(
        "{}",
        tr(
            "Expected <group>/<name>@<version> or <group> <name> <version>",
            "Укажите <group>/<name>@<version> или <group> <name> <version>"
        )
    )
}

#[cfg(test)]
mod coordinate_tests {
    use super::*;
    use clap::Parser;
    #[derive(Parser)]
    struct Args {
        #[command(subcommand)]
        command: TgSpotPkgSubcommand,
    }
    #[test]
    fn accepts_compact_and_legacy_coordinates() {
        for op in [
            "remove",
            "delete-messages",
            "update-meta",
            "add-redirect",
            "install",
        ] {
            for parts in [
                vec!["org.example/tool@1.2.3"],
                vec!["org.example/tool@=1.2.3"],
                vec!["org.example", "tool", "1.2.3"],
            ] {
                let mut argv = vec!["pkg", op, "repo"];
                argv.extend(parts);
                if op == "add-redirect" {
                    argv.push("https://t.me/example/42");
                }
                if op == "install" {
                    argv.extend(["--to", "dest"]);
                }
                use TgSpotPkgSubcommand::*;
                let coordinate = match Args::try_parse_from(argv).unwrap().command {
                    Remove { coordinate, .. }
                    | DeleteMessages { coordinate, .. }
                    | UpdateMeta { coordinate, .. }
                    | Install { coordinate, .. } => coordinate,
                    AddRedirect { mut coordinate, .. } => {
                        assert_eq!(coordinate.pop().as_deref(), Some("https://t.me/example/42"));
                        coordinate
                    }
                    _ => panic!("unexpected command"),
                };
                assert_eq!(
                    parse_coordinate(&coordinate).unwrap(),
                    ("org.example", "tool", "1.2.3")
                );
            }
        }
        for invalid in [
            vec!["org", "tool"],
            vec!["org/tool@x"],
            vec!["org/@1.0.0"],
            vec!["/tool@1.0.0"],
            vec!["org/tool@"],
        ] {
            assert!(
                parse_coordinate(&invalid.into_iter().map(String::from).collect::<Vec<_>>())
                    .unwrap_err()
                    .to_string()
                    .contains("<group> <name> <version>")
            );
        }
    }
}
