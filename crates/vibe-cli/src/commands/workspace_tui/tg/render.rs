//! Pure Network screen rendering: all state is loaded or captured before drawing.
mod details;
mod footer;
#[cfg(test)]
mod tests;
mod torrent;

use super::{NetworkFocus, NetworkNode, TgState, TransportKind, data};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui},
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{
    block::Block,
    borders::BorderType,
    clear::Clear,
    paragraph::{Paragraph, Wrap},
};

#[cfg(test)]
pub(super) fn draw(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    draw_with_hits(
        state,
        area,
        buf,
        theme,
        lang,
        &mut ui::hit_map::HitMap::default(),
    );
}

pub(super) fn draw_with_hits(
    state: &TgState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut ui::hit_map::HitMap,
) {
    Clear.render(area, buf);
    buf.set_style(area, theme.panel());
    let [body, footer_area] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).areas(area);
    let [filter, body] = Layout::vertical([
        Constraint::Length(u16::from(state.filter_active || !state.filter.is_empty())),
        Constraint::Min(0),
    ])
    .areas(body);
    if filter.height > 0 {
        Paragraph::new(Line::styled(
            format!(
                " {} {}: {}  {}",
                state.shortcut("filter", "/"),
                lang.tr("Filter", "Фильтр"),
                data::label(&state.filter),
                lang.tr("Esc clear", "Esc очистить").replace(
                    "Esc",
                    &if state.filter_active {
                        "Esc".to_owned()
                    } else {
                        state.shortcut("clear.filter", "Esc")
                    }
                )
            ),
            theme.key(),
        ))
        .render(filter, buf);
    }
    let [tree, context] = if body.width >= 110 {
        Layout::horizontal([Constraint::Percentage(54), Constraint::Percentage(46)]).areas(body)
    } else {
        Layout::vertical([
            Constraint::Length((body.height / 2).clamp(4, 10)),
            Constraint::Min(0),
        ])
        .areas(body)
    };
    draw_tree(state, tree, buf, theme, lang, hits);
    if context.height >= 17
        && !matches!(
            state.selected_node(),
            Some(NetworkNode::Provider(TransportKind::Torrent) | NetworkNode::TorrentItem(_))
        )
    {
        let [daemon, detail] =
            Layout::vertical([Constraint::Length(8), Constraint::Min(0)]).areas(context);
        draw_daemon(state, daemon, buf, theme, lang, hits);
        hits.push(detail, ui::hit_map::HitTarget::Pane(1));
        details::draw(state, detail, buf, theme, lang);
    } else {
        hits.push(context, ui::hit_map::HitTarget::Pane(1));
        details::draw(state, context, buf, theme, lang);
    }
    footer::draw_with_hits(state, footer_area, buf, theme, lang, hits);
}

fn draw_tree(
    state: &TgState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut ui::hit_map::HitMap,
) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .style(theme.panel())
        .title(format!(
            " {}{} ",
            if matches!(state.focus, NetworkFocus::Tree) {
                "● "
            } else {
                ""
            },
            lang.tr("Routing & Transports", "Маршруты и транспорт")
        ))
        .border_style(if matches!(state.focus, NetworkFocus::Tree) {
            theme.accent()
        } else {
            theme.border()
        });
    let inner = block.inner(area);
    block.render(area, buf);
    hits.push(area, ui::hit_map::HitTarget::Pane(0));
    let rows = state.rows();
    let status_rows = u16::from(state.error || state.loading);
    let body = Rect::new(
        inner.x,
        inner.y,
        inner.width,
        inner.height.saturating_sub(status_rows),
    );
    let cells = rows
        .iter()
        .map(|row| vec![Line::from(tree_row(state, row, inner.width, theme, lang))])
        .collect();
    let geometry = ui::DataTable::new(vec![ui::Column::new("", ui::Width::Fill(1))], cells)
        .without_header()
        .selected(state.selected)
        .render(body, buf, theme);
    for (rect, index) in geometry.rows {
        hits.push(rect, ui::hit_map::HitTarget::Row { pane: 0, index });
        let fold_offset = match rows.get(index) {
            Some(NetworkNode::Provider(_)) => Some(0),
            Some(NetworkNode::TelegramAccount(_) | NetworkNode::TelegramUnbound) => Some(2),
            _ => None,
        };
        if let Some(offset) = fold_offset.filter(|offset| *offset < rect.width.saturating_sub(1)) {
            hits.push(
                Rect::new(rect.x + offset, rect.y, 1, 1),
                ui::hit_map::HitTarget::ToggleRow { pane: 0, index },
            );
        }
    }
    if status_rows > 0 && inner.height > 0 {
        Paragraph::new(Line::styled(
            if state.error {
                lang.tr("Could not load local state", "Не удалось загрузить данные")
            } else {
                lang.tr("Loading local metadata…", "Загрузка локальных данных…")
            },
            if state.error {
                theme.warning()
            } else {
                theme.dim()
            },
        ))
        .render(Rect::new(inner.x, inner.bottom() - 1, inner.width, 1), buf);
    }
}

