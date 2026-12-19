#![deny(unsafe_code)]
//! Render-only package profile and batch confirmations.
use super::super::surface::*;
use super::{Dialog, PackageCard};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{Badge, Card, SectionHeader, StatusPill, StatusState, render_markdown},
    },
    workspace_tui::repos::preview,
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::paragraph::{Paragraph, Wrap};

#[cfg(test)]
pub(super) fn draw(
    card: &PackageCard,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &preview::View,
) {
    draw_impl(card, area, buf, theme, lang, preview, None);
}
pub(super) fn draw_with_hits(
    card: &PackageCard,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &preview::View,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    draw_impl(card, area, buf, theme, lang, preview, Some(hits));
}
fn draw_impl(
    card: &PackageCard,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &preview::View,
    mut hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
) {
    use crate::commands::tree::tui::ui::hit_map::HitTarget;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
    if let Some(hits) = hits.as_deref_mut() {
        hits.block(area);
        if card.in_view() && !card.dirty() {
            hits.push(area, HitTarget::Key(KeyCode::Esc, KeyModifiers::NONE));
        }
    }
    let mut modal = spec(
        if card.editing {
            ModalKind::Form
        } else {
            ModalKind::Message
        },
        lang.tr("Package profile", "Профиль пакета"),
        112,
    );
    modal.max_height = 36;
    let sample = " ".repeat(106);
    modal.blocks.push(canvas(
        &sample,
        usize::from(area.height.min(38).saturating_sub(6)),
    ));
    let layout = Modal::paint(area, &modal, theme, buf);
    let inner = layout.body;
    let [header, status, body, error, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(2),
    ])
    .areas(inner);
    if let Some(hits) = hits.as_deref_mut() {
        hits.block(layout.outer);
    }
    heading(card, header, buf, theme, lang);
    let changes = card.changes(lang);
    let label = if changes.is_empty() {
        lang.tr("Up to date", "Без изменений").to_owned()
    } else {
        format!(
            "{} {}: {}",
            changes.len(),
            lang.tr("unsaved changes", "несохранённых изменений"),
            changes.join(", ")
        )
    };
    StatusPill::new(
        label,
        if changes.is_empty() {
            StatusState::Active
        } else {
            StatusState::Warning
        },
    )
    .render(status, buf, theme);
    // Keep the hero above the main column on narrow terminals.
    let (hero, main) = if body.width >= 70 {
        let [hero, main] =
            Layout::horizontal([Constraint::Percentage(33), Constraint::Percentage(67)])
                .areas(body);
        (hero, main)
    } else {
        let [hero, main] =
            Layout::vertical([Constraint::Length(body.height.min(7)), Constraint::Min(0)])
                .areas(body);
        (hero, main)
    };
    hero_panel(card, hero, buf, theme, lang, preview);
    if card.editing {
        edit(card, main, buf, theme, lang, hits.as_deref_mut());
    } else {
        let [title, content] =
            Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(main);
        SectionHeader::new(lang.tr("Post / Description", "Пост / Описание"))
            .render(title, buf, theme);
        let safe = card
            .package
            .description
            .lines()
            .map(super::super::safe)
            .collect::<Vec<_>>()
            .join("\n");
        Paragraph::new(render_markdown(&safe, content.width, theme))
            .scroll((card.scroll, 0))
            .wrap(Wrap { trim: false })
            .render(content, buf);
    }
    if let Some(message) = &card.error {
        Paragraph::new(message.as_str())
            .style(theme.danger())
            .wrap(Wrap { trim: true })
            .render(error, buf);
    }
    if card.editing {
        let mut hints = vec![
            hint("Tab", lang.tr("Fields", "Поля")),
            hint("Enter", lang.tr("Edit / activate", "Изменить / выбрать")),
            hint("Esc", lang.tr("Back", "Назад")),
        ];
        if !card.dirty() {
            HintBar::gate_submit(&mut hints, "Enter", false);
            if card.error.is_none() {
                EmptyState::paint(
                    error,
                    lang.tr("No changes to apply", "Нет изменений для сохранения"),
                    None,
                    theme,
                    buf,
                );
            }
        }
        HintBar::paint(footer, &hints, true, theme, buf);
    } else {
        let mut entries = vec![];
        if card.tree_link {
            entries.push((
                hint(
                    &card.tree_key.0,
                    lang.tr("Open in Project Tree", "Открыть в дереве проекта"),
                ),
                card.tree_key.1,
            ));
        }
        let key = |code| {
            Some(ratatui_crossterm::crossterm::event::KeyEvent::new(
                code,
                KeyModifiers::NONE,
            ))
        };
        if card.writable() {
            entries.push((
                hint("e", lang.tr("Edit Profile", "Редактировать")),
                key(KeyCode::Char('e')),
            ));
        }
        for (k, label, c) in [
            ("I", lang.tr("Install", "Установить"), 'I'),
            ("s", lang.tr("Share", "Поделиться"), 's'),
            ("v", lang.tr("Cover", "Обложка"), 'v'),
            ("V", lang.tr("Zoom", "Увеличить"), 'V'),
        ] {
            entries.push((hint(k, label), key(KeyCode::Char(c))));
        }
        if card.writable() {
            entries.push((
                hint("d", lang.tr("Remove", "Удалить")),
                key(KeyCode::Char('d')),
            ));
        }
        entries.push((hint("Esc", lang.tr("Close", "Закрыть")), key(KeyCode::Esc)));
        let mut start = 0;
        for y in footer.y..footer.bottom() {
            let hints: Vec<_> = entries[start..].iter().map(|(h, _)| *h).collect();
            let plan = HintBar::paint(
                Rect {
                    y,
                    height: 1,
                    ..footer
                },
                &hints,
                true,
                theme,
                buf,
            );
            for h in &plan {
                if let Some(hits) = hits.as_deref_mut()
                    && let Some(k) = entries[start + h.original_index].1
                {
                    hits.push(
                        Rect::new(h.x, y, h.width, 1),
                        HitTarget::Key(k.code, k.modifiers),
                    );
                }
            }
            if let Some(last) = plan.last() {
                start += last.original_index + 1;
            }
        }
        if let Some(local) = &card.local_hint
            && card.error.is_none()
        {
            buf.set_line(error.x, error.y, &Line::from(local.clone()), error.width);
        }
    }
    if let Some(dialog) = card.dialog {
        if let Some(hits) = hits.as_deref_mut() {
            hits.block(area);
        }
        confirmation(card, dialog, area, buf, theme, lang, hits);
    }
}

