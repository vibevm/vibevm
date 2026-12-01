use super::{Row, TgState, data};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};

pub(super) fn draw(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(area);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(54), Constraint::Percentage(46)]).areas(body);
    let block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Telegram accounts ", " Учётные записи Telegram "))
        .border_style(theme.accent());
    let inner = block.inner(left);
    block.render(left, buf);
    let rows = state.rows();
    let height = usize::from(inner.height);
    let start = state.selected.saturating_sub(height.saturating_sub(1));
    let mut lines = Vec::new();
    for (pos, row) in rows.iter().enumerate().skip(start).take(height) {
        let text = match row {
            Row::Account(i) => {
                let a = &state.snapshot.accounts[*i];
                format!(
                    "{} {}{} {}  {}  {} B",
                    if state.collapsed.contains(&a.alias) {
                        "▸"
                    } else {
                        "▾"
                    },
                    if a.is_default { "★ " } else { "" },
                    data::label(&a.alias),
                    if a.session_present { "●" } else { "○" },
                    a.storage,
                    a.cache_bytes
                )
            }
            Row::Unbound => format!(
                "{} {}",
                if state.unbound_collapsed {
                    "▸"
                } else {
                    "▾"
                },
                lang.tr("Unbound / Missing account", "Без учётной записи")
            ),
            Row::Repo(a, i) => {
                let Some(r) = state.repo(*a, *i) else {
                    continue;
                };
                let len = match a {
                    Some(index) => state.snapshot.accounts[*index].repos.len(),
                    None => state.snapshot.unbound.len(),
                };
                format!(
                    "  {} {} {} {}  {}",
                    if *i + 1 == len { "└─" } else { "├─" },
                    if r.enabled { "●" } else { "○" },
                    data::label(&r.mode),
                    data::label(&r.name),
                    data::label(&r.channel_label)
                )
            }
        };
        lines.push(Line::styled(
            text,
            if pos == state.selected {
                theme.row_selection()
            } else {
                theme.text()
            },
        ));
    }
    if state.error {
        lines.push(Line::styled(
            lang.tr(
                "Could not load Telegram state",
                "Не удалось загрузить данные Telegram",
            ),
            theme.warning(),
        ));
    }
    if state.loading {
        lines.push(Line::raw(lang.tr("Loading…", "Загрузка…")));
    }
    Paragraph::new(lines).render(inner, buf);
    let [status, details] =
        Layout::vertical([Constraint::Length(7), Constraint::Min(0)]).areas(right);
    let block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Daemon & cache ", " Служба и кеш "))
        .border_style(theme.border());
    let inner = block.inner(status);
    block.render(status, buf);
    let daemon = &state.snapshot.daemon;
    let lines = vec![
        Line::raw(if daemon.running {
            lang.tr("Running", "Работает")
        } else {
            lang.tr("Stopped", "Остановлена")
        }),
        Line::raw(format!(
            "PID: {}",
            daemon
                .pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "—".into())
        )),
        Line::raw(format!(
            "{}: {}",
            lang.tr("Mode", "Режим"),
            daemon
                .mode
                .as_deref()
                .map(data::label)
                .unwrap_or_else(|| "—".into())
        )),
        Line::raw(format!(
            "{}: {} B",
            lang.tr("Cache", "Кеш"),
            state.snapshot.cache_bytes
        )),
        Line::raw(lang.tr(
            "D start · K stop · C clear",
            "D запуск · K стоп · C очистить",
        )),
    ];
    Paragraph::new(lines).render(inner, buf);
    let block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Details ", " Подробности "))
        .border_style(theme.border());
    let inner = block.inner(details);
    block.render(details, buf);
    let mut lines = Vec::new();
    match rows.get(state.selected) {
        Some(Row::Account(i)) => {
            let a = &state.snapshot.accounts[*i];
            lines.push(Line::raw(data::label(&a.alias)));
            lines.push(Line::raw(format!(
                "{}: {}",
                lang.tr("Default", "По умолчанию"),
                if a.is_default {
                    lang.tr("yes", "да")
                } else {
                    lang.tr("no", "нет")
                }
            )));
            lines.push(Line::raw(format!(
                "{}: {}",
                lang.tr("Storage", "Хранилище"),
                a.storage
            )));
            lines.push(Line::raw(format!(
                "{}: {}",
                lang.tr("Repositories", "Репозитории"),
                a.repos.len()
            )));
            lines.push(Line::raw(format!(
                "{}: {} B",
                lang.tr("Cache", "Кеш"),
                a.cache_bytes
            )));
            lines.push(Line::raw(if a.session_present {
                lang.tr("Session stored locally", "Сессия сохранена локально")
            } else {
                lang.tr("No local session", "Нет локальной сессии")
            }));
            lines.push(Line::raw(lang.tr(
                "d default · s status · n rename",
                "d основная · s статус · n имя",
            )));
            lines.push(Line::raw(lang.tr(
                "x remove locally · X revoke",
                "x удалить локально · X отозвать",
            )));
        }
        Some(Row::Repo(a, i)) => {
            if let Some(r) = state.repo(*a, *i) {
                lines.push(Line::raw(data::label(&r.name)));
                lines.push(Line::raw(lang.tr("[s] ↗ Share", "[s] ↗ Поделиться")));
                lines.push(Line::raw(format!(
                    "{}: {}",
                    lang.tr("Mode", "Режим"),
                    data::label(&r.mode)
                )));
                lines.push(Line::raw(format!(
                    "{}: {}",
                    lang.tr("Channel", "Канал"),
                    data::label(&r.channel_label)
                )));
                lines.push(Line::raw(format!(
                    "{}: {}",
                    lang.tr("Account", "Аккаунт"),
                    r.account_alias
                        .as_deref()
                        .map(data::label)
                        .unwrap_or_else(|| "—".into())
                )));
                lines.push(Line::raw(format!(
                    "{}: {}",
                    lang.tr("Depth", "Глубина"),
                    r.depth
                )));
                lines.push(Line::raw(if r.enabled {
                    lang.tr("Enabled", "Включён")
                } else {
                    lang.tr("Disabled", "Выключен")
                }));
                lines.push(Line::raw(lang.tr(
                    "Enter: open in Repositories · b rebind",
                    "Enter: открыть в «Репозитории» · b привязать",
                )));
            }
        }
        _ => {
            if state.snapshot.accounts.is_empty() {
                lines.push(Line::raw(lang.tr(
                    "Press [l] to log in to Telegram",
                    "Нажмите [l], чтобы войти в Telegram",
                )));
            }
        }
    }
    Paragraph::new(lines).render(inner, buf);
    Paragraph::new(vec![
        Line::raw(lang.tr(
            "a/F2 actions · l login · Enter open repo · Space fold",
            "a/F2 действия · l вход · Enter открыть · Пробел свернуть",
        )),
        Line::raw(lang.tr(
            "D/K daemon · C cache · u link · r refresh · 1/2/3/F4 screens · q quit",
            "D/K служба · C кеш · u ссылка · r обновить · 1/2/3/F4 экраны · q выход",
        )),
    ])
    .render(footer, buf);
}
