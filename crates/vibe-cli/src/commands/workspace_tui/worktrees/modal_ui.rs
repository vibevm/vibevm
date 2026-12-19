#![deny(unsafe_code)]
use super::*;
pub(super) use crate::commands::tree::tui::ui::system::{
    form::FormField, hint_bar::HintEntry, modal::*,
};
pub(super) fn hint<'a>(key: &'a str, label: &'a str) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority: 1,
        is_help: false,
    }
}
pub(super) fn field<'a>(label: &'a str, value: &'a str, placeholder: &'a str) -> ModalBlock<'a> {
    ModalBlock::Fields(vec![FormField {
        label,
        value,
        placeholder,
        focused: true,
        enabled: true,
        caption: None,
    }])
}
pub(super) fn spec<'a>(
    lang: UiLang,
    kind: ModalKind,
    title: &'a str,
    blocks: Vec<ModalBlock<'a>>,
    action: &'a str,
    enabled: bool,
) -> ModalSpec<'a> {
    let cancel = lang.tr("Cancel", "Отмена");
    let mut buttons = vec![ModalButton {
        label: action,
        enabled,
        destructive: kind == ModalKind::Danger,
    }];
    let mut hint_entries = vec![];
    if kind != ModalKind::Message {
        buttons.push(ModalButton {
            label: cancel,
            enabled: true,
            destructive: false,
        });
    }
    if kind == ModalKind::Danger {
        buttons.reverse();
        hint_entries.push(hint("Tab", lang.tr("Choose", "Выбор")));
    } else if enabled {
        hint_entries.push(hint("Enter", action));
    }
    hint_entries.push(hint(
        "Esc",
        if kind == ModalKind::Message {
            action
        } else {
            cancel
        },
    ));
    ModalSpec {
        kind,
        title,
        blocks,
        buttons,
        focused_button: if kind == ModalKind::Form {
            usize::MAX
        } else {
            0
        },
        max_width: 120,
        max_height: u16::MAX,
        hint_entries,
    }
}
pub(super) fn picker(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    p: &super::super::changes::ChangesProviderState,
) {
    // The provider owns its interactive layout; reserve its full body inside the M1 scrim.
    let rows = " ".repeat(usize::from(area.width.saturating_sub(8)))
        + &"\n".repeat(usize::from(area.height.saturating_sub(5)));
    let dialog = ModalSpec {
        kind: ModalKind::List,
        title: lang.tr("Changes", "Изменения"),
        blocks: vec![ModalBlock::Paragraph(&rows)],
        buttons: vec![],
        focused_button: 0,
        max_width: area.width,
        max_height: area.height,
        hint_entries: vec![],
    };
    let layout = Modal::paint(area, &dialog, theme, buf);
    if !layout.body.is_empty() {
        p.draw(layout.body, buf, theme, lang);
    }
}
