#![deny(unsafe_code)]
//! Selection-specific details. A child selection never inherits provider actions.
use super::super::health::HealthVerdict;
use super::*;

pub(super) fn draw(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let rows = state.rows();
    let selected = rows.get(state.selected);
    let title = match selected {
        Some(NetworkNode::Provider(TransportKind::Hosts)) => lang.tr("Hosts", "Хосты"),
        Some(NetworkNode::Provider(TransportKind::Torrent)) => {
            lang.tr(" BitTorrent ", " Торренты ")
        }
        Some(NetworkNode::TorrentItem(_)) => lang.tr(" Torrent package ", " Торрент-пакет "),
        Some(NetworkNode::Provider(TransportKind::Telegram)) => {
            lang.tr(" Daemon & Security ", " Служба и безопасность ")
        }
        Some(NetworkNode::TelegramAccount(_)) => lang.tr(" Account details ", " Учётная запись "),
        Some(NetworkNode::SpotRepo(_, _)) => lang.tr(" Spot repository ", " Репозиторий Spot "),
        Some(NetworkNode::TelegramUnbound) => {
            lang.tr(" Binding repair ", " Восстановление привязки ")
        }
        None => lang.tr(" Details ", " Подробности "),
    };
    let inner = Panel::paint(
        area,
        title.trim(),
        matches!(state.focus, NetworkFocus::Details),
        theme,
        buf,
    );
    if selected.is_none() {
        EmptyState::paint(
            inner,
            lang.tr("No matching network nodes", "Нет подходящих узлов сети"),
            None,
            theme,
            buf,
        );
        return;
    }
    if matches!(
        selected,
        Some(NetworkNode::Provider(TransportKind::Telegram)) | None
    ) && state.snapshot.accounts.is_empty()
        && !state.loading
        && !state.error
    {
        onboarding(state, inner, buf, theme, lang);
        return;
    }
    if matches!(
        selected,
        Some(NetworkNode::Provider(TransportKind::Torrent) | NetworkNode::TorrentItem(_))
    ) {
        torrent::draw(state, inner, buf, theme, lang);
        return;
    }
    let mut lines = match selected {
        Some(NetworkNode::Provider(TransportKind::Hosts)) => {
            state.hosts.lines(lang, theme, inner.width, inner.height)
        }
        Some(NetworkNode::Provider(TransportKind::Torrent) | NetworkNode::TorrentItem(_)) => {
            Vec::new()
        }
        Some(NetworkNode::Provider(TransportKind::Telegram)) => provider(state, theme, lang),
        Some(NetworkNode::TelegramAccount(index)) => account(state, *index, theme, lang),
        Some(NetworkNode::SpotRepo(owner, index)) => repository(state, *owner, *index, theme, lang),
        Some(NetworkNode::TelegramUnbound) => vec![
            Line::styled(
                lang.tr(
                    "⚠ Unbound / Missing account",
                    "⚠ Нет привязки / учётной записи",
                ),
                theme.warning(),
            ),
            Line::raw(format!(
                "{}: {}",
                lang.tr("Repositories needing repair", "Требуют восстановления"),
                state.snapshot.unbound.len()
            )),
            Line::raw(lang.tr(
                "Choose an account once to rebind this branch.",
                "Выберите учётную запись для всей ветки.",
            )),
            Line::styled(
                state
                    .legend(lang.tr(
                        "[f] Rebind all · Space fold",
                        "[f] Привязать все · Пробел свернуть",
                    ))
                    .replace("[f]", &format!("[{}]", state.shortcut("rebind", "f"))),
                theme.key(),
            ),
        ],
        None => vec![Line::styled(
            lang.tr("No matching network nodes", "Нет подходящих узлов сети"),
            theme.dim(),
        )],
    };
    if lines.len() > usize::from(inner.height) && inner.height > 0 {
        // Preserve the activity strip at compact terminal heights.
        let last = lines.pop();
        lines.truncate(usize::from(inner.height).saturating_sub(1));
        if let Some(last) = last {
            lines.push(last);
        }
    }
    for line in &mut lines {
        chrome(line, theme);
    }
    Paragraph::new(lines).render(inner, buf);
}