fn draw_daemon(
    state: &TgState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut ui::hit_map::HitMap,
) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .style(theme.panel())
        .title(lang.tr(" Daemon & Cache ", " Служба и кэш "))
        .border_style(theme.border());
    let inner = block.inner(area);
    block.render(area, buf);
    hits.push(area, ui::hit_map::HitTarget::Pane(2));
    let daemon = &state.snapshot.daemon;
    if inner.height == 0 {
        return;
    }
    ui::StatusPill::new(
        if daemon.running {
            lang.tr("Running", "Работает")
        } else {
            lang.tr("Stopped", "Остановлена")
        },
        if daemon.running {
            ui::StatusState::Active
        } else {
            ui::StatusState::Inactive
        },
    )
    .render(Rect::new(inner.x, inner.y, inner.width, 1), buf, theme);
    let rows = vec![
        vec![
            Line::raw("PID"),
            Line::raw(daemon.pid.map_or_else(|| "—".into(), |pid| pid.to_string())),
        ],
        vec![
            Line::raw(lang.tr("Confirm mode", "Подтверждение")),
            Line::styled(
                details::confirm_mode(daemon.mode.as_deref()),
                theme.accent(),
            ),
        ],
        vec![
            Line::raw(lang.tr("Cache", "Кэш")),
            Line::styled(
                ui::format_bytes(state.snapshot.cache_bytes, lang),
                theme.success(),
            ),
        ],
    ];
    ui::DataTable::new(
        vec![
            ui::Column::new("", ui::Width::Fixed(15)),
            ui::Column::new("", ui::Width::Fill(1)),
        ],
        rows,
    )
    .without_header()
    .render(
        Rect::new(
            inner.x,
            inner.y + 1,
            inner.width,
            inner.height.saturating_sub(2),
        ),
        buf,
        theme,
    );
    if inner.height > 1
        && matches!(
            state.rows().get(state.selected),
            Some(NetworkNode::Provider(TransportKind::Telegram))
        )
    {
        let footer = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);
        let actions = [
            ('D', lang.tr("Start", "Запуск")),
            ('K', lang.tr("Stop", "Стоп")),
            ('C', lang.tr("Clear", "Очистить")),
        ];
        let mut x = footer.x;
        for (key, label) in actions {
            let code = ratatui_crossterm::crossterm::event::KeyCode::Char(key);
            let key = match key {
                'D' => state.shortcut("start", "D"),
                'K' => state.shortcut("stop", "K"),
                _ => key.to_string(),
            };
            let line = Line::styled(format!("[{key}] {label}  "), theme.key());
            let width =
                (line.width().min(u16::MAX as usize) as u16).min(footer.right().saturating_sub(x));
            if width == 0 {
                break;
            }
            buf.set_line(x, footer.y, &line, width);
            if let Some(event) = state.chip_key(code) {
                hits.push(
                    Rect::new(x, footer.y, width, 1),
                    ui::hit_map::HitTarget::Key(event.code, event.modifiers),
                );
            }
            x += width;
        }
    }
}

