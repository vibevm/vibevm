use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};

use super::{form_fields::FieldKind, forms::Form};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};

pub(super) fn draw(
    form: &Form,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    preview: &super::preview::View,
    raw: bool,
) {
    let desired = (form.fields.len().saturating_add(4)).min(u16::MAX as usize) as u16;
    let target = form.target_label();
    let title = if target.is_empty() {
        format!(" {} ", form.kind.label(lang))
    } else {
        format!(" {} · {} ", form.kind.label(lang), target)
    };
    let inner = Window::centered(
        area,
        buf,
        Line::styled(title, theme.title()),
        area.width.min(
            if area.width >= 76 && form.fields.iter().any(|f| f.id == "image") {
                110
            } else {
                76
            },
        ),
        area.height.min(desired.saturating_add(2)),
        theme,
    );
    if inner.width == 0 || inner.height == 0 {
        return;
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
    let rows = body.height.saturating_sub(2) as usize;
    let start = form.focus.saturating_add(1).saturating_sub(rows);
    for (row, field) in form.fields.iter().skip(start).take(rows).enumerate() {
        let value = match &field.kind {
            FieldKind::Text {
                value,
                secret: true,
                ..
            } => "*".repeat(value.chars().count()),
            FieldKind::Text { value, .. } => super::safe(value),
            FieldKind::Toggle(value) => if *value {
                lang.tr("Yes", "Да")
            } else {
                lang.tr("No", "Нет")
            }
            .to_owned(),
            FieldKind::Choice { options, index } => {
                options.get(*index).map(|v| v.1.clone()).unwrap_or_default()
            }
        };
        let selected = start + row == form.focus;
        let line = format!(
            "{} {}: {}",
            if selected { ">" } else { " " },
            field.label,
            value
        );
        buf.set_stringn(
            inner.x,
            inner.y + row as u16,
            line,
            body.width as usize,
            if selected {
                theme.selection()
            } else {
                theme.text()
            },
        );
    }
    if inner.height >= 2 {
        let msg = form.error.as_deref().unwrap_or(lang.tr(
            "Enter/Ctrl+S: submit · Esc: cancel",
            "Enter/Ctrl+S: сохранить · Esc: отмена",
        ));
        buf.set_stringn(
            inner.x,
            inner.y + inner.height - 1,
            msg,
            inner.width as usize,
            theme.text(),
        );
    }
}