fn provider(state: &TgState, theme: &Theme, lang: UiLang) -> Vec<Line<'static>> {
    let daemon = &state.snapshot.daemon;
    let mode = confirm_mode(daemon.mode.as_deref());
    let mut lines = vec![
        Line::styled(
            if daemon.running {
                lang.tr("● Running", "● Работает")
            } else {
                lang.tr("○ Stopped", "○ Остановлена")
            },
            if daemon.running {
                theme.success()
            } else {
                theme.dim()
            },
        ),
        Line::raw(format!(
            "PID: {} · {}: {}",
            daemon.pid.map_or_else(|| "—".into(), |pid| pid.to_string()),
            lang.tr("Sessions", "Сессии"),
            daemon
                .active_sessions
                .map_or_else(|| "—".into(), |n| n.to_string())
        )),
        Line::raw(format!(
            "{}: {}",
            lang.tr("Total cache", "Общий кэш"),
            ui::format_bytes(state.snapshot.cache_bytes, lang)
        )),
        Line::raw(format!(
            "{}: {} · Spot: {}",
            lang.tr("Accounts", "Учётных записей"),
            state.snapshot.accounts.len(),
            state
                .snapshot
                .accounts
                .iter()
                .map(|a| a.repos.len())
                .sum::<usize>()
                + state.snapshot.unbound.len()
        )),
    ];
    // PIN state is metadata only; drawing never opens credential stores.
    let total = state.snapshot.accounts.len();
    let protected = state
        .snapshot
        .accounts
        .iter()
        .filter(|a| a.write_pin_enabled)
        .count();
    lines.push(Line::styled(
        if total == 0 {
            lang.tr(
                "Write-PIN: no accounts",
                "Защита записи: нет учётных записей",
            )
            .into()
        } else {
            format!(
                "{}: {protected}/{total} {}",
                lang.tr("Write-PIN", "Защита записи (PIN)"),
                lang.tr("accounts protected", "учётных записей защищено")
            )
        },
        if total > 0 && protected == total {
            theme.success()
        } else {
            theme.warning()
        },
    ));
    let approval = if !daemon.running {
        lang.tr("Approval channel: unavailable", "Подтверждение: недоступно")
    } else {
        match mode {
            "Deny-All" => lang.tr(
                "Approval channel: all writes denied",
                "Подтверждение: запись запрещена",
            ),
            "GUI" => lang.tr(
                "Approval channel: explicit GUI",
                "Подтверждение: только GUI",
            ),
            "TTY" => lang.tr(
                "Approval channel: in-band terminal",
                "Подтверждение: внутри терминала",
            ),
            "Auto" if state.remote_ssh => lang.tr(
                "SSH: in-TUI confirmation requested; daemon policy applies",
                "SSH: запрос внутри TUI; способ подтверждения задаёт демон",
            ),
            "Auto" => lang.tr(
                "Approval channel: Auto (GUI / terminal)",
                "Подтверждение: Авто (GUI / терминал)",
            ),
            _ => lang.tr("Approval channel: unknown", "Подтверждение: неизвестно"),
        }
    };
    lines.push(Line::styled(approval, theme.dim()));
    lines.push(activity(state, None, theme, lang));
    lines
}

fn account(state: &TgState, index: usize, theme: &Theme, lang: UiLang) -> Vec<Line<'static>> {
    let Some(a) = state.snapshot.accounts.get(index) else {
        return Vec::new();
    };
    let health = state.account_health(&a.alias);
    let (verdict, health_style) = match health.map(|h| &h.verdict) {
        Some(HealthVerdict::Verified) => (lang.tr("✓ Verified", "✓ Проверена"), theme.success()),
        Some(HealthVerdict::NeedsLogin) => {
            (lang.tr("⚠ Needs login", "⚠ Нужен вход"), theme.warning())
        }
        Some(HealthVerdict::Inconclusive) => {
            (lang.tr("— Inconclusive", "— Не определено"), theme.dim())
        }
        None => (lang.tr("— Unchecked", "— Не проверена"), theme.dim()),
    };
    let mut lines = vec![
        Line::styled(account_name(a, index, lang), theme.title()),
        Line::from(vec![
            chip(
                if a.is_default {
                    lang.tr("★ Default", "★ Основная")
                } else {
                    lang.tr("Account", "Аккаунт")
                },
                theme.ref_badge(),
            ),
            chip(
                if a.session_present {
                    lang.tr("● Stored", "● Сохранена")
                } else {
                    lang.tr("○ Missing", "○ Отсутствует")
                },
                if a.session_present {
                    theme.success()
                } else {
                    theme.warning()
                },
            ),
        ]),
        Line::raw(format!(
            "{}: {} · {}",
            lang.tr("Storage", "Хранилище"),
            storage(&a.storage, lang),
            if a.write_pin_enabled {
                "PIN"
            } else {
                lang.tr("No PIN", "Нет PIN")
            }
        )),
        Line::raw(format!(
            "Spot: {} · {}: {}",
            a.repos.len(),
            lang.tr("Cache", "Кэш"),
            ui::format_bytes(a.cache_bytes, lang)
        )),
        Line::styled(
            cache_meter(a.cache_bytes, state.snapshot.cache_bytes),
            theme.dim(),
        ),
        Line::styled(verdict, health_style),
    ];
    if let Some(health) = health {
        lines.push(Line::styled(
            format!(
                "{}: {}s",
                lang.tr("Last check", "Последняя проверка"),
                health.checked_at.elapsed().as_secs()
            ),
            theme.dim(),
        ));
    }
    lines.push(activity(state, Some(&a.alias), theme, lang));
    lines
}

