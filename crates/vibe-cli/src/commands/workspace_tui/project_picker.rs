#![deny(unsafe_code)]
//! Local directory entry for runtime project switching, also available before a tree exists.
use super::*;
use crate::commands::tree::tui::ui::system::{
    form::FormField,
    hint_bar::HintEntry,
    modal::{Modal, ModalBlock, ModalButton, ModalKind, ModalSpec},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
#[derive(Default)]
pub(super) struct ProjectPicker {
    path: String,
    focus: usize,
    invalid: bool,
}
impl WorkspaceApp {
    pub(super) fn project_picker_event(&mut self, event: &Event) -> Option<Control<AppEvent>> {
        let picker = self.project_picker.as_mut()?;
        let Event::Key(k) = event else {
            return Some(Control::Continue);
        };
        if k.kind != KeyEventKind::Press {
            return Some(Control::Continue);
        }
        match k.code {
            KeyCode::Esc => self.project_picker = None,
            KeyCode::Tab | KeyCode::Down => picker.focus = (picker.focus + 1) % 3,
            KeyCode::BackTab | KeyCode::Up => picker.focus = (picker.focus + 2) % 3,
            KeyCode::Enter if picker.focus == 2 => self.project_picker = None,
            KeyCode::Enter if picker.focus == 1 => {
                let path = PathBuf::from(&picker.path);
                if !path.as_os_str().is_empty() && self.open_project_in_tree(&path).is_ok() {
                    self.project_picker = None;
                } else if let Some(p) = &mut self.project_picker {
                    p.invalid = true;
                    p.focus = 0;
                }
            }
            KeyCode::Backspace if picker.focus == 0 => {
                picker.path.pop();
                picker.invalid = false;
            }
            KeyCode::Char(c)
                if picker.focus == 0
                    && !k
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && !c.is_control()
                    && picker.path.len() < 4096 =>
            {
                picker.path.push(c);
                picker.invalid = false;
            }
            _ => {}
        }
        Some(Control::Changed)
    }
    pub(super) fn draw_project_picker(&self, area: Rect, buf: &mut Buffer) {
        let Some(picker) = &self.project_picker else {
            return;
        };
        let l = self.lang;
        let mut blocks = vec![ModalBlock::Fields(vec![FormField {
            label: l.tr("Directory", "Каталог"),
            value: &picker.path,
            placeholder: l.tr("Path to project directory", "Путь к каталогу проекта"),
            caption: None,
            focused: picker.focus == 0,
            enabled: true,
        }])];
        if picker.invalid {
            blocks.push(ModalBlock::Warning(l.tr(
                "Cannot open project. Check directory and vibe.toml.",
                "Не удалось открыть проект. Проверьте каталог и vibe.toml.",
            )));
        }
        let spec = ModalSpec {
            kind: ModalKind::Form,
            title: l.tr("Open project directory", "Открыть каталог проекта"),
            blocks,
            buttons: ["OK", l.tr("Cancel", "Отмена")]
                .into_iter()
                .map(|label| ModalButton {
                    label,
                    destructive: false,
                    enabled: true,
                })
                .collect(),
            focused_button: picker.focus.wrapping_sub(1),
            max_width: 76,
            max_height: 12,
            hint_entries: vec![
                HintEntry {
                    key: "Tab",
                    label: l.tr("Select", "Выбрать"),
                    priority: 1,
                    is_help: false,
                },
                HintEntry {
                    key: "Esc",
                    label: l.tr("Cancel", "Отмена"),
                    priority: 0,
                    is_help: false,
                },
            ],
        };
        Modal::paint(area, &spec, &self.theme, buf);
    }
}
