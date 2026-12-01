//! Repository creation and public handle assignment.
use super::*;
use vibe_registry::spot::progress::{self, Phase};
#[allow(clippy::too_many_arguments)]
pub(super) fn run_create(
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
    raw: bool,
    torrent: bool,
    tracker: Option<String>,
) -> Result<()> {
    if let Some(url) = tracker.as_deref() {
        crate::commands::torrent_output::validate_tracker(url)?;
    }
    let torrent = torrent || tracker.is_some();
    let data_transport = if torrent { "torrent" } else { "telegram" };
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
    let mut prompt = StdinLoginPrompt::for_context(ctx);
    let req = CreateRepoRequest {
        data_endpoint: torrent.then(|| vibe_core::spot::SpotEndpointDecl {
            r#type: Some(vibe_core::spot::SpotTransportKind::Torrent),
            url: tracker.clone(),
        }),
        alias: name,
        kind: map_peer_kind(kind),
        title,
        initial_about: about,
        repo_id: None,
        op_id,
        export_access_to: export_access,
    };
    let mut report = if plain || raw {
        vibe_registry::spot::manager::create_unencrypted_spot_repo(
            &accounts,
            reg_path,
            &req,
            account,
            true,
            &mut prompt,
            offline,
            transport.as_ref(),
            raw,
        )?
    } else {
        create_and_enroll_spot_repo(
            &accounts,
            reg_path,
            &req,
            account,
            true,
            &mut prompt,
            offline,
            transport.as_ref(),
        )?
    };
    if let Some(u) = handle {
        progress::emit(Phase::ChannelHandle(progress::safe_label(&u)));
        let pinned = accounts.resolve_account_for_op(account)?;
        report.peer = transport
            .set_channel_username(&pinned.session, &report.peer.id, &u)
            .map_err(|err| format_handle_error(&req.alias, &u, err))?;
        if plain || raw {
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
            data_transport: &'static str,
            #[serde(skip_serializing_if = "Option::is_none")]
            tracker: Option<String>,
            name: String,
            repo_id: String,
            peer_id: String,
            peer_kind: PeerKind,
            exported_access_path: Option<String>,
        }
        ctx.emit_json(&CreateJson {
            data_transport,
            tracker: tracker
                .as_deref()
                .map(crate::commands::torrent_output::safe_tracker),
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
        (
            tr("Data transport", "Транспорт данных"),
            data_transport.into(),
        ),
        (tr("Peer", "Чат"), report.peer.id.0),
    ];
    if let Some(url) = tracker {
        fields.push((
            tr("Tracker", "Трекер"),
            crate::commands::torrent_output::safe_tracker(&url),
        ));
    }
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
