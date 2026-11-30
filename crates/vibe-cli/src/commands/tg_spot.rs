//! Implementation of `vibe tg spot` repository and package-buffer CLI commands
//! (`PROP-080#UI-CREATE`, `#UI-REPO`, `#UI-BUFFER`, `#UI-PACKAGE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-080#UI-REPO");

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::Serialize;
use vibe_core::GlobalRegistryConfig;
use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_registry::spot::accounts::AccountManager;
use vibe_registry::spot::catalog::{
    SpotCatalogClient, materialize_verified_package, scan_history_window,
};
use vibe_registry::spot::manager::{
    DestructiveChatConfirmation, SpotRepoLocalPatch, buffer_publish_package,
    buffer_remove_from_index, create_and_enroll_spot_repo, delete_remote_spot_chat,
    disable_spot_on_shared_chat, forget_spot_repo_local, import_spot_repo, list_spot_repos,
    project_package_buffer, update_spot_local_entry,
};
use vibe_registry::spot::peers::{JoinConsentPrompt, SpotPeerError};
use vibe_registry::spot::publish::{CreateRepoRequest, PublishPackageRequest};
use vibe_registry::spot::transport::{PeerId, PeerKind};

use crate::cli::{SpotPeerKindArg, TgSpotPkgSubcommand, TgSpotSubcommand};
use crate::commands::tg::{StdinLoginPrompt, ensure_confirmed, open_spot_transport};
use crate::output;

fn map_peer_kind(kind: SpotPeerKindArg) -> PeerKind {
    match kind {
        SpotPeerKindArg::PublicChannel => PeerKind::PublicChannel,
        SpotPeerKindArg::PrivateChannel => PeerKind::PrivateChannel,
        SpotPeerKindArg::Supergroup => PeerKind::Supergroup,
        SpotPeerKindArg::BasicGroup => PeerKind::BasicGroup,
    }
}

struct CliJoinConsent {
    auto_yes: bool,
}

impl JoinConsentPrompt for CliJoinConsent {
    fn confirm_join(&mut self, title: &str, kind: PeerKind) -> Result<bool, SpotPeerError> {
        if self.auto_yes {
            return Ok(true);
        }
        eprint!("Join Telegram {kind:?} `{title}`? [y/N]: ");
        let _ = io::stderr().flush();
        let mut line = String::new();
        let n = io::stdin()
            .read_line(&mut line)
            .map_err(|_| SpotPeerError::JoinCancelled)?;
        if n == 0 {
            return Ok(false);
        }
        Ok(matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "y" | "yes"
        ))
    }
}