fn heading(card: &PackageCard, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let [title, version, backend, mode] = Layout::horizontal([
        Constraint::Min(12),
        Constraint::Length(14),
        Constraint::Length(14),
        Constraint::Length(20),
    ])
    .areas(area);
    Paragraph::new(format!(
        "{}/{}",
        super::super::safe(&card.package.group),
        super::super::safe(&card.package.name)
    ))
    .style(theme.title())
    .render(title, buf);
    Badge::accent(super::super::safe(&card.package.version)).render(version, buf, theme);
    Badge::neutral(card.repo.kind.badge()).render(backend, buf, theme);
    if card.editing {
        StatusPill::new(lang.tr("EDIT MODE", "РЕДАКТИРОВАНИЕ"), StatusState::Info)
            .render(mode, buf, theme);
    }
}

fn hero_panel(
    card: &PackageCard,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    view: &preview::View,
) {
    let [image, stats] =
        Layout::vertical([Constraint::Percentage(48), Constraint::Percentage(52)]).areas(area);
    preview::panel(image, view, true, false, buf, theme, lang);
    let mut details = Card::new(Line::styled(lang.tr(" Package ", " Пакет "), theme.title()));
    details.push(
        lang.tr("Version", "Версия"),
        super::super::safe(&card.package.version),
    );
    details.push(
        lang.tr("Kind", "Тип"),
        super::super::safe(&card.package.kind),
    );
    details.push(
        lang.tr("Scope", "Область"),
        scope(&card.repo.source_scope, lang),
    );
    let hash: String = card
        .package
        .content_sha256
        .as_deref()
        .unwrap_or("—")
        .chars()
        .take(12)
        .collect();
    details.push("SHA-256", super::super::safe(&hash));
    details.push(
        lang.tr("Repository", "Репозиторий"),
        super::super::safe(&card.repo.name),
    );
    details.push(
        lang.tr("Channel", "Канал"),
        super::super::safe(&card.repo.channel_or_source),
    );
    if let Some(account) = &card.repo.account {
        details.push(lang.tr("Account", "Аккаунт"), super::super::safe(account));
    }
    details.render(stats, buf, theme);
}

