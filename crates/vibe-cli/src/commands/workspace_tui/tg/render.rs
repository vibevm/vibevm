//! Pure Network screen rendering: all state is loaded or captured before drawing.
#![deny(unsafe_code)]
use crate::commands::tree::tui::theme::Tier;
use ui::system::{
    activity::paint_loading,
    cursor::{CursorState, paint_row_bg},
    empty::EmptyState,
    panel::{Panel, PanelGroup},
    screen_frame::{ScreenFrame, StatusKind, paint_context_bar},
    wrap::display,
};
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
use ratatui_widgets::paragraph::{Paragraph, Wrap};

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
    let area = area.intersection(buf.area);
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            buf[(x, y)].reset();
            buf[(x, y)].set_style(theme.panel());
        }
    }
    let frame = ScreenFrame::plan(area);
    let body = frame.body;
    let footer_area = frame.hints;
    let filter = if state.filter_active || !state.filter.is_empty() {
        format!(
            "{} {}: {}  {} {}",
            state.shortcut("filter", "/"),
            lang.tr("Filter", "Фильтр"),
            data::label(&state.filter),
            if state.filter_active {
                "Esc".into()
            } else {
                state.shortcut("clear.filter", "Esc")
            },
            lang.tr("clear", "очистить")
        )
    } else {
        String::new()
    };
    let error = state.error.then(|| {
        (
            lang.tr("Could not load local state", "Не удалось загрузить данные"),
            StatusKind::Error,
            "",
        )
    });
    paint_context_bar(
        frame.context,
        lang.tr("Network", "Сеть"),
        &filter,
        error,
        theme,
        buf,
    );
    let [tree, context] = if body.width >= 110 {
        {
            let panes = PanelGroup::split_horizontal(body, &[(40, 54), (40, 46)], 1);
            [panes[0], panes[1]]
        }
    } else {
        Layout::vertical([
            Constraint::Length((body.height / 2).clamp(4, 10)),
            Constraint::Min(0),
        ])
        .areas(body)
    };
    draw_tree(state, tree, buf, theme, lang, hits);
    hits.push(context, ui::hit_map::HitTarget::Pane(1));
    details::draw(state, context, buf, theme, lang);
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
    let focused = matches!(state.focus, NetworkFocus::Tree);
    let inner = Panel::paint(
        area,
        lang.tr("Routing & Transports", "Маршруты и транспорт"),
        focused,
        theme,
        buf,
    );
    hits.push(area, ui::hit_map::HitTarget::Pane(0));
    let rows = state.rows();
    let height = inner.height.saturating_sub(u16::from(state.loading));
    if state.loading && inner.height > 0 {
        paint_loading(
            Rect::new(inner.x, inner.bottom() - 1, inner.width, 1),
            lang.tr("Loading local metadata…", "Загрузка локальных данных…"),
            theme,
            buf,
        );
    }
    let start = state
        .selected
        .saturating_add(1)
        .saturating_sub(height as usize);
    for (i, row) in rows.iter().skip(start).take(height as usize).enumerate() {
        let index = start + i;
        let full = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        let cursor = if index != state.selected {
            CursorState::None
        } else if focused {
            CursorState::Active
        } else {
            CursorState::Inactive
        };
        let rect = paint_row_bg(full, cursor, theme, buf);
        let mut line = Line::from(tree_row(state, row, rect.width, theme, lang));
        chrome(&mut line, theme);
        if index == state.selected {
            for span in &mut line.spans {
                span.style = Style::default();
            }
        }
        line.render(rect, buf);
        hits.push(full, ui::hit_map::HitTarget::Row { pane: 0, index });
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
}

fn chrome(line: &mut Line<'static>, theme: &Theme) {
    if theme.tier() == Tier::T0 {
        for span in &mut line.spans {
            span.content = display(&span.content, Tier::T0)
                .replace("▾", "v")
                .replace("…", "...")
                .replace("○", "o")
                .replace("★", "*")
                .replace("⏸", "||")
                .replace("├", "+")
                .replace("█", "#")
                .replace("░", "-")
                .into();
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
        NetworkNode::Provider(TransportKind::Hosts) => {
            spans.push(Span::styled(lang.tr("Hosts", "Хосты"), theme.text()))
        }
        NetworkNode::Provider(TransportKind::Telegram) => {
            spans.push(Span::styled(
                format!("{} Telegram ", fold(state.provider_collapsed)),
                theme
                    .text()
                    .add_modifier(ratatui_core::style::Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(" [{}]", state.snapshot.accounts.len()),
                theme.ref_badge(),
            ));
        }
        NetworkNode::Provider(TransportKind::Torrent) => {
            spans.push(Span::styled(
                format!(
                    "{} BitTorrent [{}]",
                    fold(state.torrent_collapsed),
                    state.snapshot.torrent.entries.len()
                ),
                theme
                    .text()
                    .add_modifier(ratatui_core::style::Modifier::BOLD),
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
                spans.push(chip(storage(&account.storage, lang), theme.dim()));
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
            spans.push(chip(format_mode(&repo.mode, lang), theme.ref_badge()));
            spans.push(Span::raw(format!(" {}", data::label(&repo.name))));
            if width >= 55 {
                // Optional detail must fit as a whole, including its separator.
                let mut used: usize = spans.iter().map(Span::width).sum();
                for detail in [
                    format!(" · {}", data::label(&repo.channel_label)),
                    format!(" · {}", repo_metadata(repo, lang)),
                    lang.tr(" (via default)", " (основная)").to_owned(),
                ]
                .into_iter()
                .take(if repo.via_default { 3 } else { 2 })
                {
                    let span = Span::styled(detail, theme.dim());
                    used += span.width();
                    if used > usize::from(width) {
                        break;
                    }
                    spans.push(span);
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
fn storage(value: &str, lang: UiLang) -> &'static str {
    match value {
        "keyring" => lang.tr("Keyring", "Хранилище ключей"),
        "file" => lang.tr("File", "Файл"),
        _ => "—",
    }
}
fn format_mode(mode: &str, lang: UiLang) -> &'static str {
    match mode {
        "raw" => lang.tr("spot:raw", "Режим Spot: исходный"),
        "plain" => lang.tr("spot:plain", "Режим Spot: открытый"),
        "encrypted" | "enc" => lang.tr("spot:enc", "Режим Spot: шифрование"),
        _ => lang.tr("spot:—", "Режим Spot: неизвестен"),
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

#[test]
fn spot_details_fit_without_partial_metadata() {
    let mut state = TgState::default();
    state.snapshot.unbound.push(data::Repo {
        name: "demo".into(),
        channel_label: "News channel".into(),
        ..Default::default()
    });
    let node = NetworkNode::SpotRepo(None, 0);
    for width in [55, 60, 64, 100] {
        let spans = tree_row(&state, &node, width, &Theme::default(), UiLang::Ru);
        assert!(spans.iter().map(Span::width).sum::<usize>() <= usize::from(width));
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("News channel"));
        assert_eq!(text.contains("META"), width == 100);
    }
}
