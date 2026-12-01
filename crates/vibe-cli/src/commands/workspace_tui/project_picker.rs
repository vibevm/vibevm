//! Local directory entry for runtime project switching, also available before a tree exists.
use super::*;
use crate::commands::tree::tui::ui::Window;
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
        let inner = Window::centered(
            area,
            buf,
            l.tr("Open project directory", "Открыть каталог проекта"),
            76,
            7,
            &self.theme,
        );
        let mut lines = vec![
            format!(
                "{} {}",
                if picker.focus == 0 { "›" } else { " " },
                picker.path
            ),
            l.tr("Tab: select · Esc: cancel", "Tab: выбрать · Esc: отмена")
                .into(),
            format!(
                "{} OK     {} {}",
                if picker.focus == 1 { "›" } else { " " },
                if picker.focus == 2 { "›" } else { " " },
                l.tr("Cancel", "Отмена")
            ),
        ];
        if picker.invalid {
            lines.push(
                l.tr(
                    "Cannot open project. Check directory and vibe.toml.",
                    "Не удалось открыть проект. Проверьте каталог и vibe.toml.",
                )
                .into(),
            );
        }
        for (dy, line) in lines.iter().take(inner.height as usize).enumerate() {
            buf.set_stringn(
                inner.x,
                inner.y + dy as u16,
                line,
                inner.width as usize,
                self.theme.panel(),
            );
        }
    }
}
