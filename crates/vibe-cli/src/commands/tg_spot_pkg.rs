//! Spot package commands.
use super::*;
pub(super) fn run_pkg_cmd(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    cmd: TgSpotPkgSubcommand,
    offline: bool,
) -> Result<()> {
    match cmd {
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
            println!(
                "Spot `{}` (account={}, depth={}, scanned={}, discovered={}, full_index={}, status={:?})",
                proj.repo_name,
                proj.account_alias,
                proj.configured_depth
                    .map(|d| d.to_string())
                    .unwrap_or_else(|| "20 (default)".into()),
                proj.scanned_message_count,
                proj.discovered_version_count,
                proj.full_index_version_count
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "unavailable".into()),
                proj.history_status
            );
            for row in &proj.rows {
                println!(
                    "- {}/{}@{} [status={:?}, installable={}, parts={}/{}, sha256={}]",
                    row.group.as_deref().unwrap_or("?"),
                    row.name.as_deref().unwrap_or("?"),
                    row.version.as_deref().unwrap_or("?"),
                    row.status,
                    row.installable,
                    row.evidenced_part_indices.len(),
                    row.expected_parts,
                    row.content_sha256.as_deref().unwrap_or("-")
                );
            }
            Ok(())
        }
        TgSpotPkgSubcommand::Publish {
            repo,
            package_dir,
            cover,
            description,
        } => {
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                transport.as_ref(),
            )?;
            let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
            let req = PublishPackageRequest {
                repo_id: client.repo_id.clone(),
                peer_id: client.peer.id.clone(),
                package_dir,
                custom_cover_png: cover,
                description,
                max_chunk_plaintext: 1024 * 1024,
                op_id: None,
                presentation_only_update: false,
            };
            let outcome = buffer_publish_package(
                &client.account,
                &client.storage,
                &client.key,
                &req,
                offline,
                transport.as_ref(),
            )?;
            if ctx.is_json() {
                ctx.emit_json(&serde_json::json!({
                    "repo": repo,
                    "pub_id": outcome.pub_id,
                    "group": outcome.group,
                    "name": outcome.name,
                    "version": outcome.version,
                    "parts": outcome.part_msg_ids.len(),
                    "meta_generation": outcome.meta_generation,
                    "content_sha256": outcome.content_sha256,
                }))?;
                return Ok(());
            }
            println!(
                "Published `{}/{}@{}` to `{repo}` (pub_id={}, parts={}, meta_gen={}, content_sha256={}).",
                outcome.group,
                outcome.name,
                outcome.version,
                outcome.pub_id,
                outcome.part_msg_ids.len(),
                outcome.meta_generation,
                outcome.content_sha256
            );
            Ok(())
        }
        TgSpotPkgSubcommand::Remove {
            repo,
            group,
            name,
            version,
        } => {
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
                &group,
                &name,
                &version,
                true,
                offline,
                transport.as_ref(),
            )?;
            if ctx.is_json() {
                ctx.emit_json(&serde_json::json!({
                    "repo": repo,
                    "group": group,
                    "name": name,
                    "version": version,
                    "meta_generation": report.meta_generation,
                    "meta_doc_sha256": report.meta_doc_sha256,
                }))?;
                return Ok(());
            }
            println!(
                "Removed `{group}/{name}@{version}` from `{repo}` META index (meta_gen={}); Telegram posts were not physically deleted.",
                report.meta_generation
            );
            Ok(())
        }
        TgSpotPkgSubcommand::Install {
            repo,
            group,
            name,
            version,
            dest_dir,
        } => {
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                transport.as_ref(),
            )?;
            let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
            let fetched = client.fetch_package_default(&group, &name, &version, None)?;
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
            println!(
                "Installed `{group}/{name}@{version}` from `{repo}` into {} (files={}, from_cache={}, content_sha256={}).",
                dest_dir.display(),
                materialized.file_count,
                fetched.from_cache,
                materialized.content_sha256
            );
            Ok(())
        }
    }
}

#[path = "tg_spot_pkg_ops.rs"]
mod extra;
