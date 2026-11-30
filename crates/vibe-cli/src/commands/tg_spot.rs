//! Implementation of `vibe tg spot` repository and package-buffer CLI commands
//! (`PROP-088#UI-CREATE`, `#UI-REPO`, `#UI-BUFFER`, `#UI-PACKAGE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO");

use crate::commands::{tg_i18n::tr, tg_ui as ui};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::Serialize;
use vibe_core::GlobalRegistryConfig;
use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_registry::spot::catalog::{
    SpotCatalogClient, materialize_verified_package, scan_history_window,
};
use vibe_registry::spot::manager::{
    DestructiveChatConfirmation, SpotRepoLocalPatch, buffer_remove_from_index,
    create_and_enroll_spot_repo, delete_remote_spot_chat, disable_spot_on_shared_chat,
    forget_spot_repo_local, import_spot_repo_from_source, list_spot_repos, project_package_buffer,
    update_spot_local_entry,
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
        crate::commands::tg_progress::input(|| {
            if self.auto_yes {
                return Ok(true);
            }
            if super::tg_prompts::interactive() {
                return Ok(super::tg_prompts::confirm(&format!(
                    "{} {kind:?} `{title}`?",
                    tr("Join Telegram", "Вступить в чат Telegram")
                )));
            }
            eprint!(
                "{} {kind:?} `{title}`? {}",
                tr("Join Telegram", "Вступить в чат Telegram"),
                tr("[y/N]: ", "[д/Н]: ")
            );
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
                "y" | "yes" | "д" | "да"
            ))
        })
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
        TgSpotSubcommand::Add {
            name,
            chat_link,
            account,
            yes,
        } => {
            let transport = open_spot_transport(settings, offline)?;
            crate::commands::tg_auth::ensure_for_command(
                settings,
                account.as_deref(),
                transport.as_ref(),
            )?;
            let entry = vibe_registry::spot::manager::add_plain_spot_repo_by_link(
                &crate::commands::tg::account_manager(settings),
                &reg_path,
                &name,
                &chat_link,
                account.as_deref(),
                true,
                &mut StdinLoginPrompt::new(),
                &mut CliJoinConsent { auto_yes: yes },
                offline,
                transport.as_ref(),
            )?;
            if ctx.is_json() {
                ctx.emit_json(&serde_json::json!({"name":entry.name,"plain":true}))
            } else {
                ui::done(
                    ctx,
                    tr(
                        "Plain Spot repository added",
                        "Добавлен репозиторий Spot без шифрования",
                    ),
                    &[(tr("Repository", "Репозиторий"), entry.name.clone())],
                );
                Ok(())
            }
        }
        TgSpotSubcommand::Create {
            handle,
            name,
            kind,
            title,
            about,
            account,
            plain,
            export_access,
            op_id,
        } => run_create(
            ctx,
            settings,
            &reg_path,
            name,
            kind,
            handle,
            title,
            about,
            account.as_deref(),
            plain,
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
        cmd @ (TgSpotSubcommand::Init { .. }
        | TgSpotSubcommand::ExportAccess { .. }
        | TgSpotSubcommand::Enable { .. }
        | TgSpotSubcommand::LocalDisable { .. }
        | TgSpotSubcommand::SetAccount { .. }
        | TgSpotSubcommand::SetMeta { .. }
        | TgSpotSubcommand::Recover { .. }) => ops::run(ctx, settings, &reg_path, cmd, offline),
        TgSpotSubcommand::Pkg(pkg) => run_pkg_cmd(ctx, settings, &reg_path, pkg.command, offline),
    }
}

