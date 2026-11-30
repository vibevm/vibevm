//! Human Telegram reports. Pass only public fields, never whole registry entries or session records.
use super::tg_i18n::{UiLang, current_lang, notice, tr};
use crate::output::{
    Context,
    language::{Block, Glyph, LabelValue, Line, Table, bytes, hint, viewport},
};
use vibe_registry::spot::{
    accounts::{AccountProtection, AccountSummary, LiveSessionState},
    manager::{BufferRowStatus, PackageBufferProjection, SpotRepoSummary},
};
pub(crate) fn done(ctx: &Context, title: &str, fields: &[(&str, String)]) {
    ctx.block(
        &Block::new(Glyph::Done, title)
            .with_body(
                fields
                    .iter()
                    .map(|(k, v)| Line::Label((*k).into(), vec![LabelValue::Text(v.clone())]))
                    .collect(),
            )
            .render_at(viewport()),
    );
}
fn empty(ctx: &Context, title: &str, commands: &[&str]) {
    ctx.block(
        &Block::new(Glyph::Skipped, title)
            .with_body(
                commands
                    .iter()
                    .map(|c| {
                        Line::Label(
                            tr("fix", "подсказка").into(),
                            vec![LabelValue::Command((*c).into())],
                        )
                    })
                    .collect(),
            )
            .render_at(viewport()),
    );
}
fn protect(l: UiLang, p: AccountProtection) -> &'static str {
    if p == AccountProtection::OsKeyring {
        l.tr("OS Keyring", "Системное хранилище")
    } else {
        l.tr("File-only", "Файл без шифрования")
    }
}
fn yes(l: UiLang, b: bool) -> &'static str {
    if b {
        l.tr("yes", "да")
    } else {
        l.tr("no", "нет")
    }
}
pub(super) fn accounts(ctx: &Context, accounts: &[AccountSummary]) {
    let l = current_lang();
    if accounts.is_empty() {
        empty(
            ctx,
            l.tr(
                "No Telegram accounts logged in.",
                "Нет подключённых учётных записей Telegram.",
            ),
            &["vibe tg login"],
        );
        return;
    }
    done(
        ctx,
        l.tr("Telegram accounts", "Учётные записи Telegram"),
        &[],
    );
    let mut table = Table::new(
        [
            l.tr("Account", "Учётная запись"),
            "Telegram",
            l.tr("Protection", "Защита"),
            l.tr("Session", "Сеанс"),
            "ID",
            l.tr("Cache", "Кэш"),
        ]
        .map(String::from)
        .into(),
    );
    for a in accounts {
        table = table.row(vec![
            format!(
                "{}{}",
                a.alias,
                if a.is_default {
                    l.tr(" (default)", " (по умолчанию)")
                } else {
                    ""
                }
            ),
            format!(
                "{}{}",
                a.display_name,
                a.username
                    .as_ref()
                    .map(|u| format!(" · @{}", u.trim_start_matches('@')))
                    .unwrap_or_default()
            ),
            format!(
                "{}{}",
                protect(l, a.protection),
                if a.write_pin_enabled { " · PIN" } else { "" }
            ),
            if a.session_present {
                l.tr("present", "есть")
            } else {
                l.tr("missing", "нет")
            }
            .into(),
            a.account_id.clone(),
            bytes(a.cache_bytes),
        ])
    }
    ctx.block(&table.render());
    ctx.block(&hint(notice(l)));
}
pub(super) fn status(ctx: &Context, a: &AccountSummary, live: Option<&LiveSessionState>) {
    let l = current_lang();
    let mut fields = vec![
        (l.tr("Account", "Учётная запись"), a.alias.clone()),
        (
            "Telegram",
            format!(
                "{}{}",
                a.display_name,
                a.username
                    .as_ref()
                    .map(|u| format!(" · @{}", u.trim_start_matches('@')))
                    .unwrap_or_default()
            ),
        ),
        ("ID", a.account_id.clone()),
        (
            l.tr("Protection", "Защита"),
            protect(l, a.protection).into(),
        ),
        (
            l.tr("Write-PIN", "PIN для записи"),
            yes(l, a.write_pin_enabled).into(),
        ),
    ];
    if let Some(state) = live {
        fields.push((
            l.tr("Live status", "Состояние сеанса"),
            match state {
                LiveSessionState::Active(_) => l.tr("active", "активен"),
                LiveSessionState::Revoked => l.tr("revoked", "отозван"),
                LiveSessionState::Offline => l.tr("offline", "без сети"),
                LiveSessionState::Unreachable(_) => l.tr("unreachable", "нет связи"),
            }
            .into(),
        ))
    }
    done(ctx, &a.identity(), &fields)
}
pub(super) fn repos(ctx: &Context, repos: &[SpotRepoSummary]) {
    let l = current_lang();
    if repos.is_empty() {
        empty(
            ctx,
            l.tr(
                "No Spot repositories configured.",
                "Нет настроенных репозиториев Spot.",
            ),
            &[
                "vibe registry spot add",
                "vibe registry spot create",
                "vibe registry spot import",
            ],
        );
        return;
    }
    done(ctx, l.tr("Spot repositories", "Репозитории Spot"), &[]);
    let mut table = Table::new(
        [
            l.tr("Repository", "Репозиторий"),
            l.tr("State", "Состояние"),
            l.tr("Mode", "Режим"),
            l.tr("Depth", "Глубина"),
            l.tr("Account", "Учётная запись"),
            l.tr("Route", "Маршрут"),
            l.tr("Repo ID", "ID репозитория"),
        ]
        .map(String::from)
        .into(),
    );
    for r in repos {
        table = table.row(vec![
            r.name.clone(),
            if r.enabled {
                l.tr("enabled", "включён")
            } else {
                l.tr("disabled", "отключён")
            }
            .into(),
            if r.carrier.is_some() {
                l.tr("raw archives", "архивы (raw)")
            } else if r.key_ref.is_some() {
                l.tr("encrypted", "шифрование")
            } else {
                l.tr("plain (PNG)", "без шифрования (PNG)")
            }
            .into(),
            r.depth.unwrap_or(20).to_string(),
            r.account
                .as_deref()
                .unwrap_or(l.tr("default", "по умолчанию"))
                .into(),
            if r.route_supported {
                l.tr("supported", "доступен")
            } else {
                l.tr("unsupported", "недоступен")
            }
            .into(),
            r.repo_id.clone().unwrap_or_else(|| "—".into()),
        ]);
    }
    ctx.block(&table.render());
}
pub(super) fn packages(ctx: &Context, p: &PackageBufferProjection) {
    let l = current_lang();
    done(
        ctx,
        l.tr("Spot packages", "Пакеты Spot"),
        &[
            (l.tr("Repository", "Репозиторий"), p.repo_name.clone()),
            (l.tr("Account", "Учётная запись"), p.account_alias.clone()),
            (
                l.tr("Depth", "Глубина"),
                p.configured_depth.unwrap_or(20).to_string(),
            ),
            (
                l.tr("Messages scanned", "Проверено сообщений"),
                p.scanned_message_count.to_string(),
            ),
            (
                l.tr("Versions found", "Найдено версий"),
                p.discovered_version_count.to_string(),
            ),
            (
                l.tr("Full index", "Полный индекс"),
                p.full_index_version_count
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into()),
            ),
            (
                l.tr("History", "История"),
                match p.history_status {
                    vibe_registry::spot::catalog::HistoryScanStatus::Complete => {
                        l.tr("complete", "полная")
                    }
                    _ => l.tr("partial", "частичная"),
                }
                .into(),
            ),
        ],
    );
    let mut table = Table::new(
        [
            l.tr("Package", "Пакет"),
            l.tr("Status", "Статус"),
            l.tr("Parts", "Части"),
            "SHA-256",
        ]
        .map(String::from)
        .into(),
    );
    for r in &p.rows {
        table = table.row(vec![
            format!(
                "{}/{}@{}",
                r.group.as_deref().unwrap_or("?"),
                r.name.as_deref().unwrap_or("?"),
                r.version.as_deref().unwrap_or("?")
            ),
            match r.status {
                BufferRowStatus::Installable => l.tr("installable", "доступен"),
                BufferRowStatus::IncompleteBoundary { .. } => l.tr("incomplete", "неполный"),
                BufferRowStatus::Unindexed { .. } => l.tr("unindexed", "вне индекса"),
            }
            .into(),
            format!("{}/{}", r.evidenced_part_indices.len(), r.expected_parts),
            r.content_sha256
                .as_deref()
                .unwrap_or("—")
                .chars()
                .take(12)
                .collect(),
        ]);
    }
    ctx.block(&table.render());
}
pub(super) fn daemon(ctx: &Context, v: &serde_json::Value) {
    let l = current_lang();
    if v["running"] != true {
        ctx.block(
            &Block::new(
                Glyph::Skipped,
                l.tr("Telegram daemon stopped", "Демон Telegram остановлен"),
            )
            .render_at(viewport()),
        );
        return;
    }
    let mode = match v["confirm_mode"].as_str() {
        Some("tty") => "TTY",
        Some("gui") => "GUI",
        Some("auto") => l.tr("automatic", "автоматически"),
        _ => l.tr("deny all", "запрещено"),
    };
    done(
        ctx,
        l.tr("Telegram daemon running", "Демон Telegram работает"),
        &[
            ("PID", v["pid"].to_string()),
            (l.tr("Port", "Порт"), v["port"].to_string()),
            (l.tr("Confirmation", "Подтверждение"), mode.into()),
            (
                l.tr("Active sessions", "Активные сеансы"),
                v["active_sessions"].to_string(),
            ),
            (
                l.tr("Reads served", "Запросы чтения"),
                v["reads_served"].to_string(),
            ),
            (
                l.tr("Writes approved / denied", "Записи: разрешено / отклонено"),
                format!("{} / {}", v["writes_approved"], v["writes_denied"]),
            ),
        ],
    );
    ctx.block(&hint(l.tr("TTY without a PIN guards against unattended writes, not hostile same-user clients. GUI approval is independent; the daemon verifies configured PINs.","TTY без PIN защищает от автоматической записи, но не от других процессов пользователя. GUI запрашивает подтверждение независимо; настроенный PIN проверяет демон.")));
}

