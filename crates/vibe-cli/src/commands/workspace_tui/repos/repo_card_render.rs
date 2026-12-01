use super::{
    data::{RepoKind, safe_text},
    repo_card::{Mode, RepoCard},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_widgets::paragraph::Paragraph;

fn inner(area: Rect) -> Rect {
    let [mid] = Layout::vertical([Constraint::Length(area.height.min(24))])
        .flex(Flex::Center)
        .areas(area);
    let [popup] = Layout::horizontal([Constraint::Length(area.width.min(86))])
        .flex(Flex::Center)
        .areas(mid);
    Rect::new(
        popup.x.saturating_add(1),
        popup.y.saturating_add(1),
        popup.width.saturating_sub(2),
        popup.height.saturating_sub(2),
    )
}
/// Render and mouse routing consume the same button rectangles.
pub(super) fn buttons(
    card: &RepoCard,
    area: Rect,
    lang: UiLang,
) -> Vec<(Rect, &'static str, KeyEvent)> {
    let inner = inner(area);
    if inner.height < 2 {
        return Vec::new();
    }
    let labels: Vec<(&str, KeyCode, KeyModifiers)> = match card.mode {
        Mode::Confirm | Mode::Discard => vec![
            (
                lang.tr("[n] Cancel", "[n] Отмена"),
                KeyCode::Char('n'),
                KeyModifiers::NONE,
            ),
            (
                lang.tr("[y] Confirm", "[y] Подтвердить"),
                KeyCode::Char('y'),
                KeyModifiers::NONE,
            ),
        ],
        Mode::Edit => vec![
            (
                lang.tr("[Ctrl+S] Save", "[Ctrl+S] Сохранить"),
                KeyCode::Char('s'),
                KeyModifiers::CONTROL,
            ),
            (
                lang.tr("[Esc] Close", "[Esc] Закрыть"),
                KeyCode::Esc,
                KeyModifiers::NONE,
            ),
        ],
        Mode::Saving => Vec::new(),
        Mode::View => {
            let mut v = Vec::new();
            if card.writable() {
                v.push((
                    lang.tr("[e] Edit", "[e] Правка"),
                    KeyCode::Char('e'),
                    KeyModifiers::NONE,
                ));
            }
            v.push((
                lang.tr("[s] Share", "[s] Ссылка"),
                KeyCode::Char('s'),
                KeyModifiers::NONE,
            ));
            if card.writable() {
                v.extend([
                    ("[g] GC", KeyCode::Char('g'), KeyModifiers::NONE),
                    (
                        lang.tr("[r] Recover", "[r] Восстановить"),
                        KeyCode::Char('r'),
                        KeyModifiers::NONE,
                    ),
                ]);
                if card.repo.kind == RepoKind::SpotEncrypted {
                    v.push((
                        lang.tr("[x] Export", "[x] Экспорт"),
                        KeyCode::Char('x'),
                        KeyModifiers::NONE,
                    ));
                }
                v.extend([
                    (
                        lang.tr("[d] Remove", "[d] Убрать"),
                        KeyCode::Char('d'),
                        KeyModifiers::NONE,
                    ),
                    (
                        lang.tr("[D] Delete channel", "[D] Удалить канал"),
                        KeyCode::Char('D'),
                        KeyModifiers::NONE,
                    ),
                ]);
            }
            v.push((
                lang.tr("[Esc] Close", "[Esc] Закрыть"),
                KeyCode::Esc,
                KeyModifiers::NONE,
            ));
            v
        }
    };
    let mut x = inner.x;
    let mut y = inner.bottom().saturating_sub(2);
    let mut out = Vec::new();
    for (label, code, mods) in labels {
        let width = label.chars().count() as u16;
        if width > inner.width {
            continue;
        }
        if x.saturating_add(width) > inner.right() {
            x = inner.x;
            y = y.saturating_add(1);
        }
        if y >= inner.bottom() {
            break;
        }
        out.push((Rect::new(x, y, width, 1), label, KeyEvent::new(code, mods)));
        x = x.saturating_add(width + 2);
    }
    out
}
pub(super) fn draw(card: &RepoCard, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Repository profile ", " Профиль репозитория "),
            theme.title(),
        ),
        area.width.min(86),
        area.height.min(24),
        theme,
    );
    let status = if card.fields.enabled {
        lang.tr("● Enabled", "● Включён")
    } else {
        lang.tr("○ Disabled", "○ Отключён")
    };
    let mut lines = vec![Line::styled(
        format!(
            "{}  {}  {status}",
            safe_text(&card.repo.name),
            card.repo.badges()
        ),
        theme.title(),
    )];
    let editing = card.mode != Mode::View;
    let unknown = lang.tr("Not cached (leave unchanged)", "Нет в кэше (без изменений)");
    let title = if card.fields.title.is_empty() && !editing {
        unknown.into()
    } else {
        safe_text(&card.fields.title)
    };
    let about = if card.fields.about.is_empty() && !editing {
        unknown.into()
    } else {
        safe_text(&card.fields.about)
    };
    for (i, label, value, changed) in [
        (
            0,
            lang.tr("Channel title", "Название канала"),
            title,
            card.fields.title != card.original.title,
        ),
        (
            1,
            lang.tr("About", "Описание"),
            about,
            card.fields.about != card.original.about,
        ),
        (
            2,
            lang.tr("Bound account", "Аккаунт"),
            safe_text(&card.fields.account),
            card.fields.account != card.original.account,
        ),
        (
            3,
            lang.tr("History depth", "Глубина истории"),
            card.fields.depth.clone(),
            card.fields.depth != card.original.depth,
        ),
        (
            4,
            lang.tr("Enabled", "Включён"),
            status.into(),
            card.fields.enabled != card.original.enabled,
        ),
    ] {
        let focus = editing && card.focus == i;
        lines.push(Line::styled(
            format!(
                "{} {label}: {value}{}",
                if focus { "▸" } else { " " },
                if changed { " *" } else { "" }
            ),
            if focus {
                theme.row_selection()
            } else {
                theme.text()
            },
        ));
    }
    let unknown = lang.tr("Unknown", "Неизвестно");
    for (label, value) in [
        (
            lang.tr("Channel / source", "Канал / источник"),
            safe_text(&card.repo.channel_or_source),
        ),
        (
            lang.tr("Scope", "Область"),
            safe_text(&card.repo.source_scope),
        ),
        (
            lang.tr("Repository ID", "ID репозитория"),
            card.repo
                .repo_id
                .as_deref()
                .map(safe_text)
                .unwrap_or_else(|| unknown.into()),
        ),
        (
            lang.tr("META generation", "Поколение META"),
            card.generation
                .map(|n| n.to_string())
                .unwrap_or_else(|| unknown.into()),
        ),
        (
            lang.tr("Packages", "Пакеты"),
            card.packages
                .map(|n| n.to_string())
                .unwrap_or_else(|| unknown.into()),
        ),
        (
            lang.tr("Cache", "Кэш"),
            card.cache_bytes
                .map(|n| crate::commands::tree::tui::ui::format_bytes(n, lang))
                .unwrap_or_else(|| unknown.into()),
        ),
    ] {
        lines.push(Line::styled(format!("  {label}: {value}"), theme.dim()));
    }
    if let Some(endpoint) = super::repo_card_data::data_endpoint(&card.repo) {
        lines.push(Line::styled(
            format!(
                "  {}: {endpoint}",
                lang.tr("Data endpoint / tracker", "Адрес данных / трекер")
            ),
            theme.dim(),
        ));
    }
    let hint = match card.mode {
        Mode::Confirm => lang.tr(
            "Apply changed fields? Remote changes require Write-Gate approval.",
            "Применить изменения? Удалённая запись требует Write-Gate.",
        ),
        Mode::Discard => lang.tr(
            "Discard unsaved changes?",
            "Отбросить несохранённые изменения?",
        ),
        Mode::Saving => lang.tr("Applying batch…", "Применение изменений…"),
        Mode::Edit => lang.tr(
            "Tab/↑↓ Field · ←→ Account/Enabled · Ctrl+S Review batch",
            "Tab/↑↓ Поле · ←→ Аккаунт/Включён · Ctrl+S Проверить",
        ),
        Mode::View => lang.tr("Ctrl+W / Esc Close", "Ctrl+W / Esc Закрыть"),
    };
    lines.push(Line::styled(hint, theme.accent()));
    if card.mode == Mode::Confirm
        && let Some(batch) = card.batch()
    {
        let fields: Vec<_> = batch
            .iter()
            .flat_map(|a| {
                let (kind, values) = a.parts();
                if kind == super::actions::ActionKind::Toggle {
                    vec!["enabled".to_owned()]
                } else {
                    values.values.keys().cloned().collect()
                }
            })
            .collect();
        lines.push(Line::styled(fields.join(" · "), theme.accent()));
    }
    if card.error {
        lines.push(Line::styled(lang.tr("Invalid fields or batch failed; partial writes may exist. Close and reopen before retry.", "Ошибка полей или пакета; часть записей могла пройти. Откройте карточку заново."), theme.accent()));
    }
    Paragraph::new(lines).render(
        Rect::new(
            inner.x,
            inner.y,
            inner.width,
            inner.height.saturating_sub(2),
        ),
        buf,
    );
    for (rect, label, _) in buttons(card, area, lang) {
        Paragraph::new(Line::styled(label, theme.accent())).render(rect, buf);
    }
}
