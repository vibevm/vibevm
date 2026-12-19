#![deny(unsafe_code)]
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            DangerModalState,
            hit_map::{HitMap, HitTarget},
            system::{form::FormField, hint_bar::HintEntry, modal::*, table::*},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};

pub(crate) fn hint<'a>(key: &'a str, label: &'a str) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority: 0,
        is_help: key == "?",
    }
}
pub(crate) fn button(label: &str) -> ModalButton<'_> {
    ModalButton {
        label,
        enabled: true,
        destructive: false,
    }
}
pub(crate) fn field<'a>(label: &'a str, value: &'a str, focused: bool) -> FormField<'a> {
    FormField {
        label,
        value,
        focused,
        placeholder: "",
        enabled: true,
        caption: None,
    }
}
pub(crate) fn column(id: &'static str, title: &str, min: u16, drop_rank: Option<u8>) -> TableCol {
    TableCol {
        id,
        title: title.into(),
        min,
        weight: u16::from(id == "name"),
        align: if matches!(id, "size" | "count" | "generation") {
            TableAlign::Right
        } else {
            TableAlign::Left
        },
        truncate: TruncateMode::Tail,
        drop_rank,
    }
}

/// Only complete enabled controls are actionable. M1 can shorten a label on narrow screens.
pub(crate) fn control(
    layout: &ModalLayout,
    spec: &ModalSpec<'_>,
    i: usize,
    theme: &Theme,
) -> Option<Rect> {
    let r = *layout.buttons.get(i)?;
    let marker = if theme.tier().uses_ascii_frames() && spec.focused_button == i {
        2
    } else {
        0
    };
    (usize::from(r.width) >= Line::raw(spec.buttons[i].label).width() + 4 + marker).then_some(r)
}

pub(crate) fn danger_hits(
    layout: &ModalLayout,
    spec: &ModalSpec<'_>,
    state: &DangerModalState,
    theme: &Theme,
    hits: &mut HitMap,
) {
    for i in 0..2 {
        if let Some(rect) = control(layout, spec, i, theme) {
            hits.push(
                rect,
                HitTarget::Danger {
                    prompt: state.prompt_id(),
                    approve: i == 1,
                },
            );
        }
    }
}

pub(crate) fn danger<'a>(
    lang: UiLang,
    state: &DangerModalState,
    action: &'a str,
    blocks: Vec<ModalBlock<'a>>,
) -> ModalSpec<'a> {
    ModalSpec {
        kind: ModalKind::Danger,
        title: lang.tr("DANGER ZONE", "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ"),
        blocks,
        buttons: vec![
            button(lang.tr("Cancel", "Отмена")),
            ModalButton {
                destructive: true,
                ..button(action)
            },
        ],
        focused_button: usize::from(state.confirmed_selected),
        max_width: 92,
        max_height: 26,
        hint_entries: vec![
            hint("Enter", lang.tr("Choose", "Выбрать")),
            hint("Tab", lang.tr("Switch", "Сменить")),
            hint("Esc", lang.tr("Cancel", "Отмена")),
        ],
    }
}

/// Keep table columns aligned even when the monochrome cursor consumes one cell.
pub(crate) fn table_row(
    mut row: Rect,
    selected: bool,
    focused: bool,
    theme: &Theme,
    buf: &mut Buffer,
) -> Rect {
    use crate::commands::tree::tui::ui::system::cursor::{CursorState, paint_row_bg};
    let state = match (selected, focused) {
        (true, true) => CursorState::Active,
        (true, false) => CursorState::Inactive,
        _ => CursorState::None,
    };
    let content = paint_row_bg(row, state, theme, buf);
    if theme.tier().uses_ascii_frames() && row.width > 0 {
        row.x += 1;
        row.width -= 1;
        row
    } else {
        content
    }
}