fn run_list(ctx: &output::Context, reg_path: &Path) -> Result<()> {
    let repos = list_spot_repos(reg_path)?;
    if ctx.is_json() {
        ctx.emit_json(&repos)?;
        return Ok(());
    }
    ui::repos(ctx, &repos);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_create(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    name: String,
    kind: Option<SpotPeerKindArg>,
    handle: Option<String>,
    title: String,
    about: String,
    account: Option<&str>,
    plain: bool,
    export_access: Option<PathBuf>,
    op_id: Option<String>,
    offline: bool,
) -> Result<()> {
    let handle = handle.map(|h| h.trim().trim_start_matches('@').to_owned());
    let kind = match (kind, handle.as_deref()) {
        (Some(k), Some(_)) if !matches!(k, SpotPeerKindArg::PublicChannel) => {
            bail!(
                "{}",
                tr(
                    "--handle creates a public t.me/<handle> link and cannot be combined with private chats; use --kind public-channel or omit --kind",
                    "--handle задаёт публичную ссылку t.me/<handle> и несовместим с закрытым чатом; укажите --kind public-channel или опустите --kind"
                )
            );
        }
        (Some(k), _) => k,
        (None, Some(_)) => SpotPeerKindArg::PublicChannel,
        (None, None) => SpotPeerKindArg::PrivateChannel,
    };
    if let Some(u) = &handle
        && !vibe_registry::spot::transport::valid_channel_username(u)
    {
        bail!(
            "{}",
            tr(
                "invalid --handle: expected 5-32 ASCII letters, digits, or '_', starting with a letter",
                "Некорректный --handle: нужно 5–32 латинских буквы, цифры или «_», начиная с буквы"
            )
        );
    }
    let transport = open_spot_transport(settings, offline)?;
    let accounts = crate::commands::tg::account_manager(settings);
    crate::commands::tg_auth::ensure_for_command(settings, account, transport.as_ref())?;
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
    let create = if plain {
        vibe_registry::spot::manager::create_plain_spot_repo
    } else {
        create_and_enroll_spot_repo
    };
    let mut report = create(
        &accounts,
        reg_path,
        &req,
        account,
        true,
        &mut prompt,
        offline,
        transport.as_ref(),
    )?;
    if let Some(u) = handle {
        let pinned = accounts.resolve_account_for_op(account)?;
        report.peer = transport
            .set_channel_username(&pinned.session, &report.peer.id, &u)
            .map_err(|err| format_handle_error(&req.alias, &u, err))?;
        if plain {
            update_spot_local_entry(
                reg_path,
                &req.alias,
                &SpotRepoLocalPatch {
                    registry: Some(vibe_core::spot::SpotEndpointDecl {
                        r#type: Some(vibe_core::spot::SpotTransportKind::Telegram),
                        url: Some(format!("https://t.me/{}", u.to_ascii_lowercase())),
                    }),
                    ..Default::default()
                },
            )?;
        }
    } else if req.kind == PeerKind::PublicChannel && !ctx.is_json() {
        ctx.block_err(&crate::output::language::hint(tr(
            "Telegram channels remain private until a public --handle is assigned.",
            "Канал Telegram остаётся закрытым, пока вы не зададите публичный --handle.",
        )));
    }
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
    let mut fields = vec![
        (tr("Repository", "Репозиторий"), report.registry_entry.name),
        ("ID", report.repo_id),
        (tr("Peer", "Чат"), report.peer.id.0),
    ];
    if let Some(p) = report.exported_access_path {
        fields.push((tr("Access file", "Файл доступа"), p.display().to_string()))
    }
    ui::done(
        ctx,
        tr("Spot repository created", "Репозиторий Spot создан"),
        &fields,
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_import(
    ctx: &output::Context,
    settings: &Path,
    reg_path: &Path,
    name: &str,
    access_file: &str,
    account: Option<&str>,
    yes: bool,
    offline: bool,
) -> Result<()> {
    let transport = open_spot_transport(settings, offline)?;
    let accounts = crate::commands::tg::account_manager(settings);
    crate::commands::tg_auth::ensure_for_command(settings, account, transport.as_ref())?;
    let mut login_prompt = StdinLoginPrompt::new();
    let mut consent = CliJoinConsent { auto_yes: yes };
    let summary = import_spot_repo_from_source(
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
    ui::done(
        ctx,
        tr("Spot repository imported", "Репозиторий Spot импортирован"),
        &[
            (tr("Repository", "Репозиторий"), summary.name),
            ("ID", summary.repo_id.unwrap_or_default()),
            (
                tr("Depth", "Глубина"),
                summary.depth.unwrap_or(20).to_string(),
            ),
        ],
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
    ui::done(
        ctx,
        tr("History depth changed", "Глубина истории изменена"),
        &[
            (tr("Repository", "Репозиторий"), updated.name),
            (tr("Depth", "Глубина"), depth.to_string()),
        ],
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
        ui::done(
            ctx,
            tr(
                "Local repository removed; Telegram was not contacted",
                "Локальный репозиторий удалён без обращения к Telegram",
            ),
            &[(tr("Repository", "Репозиторий"), name.into())],
        );
    } else {
        ui::done(
            ctx,
            tr("Repository not configured", "Репозиторий не настроен"),
            &[(tr("Repository", "Репозиторий"), name.into())],
        );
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
            "{} `{name}`?",
            tr(
                "Remove Spot marker without deleting posts and chat for",
                "Убрать метку Spot, сохранив чат и сообщения репозитория"
            )
        ),
    )?;
    let reg = load_spot_registry_section(reg_path, name)?;
    let transport = open_spot_transport(settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(
        settings,
        reg.spot.as_ref().and_then(|s| s.account.as_deref()),
        transport.as_ref(),
    )?;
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
    ui::done(
        ctx,
        tr(
            "Spot disabled; posts and chat preserved",
            "Spot отключён; сообщения и чат сохранены",
        ),
        &[(tr("Peer", "Чат"), updated.id.0)],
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
    crate::commands::tg_auth::ensure_for_command(
        settings,
        reg.spot.as_ref().and_then(|s| s.account.as_deref()),
        transport.as_ref(),
    )?;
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
    ui::done(
        ctx,
        tr("Remote Telegram chat deleted", "Чат удалён из Telegram"),
        &[
            (tr("Repository", "Репозиторий"), name.into()),
            (tr("Peer", "Чат"), client.peer.id.0),
        ],
    );
    Ok(())
}

fn format_handle_error(
    alias: &str,
    handle: &str,
    err: vibe_registry::spot::transport::TelegramError,
) -> anyhow::Error {
    let text = err.to_string();
    let detail = if text.contains("USERNAME_OCCUPIED")
        || text.contains("USERNAME_PURCHASE_AVAILABLE")
    {
        tr(
            "the public handle is already taken in Telegram; choose another --handle",
            "этот публичный адрес уже занят в Telegram; выберите другой --handle",
        )
    } else if text.contains("CHANNELS_ADMIN_PUBLIC_TOO_MUCH") || text.contains("USERNAMES_TOO_MUCH")
    {
        tr(
            "this Telegram account has reached Telegram's limit of public channels/handles",
            "у этой учётной записи достигнут лимит Telegram на число публичных каналов/адресов",
        )
    } else {
        &text
    };
    anyhow::anyhow!(
        "{} `@{handle}`: {detail}. {} `{alias}`.",
        tr(
            "Channel was created, but assigning public handle failed for",
            "Канал создан, но не удалось назначить публичный адрес"
        ),
        tr(
            "The private channel is already enrolled locally as",
            "Закрытый канал уже записан локально как"
        )
    )
}

#[path = "tg_spot_pkg.rs"]
mod pkg;
use pkg::run_pkg_cmd;

#[path = "tg_spot_ops.rs"]
mod ops;