pub(super) fn logout(ctx: &Context, report: &vibe_registry::spot::accounts::LogoutReport) {
    use vibe_registry::spot::accounts::DeleteDefaultOutcome;
    let mut fields = vec![(tr("Account", "Учётная запись"), report.identity())];
    match &report.default_outcome {
        DeleteDefaultOutcome::PromotedToSoleRemaining { alias, .. }
        | DeleteDefaultOutcome::ReassignedToChosen { alias, .. } => {
            fields.push((tr("New default", "Теперь по умолчанию"), alias.clone()))
        }
        DeleteDefaultOutcome::NoAccountsRemaining => {
            fields.push((tr("Accounts left", "Осталось записей"), "0".into()))
        }
        _ => {}
    }
    if !report.affected_registries.is_empty() {
        fields.push((
            tr("References to update", "Обновите ссылки"),
            report.affected_registries.join(", "),
        ))
    }
    done(
        ctx,
        if report.revoked_on_server {
            tr(
                "Telegram session revoked and local account removed",
                "Сеанс Telegram отозван, локальная запись удалена",
            )
        } else {
            tr(
                "Local account removed; remote session was NOT revoked",
                "Локальная запись удалена; сеанс в Telegram НЕ отозван",
            )
        },
        &fields,
    );
}

pub(super) fn social_link(ctx: &Context, url: &str) -> anyhow::Result<()> {
    use vibe_registry::spot::social::{SocialLinkKind, convert_to_social_telegram_link};
    let result = convert_to_social_telegram_link(url).ok_or_else(|| {
        anyhow::anyhow!(
            "{}",
            tr(
                "expected a Telegram username, chat, private invite, or message link",
                "Укажите имя Telegram или ссылку на чат, приглашение либо сообщение"
            )
        )
    })?;
    let command = if result.kind == SocialLinkKind::Message {
        "vibe install"
    } else {
        "vibe registry spot add <name>"
    };
    let example = format!(
        "{command} {}",
        if result.private_invite {
            "<private-invite>"
        } else {
            &result.social_link
        }
    );
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"kind":result.kind,"private_invite":result.private_invite,"social_link":result.social_link,"example":example}))
    } else {
        println!("{}", result.social_link);
        ctx.block_err(&crate::output::language::hint(&format!(
            "{} {example}",
            tr("Use with:", "Пример:")
        )));
        if result.private_invite {
            ctx.block_err(&crate::output::language::warning(tr(
                "Private invite: share only with intended recipients.",
                "Закрытое приглашение: передавайте только тем, кому предназначен доступ.",
            )));
        }
        Ok(())
    }
}

pub(crate) fn meta_status(g: u64, reused: bool) -> String {
    format!(
        "{g} · {}",
        if reused {
            tr("edited in place", "сообщение обновлено")
        } else {
            tr("not edited in place", "без редактирования сообщения")
        }
    )
}

pub(crate) fn replacement_fields(
    fields: &mut Vec<(&str, String)>,
    outcome: &vibe_registry::spot::publish::PublishOutcome,
) {
    use super::tg_i18n::tr;
    if outcome.replaced_existing {
        fields.push((
            tr("Replaced existing", "Заменена существующая версия"),
            outcome.version.clone(),
        ));
        if !outcome.deleted_old_msg_ids.is_empty() {
            fields.push((
                tr("Deleted old posts", "Удалено старых сообщений"),
                outcome.deleted_old_msg_ids.len().to_string(),
            ));
        }
        if outcome.old_delete_error.is_some() {
            fields.push((
                "META",
                tr(
                    "Published; old post deletion incomplete",
                    "Опубликовано; не все старые сообщения удалены",
                )
                .into(),
            ));
        }
    }
}
