//! Pure Network screen rendering: all state is loaded or captured before drawing.
mod details;
mod footer;
#[cfg(test)]
mod tests;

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
    paragraph::{Paragraph, Wrap},
};

pub(super) fn draw(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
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
                " / {}: {}  {}",
                lang.tr("Filter", "Фильтр"),
                data::label(&state.filter),
                lang.tr("Esc clear", "Esc очистить")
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
    draw_tree(state, tree, buf, theme, lang);
    details::draw(state, context, buf, theme, lang);
    footer::draw(state, footer_area, buf, theme, lang);
}

fn draw_tree(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Routing & Transports ", " Маршруты и транспорт "))
        .border_style(if matches!(state.focus, NetworkFocus::Tree) {
            theme.accent()
        } else {
            theme.border()
        });
    let inner = block.inner(area);
    block.render(area, buf);
    let rows = state.rows();
    let status_rows = usize::from(state.error || state.loading);
    let height = usize::from(inner.height).saturating_sub(status_rows);
    let start = state.selected.saturating_sub(height.saturating_sub(1));
    let mut lines = Vec::new();
    for (pos, row) in rows.iter().enumerate().skip(start).take(height) {
        let spans = tree_row(state, row, inner.width, theme, lang);
        let style = if pos == state.selected {
            theme.row_selection()
        } else {
            theme.text()
        };
        let spans = if pos == state.selected {
            spans
                .into_iter()
                .map(|span| Span::styled(span.content, style))
                .collect()
        } else {
            spans
        };
        lines.push(Line::from(spans).style(style));
    }
    if state.error {
        lines.push(Line::styled(
            lang.tr("Could not load local state", "Не удалось загрузить данные"),
            theme.warning(),
        ));
    } else if state.loading {
        lines.push(Line::styled(
            lang.tr("Loading local metadata…", "Загрузка локальных данных…"),
            theme.dim(),
        ));
    }
    Paragraph::new(lines).render(inner, buf);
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
                spans.push(chip(lang.tr("★ Default", "★ Основная"), theme.accent()));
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
