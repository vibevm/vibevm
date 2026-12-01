//! Cache recovery adapters keep offline preflight before transport/authentication.
use super::*;
use crate::cli::SpotRestoreArgs;
use vibe_registry::spot::restore::{self, RestoreMode, RestoreRequest};

pub(super) fn warm(
    ctx: &output::Context,
    settings: &Path,
    repo: &str,
    offline: bool,
) -> Result<()> {
    anyhow::ensure!(!offline, "warming requires an online repository");
    let reg = load_spot_registry_section(&settings.join("registry.toml"), repo)?;
    let transport = open_spot_transport(settings, offline)?;
    crate::commands::tg_auth::ensure_for_command(
        settings,
        reg.spot.as_ref().and_then(|s| s.account.as_deref()),
        transport.as_ref(),
    )?;
    let client = SpotCatalogClient::open(&reg, settings, transport, false, None)?;
    let report = restore::warm_spot_cache(settings, &client)?;
    if ctx.is_json() {
        return ctx.emit_json(&report);
    }
    ui::done(
        ctx,
        tr("Spot cache warmed", "Кэш Spot сохранён"),
        &[
            (tr("Repository", "Репозиторий"), report.repo_alias),
            ("META", report.meta_generation.to_string()),
            (tr("Packages", "Пакеты"), report.cached_packages.to_string()),
            (tr("Covers", "Обложки"), report.cached_covers.to_string()),
        ],
    );
    Ok(())
}

pub(super) fn restore(
    ctx: &output::Context,
    settings: &Path,
    args: SpotRestoreArgs,
    offline: bool,
) -> Result<()> {
    anyhow::ensure!(!offline, "offline writes are forbidden");
    anyhow::ensure!(!(args.raw && args.plain), "choose only one of raw/plain");
    let request = RestoreRequest {
        source_cache_id: args.source,
        new_alias: args.alias,
        new_title: args.title,
        target_account: args.account,
        mode: if args.raw {
            RestoreMode::Raw
        } else if args.plain {
            RestoreMode::Plain
        } else {
            RestoreMode::Encrypted
        },
        chat_kind: map_peer_kind(args.kind),
        handle: args.handle,
        about: args.about.unwrap_or_default(),
        export_access_path: args.export_access,
        allow_partial: args.allow_partial,
        delay_min_ms: args.delay_min_ms,
        delay_max_ms: args.delay_max_ms,
    };
    let registry = settings.join("registry.toml");
    // Complete local verification happens before opening an authenticated transport.
    let expected = args
        .expected_source_generation
        .map(|generation| (request.source_cache_id.as_str(), generation));
    let prepared =
        restore::prepare_bound_restore_from_cache(settings, &registry, &request, expected)?;
    let transport = open_spot_transport(settings, false)?;
    crate::commands::tg_auth::ensure_for_command(
        settings,
        Some(&request.target_account),
        transport.as_ref(),
    )?;
    let accounts =
        vibe_registry::spot::accounts::AccountManager::for_transport(settings, transport.as_ref());
    let account = accounts.resolve_account_for_op(Some(&request.target_account))?;
    let report = restore::restore_prepared_repo(
        &accounts,
        &account,
        &registry,
        prepared,
        false,
        transport.as_ref(),
    )?;
    if ctx.is_json() {
        return ctx.emit_json(&report);
    }
    ui::done(
        ctx,
        tr("Repository restored", "Репозиторий восстановлен"),
        &[
            (tr("Repository", "Репозиторий"), report.new_alias),
            ("ID", report.new_repo_id),
            (tr("Account", "Аккаунт"), report.target_account),
            (
                tr("Restored", "Восстановлено"),
                report.restored_count.to_string(),
            ),
            (
                tr("Skipped missing", "Пропущено отсутствующих"),
                report.skipped_missing.len().to_string(),
            ),
            ("META", report.meta_generation.to_string()),
        ],
    );
    Ok(())
}
