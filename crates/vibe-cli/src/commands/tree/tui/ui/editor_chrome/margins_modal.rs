#![deny(unsafe_code)]
use super::{
    ruler::{DocLayoutDelta, RulerAction},
    sheet::{self, SheetSpec},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::{
            form::FormField,
            modal::{Modal, ModalBlock, ModalButton, ModalKind, ModalLayout, ModalSpec},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::KeyCode;

pub(crate) struct MarginsModal {
    draft: DocLayoutDelta,
    focus: usize,
}
impl MarginsModal {
    pub fn open(draft: DocLayoutDelta, locked: bool) -> Result<Self, RulerAction> {
        if locked {
            return Err(RulerAction::LockedNotice);
        }
        Ok(Self { draft, focus: 0 })
    }
    pub fn preview(&self) -> DocLayoutDelta {
        self.draft
    }
    pub fn key(&mut self, code: KeyCode, locked: bool) -> RulerAction {
        if code == KeyCode::Esc {
            return RulerAction::Cancelled;
        }
        if locked {
            return RulerAction::LockedNotice;
        }
        let d = &mut self.draft;
        match code {
            KeyCode::Tab | KeyCode::Down => self.focus = (self.focus + 1) % 5,
            KeyCode::BackTab | KeyCode::Up => self.focus = (self.focus + 4) % 5,
            KeyCode::Left | KeyCode::Right => {
                let step = if code == KeyCode::Left { -1 } else { 1 };
                let i = self.focus;
                let (field, min, max) = match i {
                    4 => (&mut d.text_width, 40, 160),
                    0 | 1 => (&mut d.margins[i], 0, 16),
                    _ => (&mut d.margins[i], 0, 4),
                };
                let old = *field;
                *field = field.saturating_add_signed(step).clamp(min, max);
                let delta = i32::from(*field) - i32::from(old);
                if (i < 2 || i == 4) && delta != 0 {
                    let width = d.width() + delta;
                    let center = (i32::from(d.sheet_right_offset) + i32::from(d.sheet_left_offset))
                        .div_euclid(2);
                    d.sheet_left_offset = (center - width / 2) as i16;
                    d.sheet_right_offset = (center + width - width / 2) as i16;
                }
            }
            KeyCode::Enter => return RulerAction::CommitDocLayout(*d),
            _ => {}
        }
        RulerAction::None
    }
    pub fn paint(&self, area: Rect, l: UiLang, theme: &Theme, buf: &mut Buffer) -> ModalLayout {
        let d = self.draft;
        let [pad_left, pad_right, pad_top, pad_bottom] = d.margins;
        let actual = sheet::plan(
            area,
            SheetSpec {
                pad_left,
                pad_right,
                pad_top,
                pad_bottom,
                text_width: d.text_width,
                ..Default::default()
            },
        )
        .text
        .width;
        let reference = d.reference(actual, l);
        let values =
            [pad_left, pad_right, pad_top, pad_bottom, d.text_width].map(|n| n.to_string());
        let fields = [
            l.tr("Left", "Слева"),
            l.tr("Right", "Справа"),
            l.tr("Top", "Сверху"),
            l.tr("Bottom", "Снизу"),
            l.tr("Text width", "Ширина текста"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, label)| FormField {
            label,
            value: &values[i],
            placeholder: "",
            caption: None,
            focused: self.focus == i,
            enabled: true,
        })
        .collect();
        let spec = ModalSpec {
            kind: ModalKind::Form,
            title: l.tr("Margins", "Поля"),
            blocks: vec![
                ModalBlock::Fields(fields),
                ModalBlock::Note(&reference),
                ModalBlock::Note(l.tr("Tab: field · ←/→: adjust", "Tab: поле · ←/→: изменить")),
            ],
            buttons: [
                l.tr("Enter: apply", "Enter: применить"),
                l.tr("Esc: cancel", "Esc: отмена"),
            ]
            .into_iter()
            .map(|label| ModalButton {
                label,
                destructive: false,
                enabled: true,
            })
            .collect(),
            focused_button: usize::MAX,
            max_width: 66,
            max_height: 20,
            hint_entries: vec![],
        };
        let layout = Modal::paint(area, &spec, theme, buf);
        if let Some(&button) = layout.buttons.first() {
            buf.set_style(
                button,
                ratatui_core::style::Style::new().add_modifier(ratatui_core::style::Modifier::BOLD),
            );
        }
        layout
    }
}