fn edit(
    card: &PackageCard,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    mut hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
) {
    let area = area.inner(ratatui_core::layout::Margin::new(1, 0));
    let [body, actions] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(area);
    let height = |index: usize| if index == 0 { 5usize } else { 2 };
    let mut start = 0;
    let focused = card.focus.min(card.save_focus().saturating_sub(1));
    while start < focused && (start..=focused).map(height).sum::<usize>() > usize::from(body.height)
    {
        start += 1;
    }
    let mut y = body.y;
    if start == 0 {
        let caption = Rect::new(body.x, y, body.width, body.height.min(4));
        card.message
            .draw_focused(caption, buf, theme, lang, card.focus == 0);
        y = y.saturating_add(caption.height + 1);
    }
    let on = |v| {
        if v {
            lang.tr("Yes", "Да").to_owned()
        } else {
            lang.tr("No", "Нет").to_owned()
        }
    };
    let mut fields = vec![
        (
            lang.tr("META description", "Описание META"),
            super::super::safe(&card.description),
        ),
        (
            lang.tr("Cover image", "Обложка"),
            super::super::safe(&card.image),
        ),
        (
            lang.tr("Replace package files", "Заменить файлы пакета"),
            on(card.replace),
        ),
    ];
    if card.replace {
        fields.extend([
            (
                lang.tr("Package directory", "Каталог пакета"),
                super::super::safe(&card.package_dir),
            ),
            ("ZIP", on(card.zip)),
            (
                lang.tr("Delete old archive posts", "Удалить старые посты архива"),
                on(card.delete_old),
            ),
        ]);
    }
    fields.push((
        lang.tr("Publish new META post", "Опубликовать новый пост META"),
        on(card.new_meta),
    ));
    for (index, (label, value)) in fields.iter().enumerate().skip(start.saturating_sub(1)) {
        if y >= body.bottom() {
            break;
        }
        let row = Rect::new(body.x, y, body.width, 1);
        if let Some(hits) = hits.as_deref_mut() {
            hits.push(
                row,
                crate::commands::tree::tui::ui::hit_map::HitTarget::PackageField(index + 1),
            );
        }
        FieldGroup::paint(
            row,
            &[FormField {
                label,
                value,
                placeholder: "",
                focused: card.focus == index + 1,
                enabled: true,
                caption: None,
            }],
            theme,
            buf,
        );
        y += 2;
    }
    let [ok, cancel] =
        Layout::horizontal([Constraint::Percentage(65), Constraint::Percentage(35)]).areas(actions);
    Paragraph::new(lang.tr("[ OK · Review changes ]", "[ ОК · Проверить изменения ]"))
        .style(if !card.dirty() {
            theme.button_disabled()
        } else if card.focus == card.save_focus() {
            theme.selection()
        } else {
            theme.text()
        })
        .render(ok, buf);
    Paragraph::new(lang.tr("[ Cancel ]", "[ Отмена ]"))
        .style(if card.focus == card.save_focus() + 1 {
            theme.selection()
        } else {
            theme.text()
        })
        .render(cancel, buf);
    if let Some(hits) = hits {
        use crate::commands::tree::tui::ui::hit_map::HitTarget;
        if card.dirty() {
            super::mouse::label_hits(
                ok,
                buf,
                lang.tr("[ OK · Review changes ]", "[ ОК · Проверить изменения ]"),
                HitTarget::PackageField(card.save_focus()),
                hits,
            );
        }
        super::mouse::label_hits(
            cancel,
            buf,
            lang.tr("[ Cancel ]", "[ Отмена ]"),
            HitTarget::PackageField(card.save_focus() + 1),
            hits,
        );
    }
}

