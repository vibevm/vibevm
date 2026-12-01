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
    let inner = inner.inner(ratatui_core::layout::Margin::new(2, 1));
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
    let rows = usize::from(body.height.saturating_sub(2));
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
    let label_width = visible
        .iter()
        .map(|(_, f)| ratatui_core::text::Span::raw(&f.label).width())
        .max()
        .unwrap_or(0)
        .min(usize::from(body.width / 2));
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
        let marker = if selected { "▸" } else { " " };
        let label = Line::from(vec![
            ratatui_core::text::Span::styled(format!("{marker} "), theme.accent()),
            ratatui_core::text::Span::styled(
                format!(
                    "{}{}: ",
                    field.label,
                    " ".repeat(
                        label_width
                            .saturating_sub(ratatui_core::text::Span::raw(&field.label).width())
                    )
                ),
                theme.dim(),
            ),
            ratatui_core::text::Span::styled(
                value,
                if selected {
                    theme.selection()
                } else {
                    theme.text()
                },
            ),
        ]);
        buf.set_line(body.x, body.y + row as u16, &label, body.width);
        row += height(field);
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
        if let Some(hits) = hits {
            for (x, label, index) in [
                (inner.x, ok, form.fields.len()),
                (x, cancel, form.fields.len() + 1),
            ] {
                let width = Line::raw(label).width() as u16;
                if x.saturating_add(width) <= inner.right() {
                    hits.push(
                        Rect::new(x, y, width, 1),
                        HitTarget::RepoForm {
                            index,
                            option: None,
                        },
                    );
                }
            }
        }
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