fn tree_row(
    state: &TgState,
    row: &NetworkNode,
    width: u16,
    theme: &Theme,
    lang: UiLang,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    match row {
        NetworkNode::Provider(TransportKind::Telegram) => {
            spans.push(Span::styled(
                format!("{} Telegram ", fold(state.provider_collapsed)),
                theme.title(),
            ));
            spans.push(Span::styled(
                if state.snapshot.daemon.running {
                    lang.tr("● Running", "● Работает")
                } else {
                    lang.tr("○ Stopped", "○ Остановлен")
                },
                if state.snapshot.daemon.running {
                    theme.success()
                } else {
                    theme.dim()
                },
            ));
            spans.push(Span::styled(
                format!(" [{}]", state.snapshot.accounts.len()),
                theme.accent(),
            ));
        }
        NetworkNode::Provider(TransportKind::Torrent) => {
            spans.push(Span::styled(
                format!(
                    "{} BitTorrent [{}]",
                    fold(state.torrent_collapsed),
                    state.snapshot.torrent.entries.len()
                ),
                theme.title(),
            ));
        }
        NetworkNode::TorrentItem(i) => {
            if let Some(entry) = state.snapshot.torrent.entries.get(*i) {
                spans.push(Span::styled(
                    format!(
                        "  {} {}",
                        if entry.paused { "⏸" } else { "●" },
                        super::torrent_data::text(&entry.name)
                    ),
                    theme.text(),
                ));
            }
        }
        NetworkNode::TelegramAccount(i) => {
            let Some(account) = state.snapshot.accounts.get(*i) else {
                return spans;
            };
            spans.push(Span::raw(format!(
                "  {} {} ",
                fold(state.filter.is_empty() && state.collapsed.contains(&account.alias)),
                account_name(account, *i, lang)
            )));
            if account.is_default {
                spans.push(chip(lang.tr("★ Default", "★ Основная"), theme.warning()));
            }
            spans.push(chip(
                if account.session_present {
                    lang.tr("● Stored", "● Сохранена")
                } else {
                    lang.tr("○ Missing", "○ Отсутствует")
                },
                if account.session_present {
                    theme.success()
                } else {
                    theme.warning()
                },
            ));
            if width >= 55 {
                spans.push(chip(storage(&account.storage), theme.dim()));
                spans.push(chip(
                    if account.write_pin_enabled {
                        "PIN"
                    } else {
                        lang.tr("No PIN", "Нет PIN")
                    },
                    if account.write_pin_enabled {
                        theme.success()
                    } else {
                        theme.warning()
                    },
                ));
                spans.push(Span::styled(
                    format!(
                        " {} · {}",
                        account.repos.len(),
                        ui::format_bytes(account.cache_bytes, lang)
                    ),
                    theme.dim(),
                ));
                use super::health::HealthVerdict;
                let (verdict, style) =
                    match state.account_health(&account.alias).map(|h| &h.verdict) {
                        Some(HealthVerdict::Verified) => (" ✓", theme.success()),
                        Some(HealthVerdict::NeedsLogin) => (" ⚠", theme.warning()),
                        _ => (" —", theme.dim()),
                    };
                spans.push(Span::styled(verdict, style));
            }
        }
        NetworkNode::TelegramUnbound => {
            spans.push(Span::styled(
                format!(
                    "  {} ⚠ {} [{}]",
                    fold(state.unbound_collapsed),
                    lang.tr("Unbound / Missing account", "Нет привязки / учётной записи"),
                    state.snapshot.unbound.len()
                ),
                theme.warning(),
            ));
        }
        NetworkNode::SpotRepo(account, index) => {
            let Some(repo) = state.repo(*account, *index) else {
                return spans;
            };
            let len = account
                .and_then(|i| state.snapshot.accounts.get(i))
                .map_or(state.snapshot.unbound.len(), |a| a.repos.len());
            spans.push(Span::styled(
                format!("    {} ", if index + 1 == len { "└─" } else { "├─" }),
                theme.dim(),
            ));
            spans.push(Span::styled(
                if repo.enabled { "● " } else { "○ " },
                if repo.enabled {
                    theme.success()
                } else {
                    theme.dim()
                },
            ));
            spans.push(chip(format_mode(&repo.mode), theme.accent()));
            spans.push(Span::raw(format!(" {}", data::label(&repo.name))));
            if width >= 55 {
                spans.push(Span::styled(
                    format!(" · {}", data::label(&repo.channel_label)),
                    theme.dim(),
                ));
                spans.push(Span::styled(
                    format!(" · {}", repo_metadata(repo, lang)),
                    theme.dim(),
                ));
                if repo.via_default {
                    spans.push(Span::styled(
                        lang.tr(" (via default)", " (основная)"),
                        theme.dim(),
                    ));
                }
            }
        }
    }
    spans
}

fn fold(collapsed: bool) -> &'static str {
    if collapsed { "▸" } else { "▾" }
}
fn chip(text: impl Into<String>, style: Style) -> Span<'static> {
    Span::styled(format!("[{}] ", text.into()), style)
}
fn storage(value: &str) -> &'static str {
    match value {
        "keyring" => "Keyring",
        "file" => "File",
        _ => "—",
    }
}
fn format_mode(mode: &str) -> &'static str {
    match mode {
        "raw" => "spot:raw",
        "plain" => "spot:plain",
        "encrypted" | "enc" => "spot:enc",
        _ => "spot:—",
    }
}
fn account_name(account: &data::Account, index: usize, lang: UiLang) -> String {
    let display = data::label(&account.display_name);
    let alias = data::label(&account.alias);
    if !display.is_empty() && display != "…" {
        if alias != "…" && !alias.is_empty() && alias != display {
            format!("{display} ({alias})")
        } else {
            display
        }
    } else if alias != "…" && !alias.is_empty() {
        alias
    } else {
        format!("{} {}", lang.tr("Account", "Аккаунт"), index + 1)
    }
}
fn repo_metadata(repo: &data::Repo, lang: UiLang) -> String {
    format!(
        "{} {} · META #{}",
        repo.cached_package_count
            .map_or_else(|| "—".into(), |n| n.to_string()),
        lang.tr("packages", "пакетов"),
        repo.cached_generation
            .map_or_else(|| "—".into(), |n| n.to_string())
    )
}