fn confirmation(
    card: &PackageCard,
    dialog: Dialog,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
) {
    let title = match dialog {
        Dialog::Save => lang.tr(" Confirm Batch Changes ", " Подтвердить изменения "),
        Dialog::Discard => lang.tr(
            " Discard unsaved changes? ",
            " Сбросить несохранённые изменения? ",
        ),
    };
    let changes = card.changes(lang);
    let target = format!(
        "{} · {}",
        super::super::safe(&card.repo.name),
        super::super::safe(card.target.coordinate.as_deref().unwrap_or(""))
    );
    let mut lines: Vec<Line<'static>> = changes
        .into_iter()
        .map(|change| Line::raw(format!("• {change}")))
        .collect();
    if dialog == Dialog::Save {
        if card.caption_changed() {
            let caption = if card.message.mode == super::super::message_source::MessageMode::Text {
                card.message.text_buffer.clone()
            } else {
                format!(
                    "{}: {}",
                    lang.tr("From file", "Из файла"),
                    card.message.file_path
                )
            };
            lines.push(Line::raw(format!("  {}", super::super::safe(&caption))));
        }
        if card.description != card.package.description {
            lines.push(Line::raw(format!(
                "  META: {}",
                super::super::safe(&card.description)
            )));
        }
        if !card.image.is_empty() {
            lines.push(Line::raw(format!(
                "  {}: {}",
                lang.tr("Cover", "Обложка"),
                super::super::safe(&card.image)
            )));
        }
        if card.replace {
            lines.push(Line::raw(format!(
                "  ZIP: {} · {}: {}",
                card.zip,
                lang.tr("Delete old", "Удалить старые"),
                card.delete_old
            )));
        }
        lines.push(Line::styled(lang.tr("Applied in order; an error stops the batch. Already applied changes cannot be rolled back.", "Применяется по порядку; ошибка остановит пакет. Уже применённое нельзя отменить."), theme.warning()));
    }
    let summary = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let danger = dialog == Dialog::Discard || card.replace;
    let mut modal = spec(
        if danger {
            ModalKind::Danger
        } else {
            ModalKind::Confirm
        },
        title.trim(),
        88,
    );
    modal.blocks = vec![
        ModalBlock::Heading(&target),
        ModalBlock::Paragraph(&summary),
    ];
    let accept = if dialog == Dialog::Save {
        lang.tr("Apply changes", "Применить изменения")
    } else {
        lang.tr("Discard changes", "Сбросить изменения")
    };
    modal.buttons = vec![
        button(lang.tr("Cancel", "Отмена")),
        ModalButton {
            destructive: danger,
            ..button(accept)
        },
    ];
    modal.focused_button = usize::from(card.confirm);
    modal.hint_entries = vec![
        hint("Tab", lang.tr("Select", "Выбрать")),
        hint("Enter", lang.tr("Activate", "Нажать")),
        hint("Esc", lang.tr("Cancel", "Отмена")),
    ];
    let layout = Modal::paint(area, &modal, theme, buf);
    if let Some(hits) = hits {
        for (i, rect) in layout.buttons.into_iter().enumerate() {
            if rect.width as usize >= Line::raw(modal.buttons[i].label).width() + 4 {
                hits.push(
                    rect,
                    crate::commands::tree::tui::ui::hit_map::HitTarget::PackageDialog(i == 1),
                );
            }
        }
    }
}