fn load_spot_registry_section(reg_path: &Path, name: &str) -> Result<RegistrySection> {
    if !reg_path.is_file() {
        bail!(
            "Spot repository `{name}` not found (no {})",
            reg_path.display()
        );
    }
    let cfg = GlobalRegistryConfig::load_from(reg_path)?;
    cfg.registries
        .into_iter()
        .find(|r| r.name == name && r.r#type == Some(RegistryType::Spot))
        .ok_or_else(|| anyhow::anyhow!("Spot repository `{name}` not found in registry.toml"))
}

pub(crate) fn run_spot_repo_cmd(
    ctx: &output::Context,
    settings: &Path,
    cmd: TgSpotSubcommand,
    offline: bool,
) -> Result<()> {
    let reg_path = settings.join("registry.toml");
    match cmd {
        TgSpotSubcommand::List => run_list(ctx, &reg_path),
        TgSpotSubcommand::Create {
            name,
            kind,
            title,
            about,
            account,
            export_access,
            op_id,
        } => run_create(
            ctx,
            settings,
            &reg_path,
            name,
            kind,
            title,
            about,
            account.as_deref(),
            export_access,
            op_id,
            offline,
        ),
        TgSpotSubcommand::Import {
            name,
            access_file,
            account,
            yes,
        } => run_import(
            ctx,
            settings,
            &reg_path,
            &name,
            &access_file,
            account.as_deref(),
            yes,
            offline,
        ),
        TgSpotSubcommand::SetDepth { name, depth } => run_set_depth(ctx, &reg_path, &name, depth),
        TgSpotSubcommand::Forget { name } => run_forget(ctx, &reg_path, &name),
        TgSpotSubcommand::Disable { name, yes } => {
            run_disable(ctx, settings, &reg_path, &name, yes, offline)
        }
        TgSpotSubcommand::DeleteRemote { name, confirm_peer } => {
            run_delete_remote(ctx, settings, &reg_path, &name, &confirm_peer, offline)
        }
        TgSpotSubcommand::Pkg(pkg) => run_pkg_cmd(ctx, settings, &reg_path, pkg.command, offline),
    }
}

fn run_list(ctx: &output::Context, reg_path: &Path) -> Result<()> {
    let repos = list_spot_repos(reg_path)?;
    if ctx.is_json() {
        ctx.emit_json(&repos)?;
        return Ok(());
    }
    if repos.is_empty() {
        println!("No Spot repositories configured in {}.", reg_path.display());
        return Ok(());
    }
    for repo in &repos {
        let depth_label = match repo.depth {
            None => "20 (default)".to_string(),
            Some(0) => "0 (all)".to_string(),
            Some(n) => n.to_string(),
        };
        println!(
            "- {} [enabled={}, depth={}, account={}, supported={}]",
            repo.name,
            repo.enabled,
            depth_label,
            repo.account.as_deref().unwrap_or("default"),
            repo.route_supported
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_create(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    name: String,
    kind: SpotPeerKindArg,
    title: String,
    about: String,
    account: Option<&str>,
    export_access: Option<PathBuf>,
    op_id: Option<String>,
    offline: bool,
) -> Result<()> {
    let transport = open_spot_transport(settings, offline)?;
    let accounts = AccountManager::from_settings_dir(settings);
    let mut prompt = StdinLoginPrompt::new();
    let req = CreateRepoRequest {
        alias: name,
        kind: map_peer_kind(kind),
        title,
        initial_about: about,
        repo_id: None,
        op_id,
        export_access_to: export_access,
    };
    let report = create_and_enroll_spot_repo(
        &accounts,
        reg_path,
        &req,
        account,
        true,
        &mut prompt,
        offline,
        transport.as_ref(),
    )?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct CreateJson {
            name: String,
            repo_id: String,
            peer_id: String,
            peer_kind: PeerKind,
            exported_access_path: Option<String>,
        }
        ctx.emit_json(&CreateJson {
            name: report.registry_entry.name,
            repo_id: report.repo_id,
            peer_id: report.peer.id.0,
            peer_kind: report.peer.kind,
            exported_access_path: report.exported_access_path.map(|p| p.display().to_string()),
        })?;
        return Ok(());
    }
    println!(
        "Created Spot repository `{}` (repo_id={}, peer_id={}, kind={:?}).",
        report.registry_entry.name, report.repo_id, report.peer.id.0, report.peer.kind
    );
    if let Some(path) = report.exported_access_path {
        println!("Exported 0o600 access file: {}", path.display());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_import(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    name: &str,
    access_file: &Path,
    account: Option<&str>,
    yes: bool,
    offline: bool,
) -> Result<()> {
    let transport = open_spot_transport(settings, offline)?;
    let accounts = AccountManager::from_settings_dir(settings);
    let mut login_prompt = StdinLoginPrompt::new();
    let mut consent = CliJoinConsent { auto_yes: yes };
    let summary = import_spot_repo(
        &accounts,
        reg_path,
        name,
        access_file,
        account,
        true,
        &mut login_prompt,
        &mut consent,
        offline,
        transport.as_ref(),
    )?;
    if ctx.is_json() {
        ctx.emit_json(&summary)?;
        return Ok(());
    }
    println!(
        "Imported Spot repository `{}` (repo_id={}, depth={}).",
        summary.name,
        summary.repo_id.as_deref().unwrap_or("unknown"),
        summary
            .depth
            .map(|d| d.to_string())
            .unwrap_or_else(|| "20 (default)".into())
    );
    Ok(())
}

fn run_set_depth(ctx: &output::Context, reg_path: &Path, name: &str, depth: u32) -> Result<()> {
    let updated = update_spot_local_entry(
        reg_path,
        name,
        &SpotRepoLocalPatch {
            depth: Some(Some(depth)),
            ..Default::default()
        },
    )?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct DepthJson {
            name: String,
            depth: u32,
        }
        ctx.emit_json(&DepthJson {
            name: updated.name,
            depth,
        })?;
        return Ok(());
    }
    println!(
        "Updated Spot repository `{}` depth to {depth}.",
        updated.name
    );
    Ok(())
}

fn run_forget(ctx: &output::Context, reg_path: &Path, name: &str) -> Result<()> {
    let removed = forget_spot_repo_local(reg_path, name)?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct ForgetJson {
            name: String,
            removed: bool,
        }
        ctx.emit_json(&ForgetJson {
            name: name.to_string(),
            removed,
        })?;
        return Ok(());
    }
    if removed {
        println!("Forgot local Spot repository `{name}` without contacting Telegram.");
    } else {
        println!("Spot repository `{name}` was not found in local configuration.");
    }
    Ok(())
}

fn run_disable(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    name: &str,
    yes: bool,
    offline: bool,
) -> Result<()> {
    ensure_confirmed(
        ctx,
        yes,
        &format!(
            "Strip the [vibe-spot:v1 ...] head pointer from Telegram chat for `{name}` (retains posts and chat)?"
        ),
    )?;
    let reg = load_spot_registry_section(reg_path, name)?;
    let transport = open_spot_transport(settings, offline)?;
    let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
    let updated = disable_spot_on_shared_chat(
        &client.account,
        &client.peer.id,
        offline,
        transport.as_ref(),
    )?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct DisableJson {
            name: String,
            peer_id: String,
            remaining_about: String,
        }
        ctx.emit_json(&DisableJson {
            name: name.to_string(),
            peer_id: updated.id.0,
            remaining_about: updated.about,
        })?;
        return Ok(());
    }
    println!(
        "Disabled Spot head pointer on Telegram peer `{}` (posts and chat preserved).",
        updated.id.0
    );
    Ok(())
}

fn run_delete_remote(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    name: &str,
    confirm_peer: &str,
    offline: bool,
) -> Result<()> {
    let reg = load_spot_registry_section(reg_path, name)?;
    let transport = open_spot_transport(settings, offline)?;
    let client = SpotCatalogClient::open(&reg, settings, transport.clone(), offline, None)?;
    let confirmation = DestructiveChatConfirmation {
        target_peer_id: PeerId(confirm_peer.to_string()),
        acknowledged_consequences: true,
    };
    delete_remote_spot_chat(
        &client.account,
        &client.peer.id,
        &confirmation,
        offline,
        transport.as_ref(),
    )?;
    if ctx.is_json() {
        #[derive(Serialize)]
        struct DeleteRemoteJson {
            name: String,
            deleted_peer_id: String,
        }
        ctx.emit_json(&DeleteRemoteJson {
            name: name.to_string(),
            deleted_peer_id: client.peer.id.0,
        })?;
        return Ok(());
    }
    println!(
        "Deleted remote Telegram peer `{}` for Spot repository `{name}`.",
        client.peer.id.0
    );
    Ok(())
}

fn run_pkg_cmd(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    cmd: TgSpotPkgSubcommand,
    offline: bool,
) -> Result<()> {
    match cmd {
        TgSpotPkgSubcommand::List { repo } => {
            let reg = load_spot_registry_section(reg_path, &repo)?;
            let transport = open_spot_transport(settings, offline)?;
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
