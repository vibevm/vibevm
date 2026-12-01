//! Caption drafts are session-only. File mode persists only an explicit source path.
use std::{cell::RefCell, io::Read, path::Path};

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};

use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{EditorOutcome, MarkdownEditor, MarkdownEditorConfig, SegmentedSwitch, Window},
    },
    workspace_tui::tui_store::contrib::MessageMode,
};

pub(super) struct Caption {
    pub inline: String,
    pub file: String,
    pub mode: MessageMode,
    editor: Option<RefCell<MarkdownEditor>>,
    discard: bool,
}

impl Caption {
    pub fn new(mode: MessageMode, file: String) -> Self {
        Self {
            inline: String::new(),
            file,
            mode,
            editor: None,
            discard: false,
        }
    }

    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn handle(&mut self, key: KeyEvent, base: &Path, lang: UiLang) -> bool {
        if self.discard {
            match key.code {
                KeyCode::Char('d') => {
                    self.editor = None;
                    self.discard = false;
                }
                KeyCode::Esc | KeyCode::Enter => self.discard = false,
                _ => {}
            }
            return true;
        }
        if let Some(editor) = &mut self.editor {
            match editor.get_mut().handle_key(key) {
                EditorOutcome::Accept(text) => {
                    self.inline = text;
                    self.editor = None;
                }
                EditorOutcome::Cancel => self.editor = None,
                EditorOutcome::PromptDiscard => self.discard = true,
                EditorOutcome::Keep => {}
            }
            return true;
        }
        match key.code {
            KeyCode::Left | KeyCode::Right => {
                self.mode = if self.mode == MessageMode::Text {
                    MessageMode::File
                } else {
                    MessageMode::Text
                };
            }
            KeyCode::Enter if self.mode == MessageMode::Text => {
                let config = MarkdownEditorConfig::telegram(
                    lang.tr("Post caption", "Подпись сообщения"),
                    lang,
                )
                .with_base_dir(base.to_path_buf());
                self.editor = Some(RefCell::new(MarkdownEditor::with_config(
                    self.inline.clone(),
                    config,
                )));
            }
            KeyCode::Backspace if self.mode == MessageMode::File => {
                self.file.pop();
            }
            KeyCode::Char(c)
                if self.mode == MessageMode::File
                    && !c.is_control()
                    && key.modifiers.is_empty() =>
            {
                self.file.push(c);
            }
            _ => return false,
        }
        true
    }

    pub fn validate(&self, base: &Path) -> Result<(), String> {
        if self.mode != MessageMode::File {
            return Ok(());
        }
        if self.file.is_empty() {
            return Err("Choose an explicit caption file or switch to Write text".into());
        }
        let path = base.join(&self.file);
        let metadata = std::fs::metadata(&path).map_err(|_| "Caption file unavailable")?;
        if !metadata.is_file() || metadata.len() > 65_536 {
            return Err("Caption must be a UTF-8 file up to 64 KiB".into());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|_| "Caption file unreadable")?
            .take(65_537)
            .read_to_end(&mut bytes)
            .map_err(|_| "Caption file unreadable")?;
        if bytes.len() > 65_536 || std::str::from_utf8(&bytes).is_err() {
            return Err("Caption must be a UTF-8 file up to 64 KiB".into());
        }
        Ok(())
    }

    pub fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang, focused: bool) {
        let mut switch = SegmentedSwitch::new(vec![
            lang.tr("Write text", "Написать текст").into(),
            lang.tr("Load from file", "Из файла").into(),
        ])
        .focused(focused);
        switch.set_active(usize::from(self.mode == MessageMode::File));
        switch.render(
            Rect {
                height: area.height.min(1),
                ..area
            },
            buf,
            theme,
        );
        if area.height > 1 {
            let text = if self.mode == MessageMode::File {
                self.file.clone()
            } else {
                format!(
                    "{} · {}",
                    self.inline.chars().count(),
                    lang.tr(
                        "Enter: edit (session-only)",
                        "Enter: редактор (только сеанс)"
                    )
                )
            };
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            buf.set_stringn(
                area.x,
                area.y + 1,
                text,
                usize::from(area.width),
                theme.dim(),
            );
        }
    }

    pub fn draw_editor(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        if let Some(editor) = &self.editor {
            editor.borrow_mut().render(area, buf, theme);
            if self.discard {
                let inner = Window::centered(
                    area,
                    buf,
                    Line::from(lang.tr("Discard changes?", "Отменить изменения?")),
                    60,
                    5,
                    theme,
                );
                buf.set_stringn(
                    inner.x,
                    inner.y,
                    lang.tr(
                        "[d] Discard · [Esc] Keep editing",
                        "[d] Отменить · [Esc] Продолжить",
                    ),
                    usize::from(inner.width),
                    theme.text(),
                );
            }
        }
    }
}
