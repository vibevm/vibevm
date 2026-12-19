#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};

use super::surface::*;
use super::{form_fields::FieldKind, forms::Form};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};

pub(super) fn draw(
    form: &Form,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &super::preview::View,
    raw: bool,
) {
    draw_impl(form, area, buf, theme, lang, preview, raw, None);
}
#[expect(
    clippy::too_many_arguments,
    reason = "render context plus optional hit recorder"
)]
pub(super) fn draw_with_hits(
    form: &Form,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &super::preview::View,
    raw: bool,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    draw_impl(form, area, buf, theme, lang, preview, raw, Some(hits));
}
#[expect(
    clippy::too_many_arguments,
    reason = "render context plus optional hit recorder"
)]
fn draw_impl(
    form: &Form,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &super::preview::View,
    raw: bool,
    mut hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
) {
    use crate::commands::tree::tui::ui::hit_map::HitTarget;
    let visible: Vec<_> = form
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| form.field_visible(f))
        .collect();
    let desired = visible
        .iter()
        .map(|(_, f)| {
            if matches!(f.kind, FieldKind::Message) {
                4
            } else {
                2
            }
        })
        .sum::<usize>()
        .saturating_add(10)
        .min(u16::MAX as usize) as u16;
    let target = form.target_label();
    let title = if target.is_empty() {
        format!(" {} ", form.kind.label(lang))
    } else {
        format!(" {} · {} ", form.kind.label(lang), target)
    };
    let image = form.fields.iter().any(|f| f.id == "image");
    let mut modal = spec(ModalKind::Form, title.trim(), if image { 110 } else { 76 });
    let required = visible.iter().find_map(|(_, f)| {
        if let FieldKind::Text {
            required: true,
            value,
            ..
        } = &f.kind
            && value.trim().is_empty()
        {
            Some(format!(
                "{}: {}",
                f.label,
                lang.tr("Required field", "Обязательное поле")
            ))
        } else {
            None
        }
    });
    // Only consult the cached file result here. Submission revalidates the file.
    let mut values: std::collections::BTreeMap<_, _> = visible
        .iter()
        .filter(|(_, f)| !matches!(f.kind, FieldKind::Message))
        .map(|(_, f)| (f.id.to_owned(), f.value()))
        .collect();
    let message_error = if visible
        .iter()
        .any(|(_, f)| matches!(f.kind, FieldKind::Message))
    {
        match form.message.mode {
            super::message_source::MessageMode::Text => {
                values.insert("message".into(), form.message.text_buffer.clone())
            }
            super::message_source::MessageMode::File => {
                values.insert("message_file".into(), form.message.file_path.clone())
            }
        };
        form.message.cached_error()
    } else {
        None
    };
    let invalid = required
        .as_deref()
        .or(message_error)
        .or_else(|| form.validation_error(&values, lang));
    let reason = form.error.as_deref().or(invalid);
    let enabled = invalid.is_none();
    let width = visible
        .iter()
        .map(|(_, f)| Line::raw(&f.label).width() + Line::raw(f.value()).width().max(28) + 8)
        .max()
        .unwrap_or(36)
        .max(if image { 100 } else { 48 })
        .min(104);
    let sample = " ".repeat(width);
    modal
        .blocks
        .push(canvas(&sample, usize::from(desired.saturating_sub(6))));
    modal.buttons = vec![
        ModalButton {
            enabled,
            ..button(lang.tr("OK", "ОК"))
        },
        button(lang.tr("Cancel", "Отмена")),
    ];
    modal.focused_button = form
        .focus
        .checked_sub(form.fields.len())
        .unwrap_or(usize::MAX);
    modal.hint_entries = vec![
        hint("Tab", lang.tr("Next", "Далее")),
        hint(
            "Enter",
            if form.text_edit.is_some() {
                lang.tr("Finish edit", "Закончить")
            } else {
                lang.tr("Edit / activate", "Изменить / выбрать")
            },
        ),
        hint(
            "Esc",
            if form.text_edit.is_some() {
                lang.tr("Undo edit", "Отменить правку")
            } else {
                lang.tr("Cancel", "Отмена")
            },
        ),
    ];
    HintBar::gate_submit(&mut modal.hint_entries, "Enter", enabled);
    let layout = Modal::paint(area, &modal, theme, buf);
    if let Some(hits) = hits.as_deref_mut() {
        for (i, rect) in layout.buttons.iter().enumerate() {
            if usize::from(rect.width) >= Line::raw(modal.buttons[i].label).width() + 4 {
                hits.push(
                    *rect,
                    HitTarget::RepoForm {
                        index: form.fields.len() + i,
                        option: None,
                    },
                );
            }
        }
    }
    let mut inner = layout.body;
    if inner.is_empty() {
        return;
    }
    if let Some(reason) = reason {
        inner.height -= 1;
        buf.set_string(
            inner.x,
            inner.bottom(),
            crate::commands::tree::tui::ui::system::wrap::truncate_tail(
                reason,
                inner.width.into(),
                theme.tier(),
            ),
            theme.status_warn(),
        );
    }
    let (body, panel) = if form.fields.iter().any(|f| f.id == "image") {
        super::preview::split(inner)
    } else {
        (inner, None)
    };
    if let Some(panel) = panel {
        super::preview::panel(
            panel,
            preview,
            false,
            matches!(form.kind, super::actions::ActionKind::Share) || raw,
            buf,
            theme,
            lang,
        );
    }
    let mut body = body;
    if let Some(defaults) = &form.defaults {
        let header = defaults
            .detected
            .as_ref()
            .map(|d| format!("{} ({})", d.coordinate(), d.kind));
        for line in header.iter().chain(defaults.replace_hint.iter()) {
            if body.height <= 2 {
                break;
            }
            buf.set_stringn(
                body.x,
                body.y,
                super::safe(line),
                usize::from(body.width),
                theme.title(),
            );
            body.y += 1;
            body.height -= 1;
        }
        body.y += body.height.min(1);
        body.height = body.height.saturating_sub(1);
    }
    let rows = usize::from(body.height);
    let focused = visible
        .iter()
        .position(|(i, _)| *i == form.focus)
        .unwrap_or(0);
    let height = |f: &super::form_fields::Field| {
        if matches!(f.kind, FieldKind::Message) {
            4usize
        } else {
            2
        }
    };
    let mut start = 0;
    while start < focused
        && visible[start..=focused]
            .iter()
            .map(|(_, f)| height(f))
            .sum::<usize>()
            > rows
    {
        start += 1;
    }
    let mut row = 0usize;
    for (index, field) in visible.iter().skip(start) {
        if row >= rows {
            break;
        }
        let selected = *index == form.focus;
        if let Some(hits) = hits.as_deref_mut() {
            hits.push(
                Rect::new(body.x, body.y + row as u16, body.width, 1),
                HitTarget::RepoForm {
                    index: *index,
                    option: None,
                },
            );
        }
        if matches!(field.kind, FieldKind::Message) {
            let h = height(field).min(rows - row);
            form.message.draw_focused(
                Rect::new(body.x, body.y + row as u16, body.width, h as u16),
                buf,
                theme,
                lang,
                selected,
            );
            row += h;
            continue;
        }
        if matches!(field.id, "destination" | "data_transport") {
            let (labels, active) = if field.id == "data_transport" {
                (
                    ["Telegram", lang.tr("BitTorrent", "Торрент")],
                    usize::from(field.value() == "torrent"),
                )
            } else {
                (
                    [
                        lang.tr("Save to file", "Сохранить в файл"),
                        lang.tr("Post to chat", "Отправить в чат"),
                    ],
                    usize::from(field.value() == "chat"),
                )
            };
            let mut switch = crate::commands::tree::tui::ui::SegmentedSwitch::new(
                labels.iter().map(|label| (*label).into()).collect(),
            )
            .focused(selected);
            switch.set_active(active);
            let switch_y = body.y + row as u16 + u16::from(field.id == "data_transport");
            if switch_y >= body.y.saturating_add(rows as u16) {
                break;
            }
            if field.id == "data_transport" {
                buf.set_stringn(
                    body.x,
                    body.y + row as u16,
                    &field.label,
                    usize::from(body.width),
                    theme.dim(),
                );
            }
            if let Some(hits) = hits.as_deref_mut() {
                let mut x = body.x;
                for (option, label) in labels.into_iter().enumerate() {
                    let glyph = if option == active {
                        theme.glyphs().flag_on
                    } else {
                        theme.glyphs().flag_off
                    };
                    let width = Line::raw(format!("[{glyph} {label}]")).width() as u16;
                    if x.saturating_add(width) <= body.right() {
                        hits.push(
                            Rect::new(x, switch_y, width, 1),
                            HitTarget::RepoForm {
                                index: *index,
                                option: Some(option),
                            },
                        );
                    }
                    x = x.saturating_add(width + 1);
                }
            }
            switch.render(Rect::new(body.x, switch_y, body.width, 1), buf, theme);
            row += height(field);
            continue;
        }
        let value = match &field.kind {
            FieldKind::Text {
                value,
                secret: true,
                ..
            } => "*".repeat(value.chars().count()),
            FieldKind::Text { value, .. } => super::safe(value),
            FieldKind::Toggle(value) => if *value {
                lang.tr("[✓] Yes", "[✓] Да")
            } else {
                lang.tr("[ ] No", "[ ] Нет")
            }
            .into(),
            FieldKind::Choice { options, index } => options
                .get(*index)
                .map(|v| format!("[{}]", v.1))
                .unwrap_or_default(),
            FieldKind::Message => String::new(),
        };
        let field = FormField {
            label: &field.label,
            value: &value,
            placeholder: "",
            caption: None,
            focused: selected,
            enabled: true,
        };
        FieldGroup::paint(
            Rect::new(body.x, body.y + row as u16, body.width, 1),
            &[field],
            theme,
            buf,
        );
        row += 2;
    }
}