fn repository(
    state: &TgState,
    owner: Option<usize>,
    index: usize,
    theme: &Theme,
    lang: UiLang,
) -> Vec<Line<'static>> {
    let Some(repo) = state.repo(owner, index) else {
        return Vec::new();
    };
    let binding = owner
        .and_then(|i| {
            state
                .snapshot
                .accounts
                .get(i)
                .map(|a| account_name(a, i, lang))
        })
        .unwrap_or_else(|| lang.tr("⚠ Missing account", "⚠ Нет учётной записи").into());
    vec![
        Line::styled(data::label(&repo.name), theme.title()),
        Line::from(vec![
            chip(format_mode(&repo.mode, lang), theme.ref_badge()),
            Span::styled(
                if repo.enabled {
                    lang.tr("● Enabled", "● Включён")
                } else {
                    lang.tr("○ Disabled", "○ Выключен")
                },
                if repo.enabled {
                    theme.success()
                } else {
                    theme.dim()
                },
            ),
        ]),
        Line::raw(format!(
            "{}: {}",
            lang.tr("Channel", "Канал"),
            data::label(&repo.channel_label)
        )),
        Line::raw(format!(
            "{}: {}{}",
            lang.tr("Account", "Аккаунт"),
            binding,
            if repo.via_default {
                lang.tr(" (via default)", " (основная)")
            } else {
                ""
            }
        )),
        Line::raw(repo_metadata(repo, lang)),
        Line::raw(format!("{}: {}", lang.tr("Depth", "Глубина"), repo.depth)),
        Line::styled(
            lang.tr(
                "Metadata is cached locally; no live request",
                "Локальные метаданные; без сетевого запроса",
            ),
            theme.dim(),
        ),
    ]
}

fn activity(state: &TgState, account: Option<&str>, theme: &Theme, lang: UiLang) -> Line<'static> {
    Line::styled(
        match state.recent_activity(account) {
            Some(recent) => format!(
                "{}: {} · {}s",
                lang.tr("Recent activity", "Последнее действие"),
                if recent.succeeded {
                    lang.tr("completed", "выполнено")
                } else {
                    lang.tr("failed", "ошибка")
                },
                recent.at.elapsed().as_secs()
            ),
            None => lang
                .tr("Recent activity: —", "Последнее действие: —")
                .into(),
        },
        match state.recent_activity(account) {
            Some(recent) if recent.succeeded => theme.status_ok(),
            Some(_) => theme.status_danger(),
            None => theme.dim(),
        },
    )
}

pub(super) fn confirm_mode(mode: Option<&str>) -> &'static str {
    match mode {
        Some("auto") => "Auto",
        Some("gui") => "GUI",
        Some("tty") => "TTY",
        Some("denyall" | "deny-all" | "deny_all") => "Deny-All",
        _ => "—",
    }
}

pub(super) fn cache_meter(bytes: u64, total: u64) -> String {
    if total == 0 {
        return "[░░░░░░░░░░] —".into();
    }
    let percentage = (u128::from(bytes.min(total)) * 100 / u128::from(total)) as usize;
    let filled = percentage / 10;
    format!(
        "[{}{}] {percentage}%",
        "█".repeat(filled),
        "░".repeat(10 - filled)
    )
}

fn onboarding(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let [heading, steps, cta] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    Paragraph::new(Line::styled(
        lang.tr(
            "Welcome to Telegram networking",
            "Добро пожаловать в сеть Telegram",
        ),
        theme.title(),
    ))
    .render(heading, buf);
    Paragraph::new(vec![
        Line::raw(
            lang.tr("1. Log in [l]", "1. Войдите [l]")
                .replace("[l]", &format!("[{}]", state.shortcut("login", "l"))),
        ),
        Line::raw(lang.tr(
            "2. Daemon & Write-Gate protect writes",
            "2. Служба запрашивает подтверждение записи",
        )),
        Line::raw(lang.tr(
            "3. Manage Spot repos in [4]",
            "3. Управляйте репозиториями Spot в [4]",
        )),
    ])
    .wrap(Wrap { trim: true })
    .render(steps, buf);
    ui::Button::new(
        lang.tr("[l] Log in to Telegram", "[l] Войти в Telegram")
            .replace("[l]", &format!("[{}]", state.shortcut("login", "l"))),
    )
    .focused(true)
    .render(cta, buf, theme);
}
