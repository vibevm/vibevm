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
                1
            }
        })
        .sum::<usize>()
        .saturating_add(5)
        .min(u16::MAX as usize) as u16;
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
    }
    let rows = usize::from(body.height.saturating_sub(2));
    let focused = visible
        .iter()
        .position(|(i, _)| *i == form.focus)
        .unwrap_or(0);
    let height = |f: &super::form_fields::Field| {
        if matches!(f.kind, FieldKind::Message) {
            4usize
        } else {
            1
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
        if field.id == "destination" {
            let mut switch = crate::commands::tree::tui::ui::SegmentedSwitch::new(vec![
                lang.tr("Save to file", "Сохранить в файл").into(),
                lang.tr("Post to chat", "Отправить в чат").into(),
            ])
            .focused(selected);
            switch.set_active(usize::from(field.value() == "chat"));
            switch.render(
                Rect::new(body.x, body.y + row as u16, body.width, 1),
                buf,
                theme,
            );
            row += 1;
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
                lang.tr("Yes", "Да")
            } else {
                lang.tr("No", "Нет")
            }
            .into(),
            FieldKind::Choice { options, index } => {
                options.get(*index).map(|v| v.1.clone()).unwrap_or_default()
            }
            FieldKind::Message => String::new(),
        };
        let line = format!(
            "{} {}: {}",
            if selected { ">" } else { " " },
            field.label,
            value
        );
        buf.set_stringn(
            body.x,
            body.y + row as u16,
            line,
            usize::from(body.width),
            if selected {
                theme.selection()
            } else {
                theme.text()
            },
        );
        row += 1;
    }
    if inner.height >= 2 {
        let y = inner.y + inner.height - 2;
        let ok = lang.tr("[ OK ]", "[ ОК ]");
        let cancel = lang.tr("[ Cancel ]", "[ Отмена ]");
        buf.set_stringn(
            inner.x,
            y,
            ok,
            usize::from(inner.width),
            if form.focus == form.fields.len() {
                theme.selection()
            } else {
                theme.text()
            },
        );
        let x = inner.x.saturating_add(ok.chars().count() as u16 + 2);
        buf.set_stringn(
            x,
            y,
            cancel,
            usize::from(inner.right().saturating_sub(x)),
            if form.focus == form.fields.len() + 1 {
                theme.selection()
            } else {
                theme.text()
            },
        );
        let msg = form
            .error
            .as_deref()
            .unwrap_or(if form.text_edit.is_some() {
                lang.tr(
                    "Enter: finish edit · Esc: undo edit · Tab: next",
                    "Enter: закончить · Esc: отменить правку · Tab: далее",
                )
            } else {
                lang.tr(
                    "Tab/↑/↓: focus · Enter: edit / activate · Esc: cancel",
                    "Tab/↑/↓: выбор · Enter: изменить / выбрать · Esc: отмена",
                )
            });
        buf.set_stringn(
            inner.x,
            inner.y + inner.height - 1,
            msg,
            inner.width as usize,
            theme.text(),
        );
    }
}
