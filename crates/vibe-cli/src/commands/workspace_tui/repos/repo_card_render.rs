#![deny(unsafe_code)]
use super::surface::*;
use super::{
    data::{RepoKind, safe_text},
    repo_card::{Mode, RepoCard},
};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_widgets::paragraph::Paragraph;

fn profile(area: Rect, lang: UiLang) -> ModalSpec<'static> {
    let mut modal = spec(
        ModalKind::Form,
        lang.tr("Repository profile", "Профиль репозитория"),
        86,
    );
    modal.max_height = 24;
    modal.blocks.push(canvas(
        "                                                                                ",
        usize::from(area.height.min(22).saturating_sub(4)),
    ));
    modal
}
/// Render and mouse routing consume the same button rectangles.
pub(super) fn buttons(
    card: &RepoCard,
    area: Rect,
    lang: UiLang,
) -> Vec<(Rect, &'static str, KeyEvent)> {
    let inner = Modal::measure(area, &profile(area, lang), &Theme::default()).body;
    if inner.height < 2 {
        return Vec::new();
    }
    let labels: Vec<(&str, KeyCode, KeyModifiers)> = match card.mode {
        Mode::Confirm | Mode::Discard => return Vec::new(),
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
    let mut modal = profile(area, lang);
    modal.kind = if card.mode == Mode::View {
        ModalKind::Message
    } else {
        ModalKind::Form
    };
    modal.hint_entries = match card.mode {
        Mode::View => vec![hint("Esc", lang.tr("Close", "Закрыть"))],
        Mode::Edit => vec![
            hint("Tab", lang.tr("Field", "Поле")),
            hint("←/→", lang.tr("Account / enabled", "Аккаунт / включён")),
            hint("Ctrl+S", lang.tr("Review batch", "Проверить изменения")),
        ],
        _ => vec![],
    };
    let inner = Modal::paint(area, &modal, theme, buf).body;

    let status = if card.fields.enabled {
        lang.tr("● Enabled", "● Включён")
    } else {
        lang.tr("○ Disabled", "○ Отключён")
    };
    let mut lines = vec![Line::styled(
        format!(
            "{}  {}  {status}",
            safe_text(&card.repo.name),
            scope(&card.repo.badges(), lang)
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
    let fields = [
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
    ]
    .map(|(i, label, value, changed)| {
        (i, label, if changed { format!("{value} *") } else { value })
    });
    let mut field_area = inner;
    field_area.y += field_area.height.min(1);
    field_area.height = field_area.height.saturating_sub(3);
    let start = if editing {
        (card.focus + 1).saturating_sub(field_area.height.into())
    } else {
        0
    };
    let controls: Vec<_> = fields
        .iter()
        .skip(start)
        .map(|(i, label, value)| FormField {
            label,
            value,
            placeholder: "",
            caption: None,
            focused: editing && card.focus == *i,
            enabled: editing,
        })
        .collect();
    lines.extend((0..controls.len()).map(|_| Line::default()));
    let unknown = lang.tr("Unknown", "Неизвестно");
    for (label, value) in [
        (
            lang.tr("Channel / source", "Канал / источник"),
            safe_text(&card.repo.channel_or_source),
        ),
        (
            lang.tr("Scope", "Область"),
            scope(&card.repo.source_scope, lang),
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
    if card.mode == Mode::Saving {
        lines.push(Line::styled(
            lang.tr("Applying batch…", "Применение изменений…"),
            theme.context_primary(),
        ));
    }
    if card.error {
        lines.push(Line::styled(lang.tr("Invalid fields or batch failed; partial writes may exist. Close and reopen before retry.", "Ошибка полей или пакета; часть записей могла пройти. Откройте карточку заново."), theme.context_primary()));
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
    FieldGroup::paint(field_area, &controls, theme, buf);
    for (rect, label, _) in buttons(card, area, lang) {
        Paragraph::new(Line::styled(label, theme.context_primary())).render(rect, buf);
    }
}

pub(super) fn confirmation(
    card: &RepoCard,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    use crate::commands::tree::tui::ui::hit_map::HitTarget;
    if !matches!(card.mode, Mode::Confirm | Mode::Discard) {
        return;
    }
    hits.block(area);
    let discard = card.mode == Mode::Discard;
    let label = if discard {
        lang.tr("Discard changes", "Отбросить изменения")
    } else {
        lang.tr("Apply changes", "Применить изменения")
    };
    let mut modal = spec(
        if discard {
            ModalKind::Danger
        } else {
            ModalKind::Confirm
        },
        label,
        86,
    );
    let name = safe_text(&card.repo.name);
    modal.blocks.push(ModalBlock::Heading(&name));
    let fields = card
        .batch()
        .unwrap_or_default()
        .iter()
        .flat_map(|a| {
            let (kind, values) = a.parts();
            if kind == super::actions::ActionKind::Toggle {
                vec!["enabled".to_owned()]
            } else {
                values.values.keys().cloned().collect()
            }
        })
        .collect::<Vec<_>>()
        .join(" · ");
    if discard {
        modal.blocks.push(ModalBlock::Warning(lang.tr(
            "Discard unsaved changes?",
            "Отбросить несохранённые изменения?",
        )));
    } else {
        modal.blocks.push(ModalBlock::Paragraph(&fields));
        modal.blocks.push(ModalBlock::Note(lang.tr(
            "Remote changes require Write-Gate approval.",
            "Удалённая запись требует Write-Gate.",
        )));
    }
    let cancel = lang.tr("Cancel", "Отмена");
    modal.buttons = vec![
        button(cancel),
        ModalButton {
            destructive: discard,
            ..button(label)
        },
    ];
    modal.focused_button = 0;
    modal.hint_entries = vec![hint("n/Esc", cancel), hint("y", label)];
    let layout = Modal::paint(area, &modal, theme, buf);
    for (i, rect) in layout.buttons.into_iter().enumerate() {
        if rect.width as usize >= Line::raw(modal.buttons[i].label).width() + 4 {
            hits.push(
                rect,
                HitTarget::Key(
                    KeyCode::Char(if i == 0 { 'n' } else { 'y' }),
                    KeyModifiers::NONE,
                ),
            );
        }
    }
}
