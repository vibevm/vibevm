//! Render-only package profile and batch confirmations.
use super::{Dialog, PackageCard};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{Badge, Card, SectionHeader, StatusPill, StatusState, Window, render_markdown},
    },
    workspace_tui::repos::preview,
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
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
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Package profile ", " Профиль пакета "),
            theme.title(),
        ),
        area.width.min(112),
        area.height.saturating_sub(2).min(36),
        theme,
    );
    let inner = inner.inner(ratatui_core::layout::Margin::new(2, 1));
    let [header, status, body, error, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(2),
    ])
    .areas(inner);
    if let Some(hits) = hits.as_deref_mut() {
        hits.block(inner);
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
    let help = if card.editing {
        lang.tr(
            "↑/↓/Tab Fields · Enter Edit / OK / Cancel · Esc Back",
            "↑/↓/Tab Поля · Enter Изменить / ОК / Отмена · Esc Назад",
        )
    } else if card.writable() {
        lang.tr("[e] Edit Profile  [I] Install  [s] Share  [v] Cover  [V] Zoom  [d] Remove  [Esc] Close", "[e] Редактировать  [I] Установить  [s] Поделиться  [v] Обложка  [V] Увеличить  [d] Удалить  [Esc] Закрыть")
    } else {
        lang.tr("Read only · [I] Install  [s] Share  [v] Cover  [V] Zoom  [Esc] Close", "Только чтение · [I] Установить  [s] Поделиться  [v] Обложка  [V] Увеличить  [Esc] Закрыть")
    };
    let tree_label = format!(
        "[{}] ↩ {}",
        card.tree_key.0,
        lang.tr("Open in Project Tree", "Открыть в дереве проекта")
    );
    let help = if card.tree_link && !card.editing {
        format!("{tree_label} · {help}")
    } else {
        help.to_owned()
    };
    let mut help_line = vec![];
    if card.in_view()
        && let Some(hint) = &card.local_hint
    {
        help_line.push(hint.clone());
    }
    help_line.push(Span::raw(help));
    Paragraph::new(Line::from(help_line))
        .style(theme.key())
        .wrap(Wrap { trim: true })
        .render(footer, buf);
    if let Some(hits) = hits.as_deref_mut()
        && !card.editing
    {
        if card.tree_link
            && let Some(key) = card.tree_key.1
        {
            super::mouse::label_hits(
                footer,
                buf,
                &tree_label,
                HitTarget::Key(key.code, key.modifiers),
                hits,
            );
        }
        for (label, code) in [
            (
                lang.tr("[e] Edit Profile", "[e] Редактировать"),
                KeyCode::Char('e'),
            ),
            (lang.tr("[I] Install", "[I] Установить"), KeyCode::Char('I')),
            (lang.tr("[s] Share", "[s] Поделиться"), KeyCode::Char('s')),
            (lang.tr("[v] Cover", "[v] Обложка"), KeyCode::Char('v')),
            (lang.tr("[V] Zoom", "[V] Увеличить"), KeyCode::Char('V')),
            (lang.tr("[d] Remove", "[d] Удалить"), KeyCode::Char('d')),
            (lang.tr("[Esc] Close", "[Esc] Закрыть"), KeyCode::Esc),
        ] {
            super::mouse::label_hits(
                footer,
                buf,
                label,
                HitTarget::Key(code, KeyModifiers::NONE),
                hits,
            );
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
        super::super::safe(&card.repo.source_scope),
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
    let on = |value| if value { "[✓]" } else { "[ ]" };
    let mut fields = vec![
        format!(
            "{}: {}",
            lang.tr("META description", "Описание META"),
            super::super::safe(&card.description)
        ),
        format!(
            "{}: {}",
            lang.tr("Cover image", "Обложка"),
            super::super::safe(&card.image)
        ),
        format!(
            "{} {}",
            on(card.replace),
            lang.tr("Replace package files", "Заменить файлы пакета")
        ),
    ];
    if card.replace {
        fields.push(format!(
            "{}: {}",
            lang.tr("Package directory", "Каталог пакета"),
            super::super::safe(&card.package_dir)
        ));
        fields.push(format!("{} ZIP", on(card.zip)));
        fields.push(format!(
            "{} {}",
            on(card.delete_old),
            lang.tr("Delete old archive posts", "Удалить старые посты архива")
        ));
    }
    fields.push(format!(
        "{} {}",
        on(card.new_meta),
        lang.tr("Publish new META post", "Опубликовать новый пост META")
    ));
    for (index, text) in fields.into_iter().enumerate().skip(start.saturating_sub(1)) {
        if y >= body.bottom() {
            break;
        }
        if let Some(hits) = hits.as_deref_mut() {
            hits.push(
                Rect::new(body.x, y, body.width, 1),
                crate::commands::tree::tui::ui::hit_map::HitTarget::PackageField(index + 1),
            );
        }
        Paragraph::new(text)
            .style(if card.focus == index + 1 {
                theme.selection()
            } else {
                theme.text()
            })
            .render(Rect::new(body.x, y, body.width, 1), buf);
        y += 2;
    }
    let [ok, cancel] =
        Layout::horizontal([Constraint::Percentage(65), Constraint::Percentage(35)]).areas(actions);
    Paragraph::new(lang.tr("[ OK · Review changes ]", "[ ОК · Проверить изменения ]"))
        .style(if card.focus == card.save_focus() {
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
        super::mouse::label_hits(
            ok,
            buf,
            lang.tr("[ OK · Review changes ]", "[ ОК · Проверить изменения ]"),
            HitTarget::PackageField(card.save_focus()),
            hits,
        );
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
    let height = (changes.len() as u16)
        .saturating_add(9)
        .min(area.height.saturating_sub(2));
    let inner = Window::centered(
        area,
        buf,
        Line::styled(title, theme.title()),
        area.width.min(88),
        height,
        theme,
    );
    let [target, summary, actions] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(inner);
    Paragraph::new(format!(
        "{} · {}",
        super::super::safe(&card.repo.name),
        super::super::safe(card.target.coordinate.as_deref().unwrap_or(""))
    ))
    .style(theme.title())
    .render(target, buf);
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
    Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .render(summary, buf);
    let accept = if dialog == Dialog::Save {
        lang.tr("OK · Save & Apply", "ОК · Сохранить и применить")
    } else {
        lang.tr("Discard", "Сбросить")
    };
    let cancel = if dialog == Dialog::Save {
        lang.tr("Cancel", "Отмена")
    } else {
        lang.tr("Keep editing", "Продолжить редактирование")
    };
    let buttons = if card.confirm {
        format!("[{accept}]    {cancel}    ←/→ · Enter")
    } else {
        format!(" {accept}    [{cancel}]    ←/→ · Enter")
    };
    Paragraph::new(buttons)
        .style(theme.key())
        .render(actions, buf);
    if let Some(hits) = hits {
        use crate::commands::tree::tui::ui::hit_map::HitTarget;
        super::mouse::label_hits(actions, buf, accept, HitTarget::PackageDialog(true), hits);
        super::mouse::label_hits(actions, buf, cancel, HitTarget::PackageDialog(false), hits);
    }
}
