//! Shared non-destructive caption source for forms and package profiles.
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::PathBuf,
};

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent,
};

use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{EditorOutcome, MarkdownEditor, MarkdownEditorConfig, SegmentedSwitch, Window},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MessageMode {
    #[default]
    Text,
    File,
}

pub(super) struct MessageSource {
    pub text_buffer: String,
    pub file_path: String,
    pub mode: MessageMode,
    base_dir: PathBuf,
    row: usize,
    validation: Option<Result<(usize, usize), String>>,
    editor: Option<RefCell<MarkdownEditor>>,
    discard: bool,
    discard_buttons: Cell<[Rect; 2]>,
    mouse_area: Cell<Rect>,
    file_edit: Option<super::forms::TextEdit>,
}

impl MessageSource {
    pub(super) fn new(text: impl Into<String>) -> Self {
        Self {
            text_buffer: text.into(),
            file_path: String::new(),
            mode: MessageMode::Text,
            base_dir: PathBuf::from("."),
            row: 0,
            validation: None,
            editor: None,
            discard: false,
            discard_buttons: Cell::new([Rect::default(); 2]),
            mouse_area: Cell::new(Rect::default()),
            file_edit: None,
        }
    }

    pub(super) fn set_base_dir(&mut self, base: PathBuf) {
        if self.base_dir != base {
            self.base_dir = base;
            self.refresh_file();
        }
    }

    pub(super) fn refresh_file(&mut self) {
        self.validation = if self.file_path.trim().is_empty() {
            None
        } else {
            Some(
                self.read_file()
                    .map(|text| (text.chars().count(), text.lines().count())),
            )
        };
    }

    fn read_file(&self) -> Result<String, String> {
        let path = self.base_dir.join(&self.file_path);
        let metadata = std::fs::metadata(&path).map_err(|_| "File unavailable".to_owned())?;
        if !metadata.is_file() || metadata.len() > 65_536 {
            return Err("Expected a UTF-8 file up to 64 KiB".into());
        }
        // Bound the read as well, including files that grow after metadata was read.
        use std::io::Read;
        let file = std::fs::File::open(path).map_err(|_| "File unreadable".to_owned())?;
        let mut bytes = Vec::new();
        file.take(65_537)
            .read_to_end(&mut bytes)
            .map_err(|_| "File unreadable".to_owned())?;
        if bytes.len() > 65_536 {
            return Err("Message file exceeds 64 KiB".into());
        }
        String::from_utf8(bytes).map_err(|_| "Message file is not UTF-8".into())
    }

    pub(super) fn append_values(
        &mut self,
        values: &mut BTreeMap<String, String>,
    ) -> Result<(), String> {
        values.remove("message");
        values.remove("message_file");
        match self.mode {
            MessageMode::Text if !self.text_buffer.trim().is_empty() => {
                values.insert("message".into(), self.text_buffer.clone());
            }
            MessageMode::File if !self.file_path.trim().is_empty() => {
                self.refresh_file();
                if let Some(Err(error)) = &self.validation {
                    return Err(error.clone());
                }
                values.insert(
                    "message_file".into(),
                    self.base_dir
                        .join(&self.file_path)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn editor_active(&self) -> bool {
        self.editor.is_some()
    }

    pub(super) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }
        if self.discard {
            match key.code {
                KeyCode::Char('d') if key.modifiers.is_empty() => {
                    self.editor = None;
                    self.discard = false;
                }
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('k') => self.discard = false,
                _ => {}
            }
            return true;
        }
        if let Some(editor) = &mut self.editor {
            let outcome = editor.get_mut().handle_key(key);
            match outcome {
                EditorOutcome::Accept(text) => {
                    self.text_buffer = text;
                    self.editor = None;
                }
                EditorOutcome::Cancel => self.editor = None,
                EditorOutcome::PromptDiscard => self.discard = true,
                EditorOutcome::Keep
                | EditorOutcome::NavigateBack
                | EditorOutcome::NavigateForward
                | EditorOutcome::NavigateLastEdit => {}
            }
            return true;
        }
        if self.mode == MessageMode::File
            && self.row == 1
            && super::forms::edit_text(&mut self.file_path, &mut self.file_edit, key)
        {
            self.refresh_file();
            return true;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return false;
        }
        if self.row == 0 {
            let mut switch = self.switch(lang, true);
            if switch.handle_key(key) {
                self.mode = if switch.active() == 0 {
                    MessageMode::File
                } else {
                    MessageMode::Text
                };
                self.refresh_file();
                return true;
            }
        }
        match key.code {
            KeyCode::Down if self.row == 0 => self.row = 1,
            KeyCode::Up if self.row == 1 => self.row = 0,
            KeyCode::Enter | KeyCode::Char('e') if self.mode == MessageMode::Text => {
                let config = MarkdownEditorConfig::telegram(
                    lang.tr("Post caption", "Подпись сообщения"),
                    lang,
                )
                .with_base_dir(self.base_dir.clone());
                self.editor = Some(RefCell::new(MarkdownEditor::with_config(
                    self.text_buffer.clone(),
                    config,
                )));
            }
            KeyCode::Enter if self.mode == MessageMode::File => {
                self.row = 1;
                super::forms::edit_text(&mut self.file_path, &mut self.file_edit, key);
            }
            _ => return false,
        }
        true
    }

    fn switch(&self, lang: UiLang, focused: bool) -> SegmentedSwitch {
        let mut switch = SegmentedSwitch::new(vec![
            lang.tr("File", "Файл").into(),
            lang.tr("Text", "Текст").into(),
        ])
        .focused(focused)
        .compact();
        switch.set_active(usize::from(self.mode == MessageMode::Text));
        switch
    }

    #[cfg(test)]
    fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        self.draw_focused(area, buf, theme, lang, true);
    }

    pub(super) fn draw_focused(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        focused: bool,
    ) {
        self.mouse_area.set(area);
        if area.is_empty() {
            return;
        }
        let label = lang.tr("Description:", "Описание:");
        let label_width = ratatui_core::text::Span::raw(label).width() as u16;
        buf.set_stringn(
            area.x,
            area.y,
            label,
            usize::from(area.width),
            theme.title(),
        );
        let offset = (label_width + 1).min(area.width);
        self.switch(lang, focused && self.row == 0).render(
            Rect::new(area.x + offset, area.y, area.width - offset, 1),
            buf,
            theme,
        );
        let preview = Rect::new(
            area.x + area.width.min(2),
            area.y + 1,
            area.width.saturating_sub(2),
            area.height.saturating_sub(1),
        );
        buf.set_style(preview, theme.surface());
        let lines: Vec<String> = match self.mode {
            MessageMode::Text => {
                let mut lines: Vec<_> = self.text_buffer.lines().take(2).map(super::safe).collect();
                while lines.len() < 2 {
                    lines.push(String::new());
                }
                lines.push(format!(
                    "{} chars · 1024 · {}",
                    self.text_buffer.chars().count(),
                    lang.tr("Enter/e: edit", "Enter/e: редактор")
                ));
                lines
            }
            MessageMode::File => vec![
                super::safe(&self.file_path),
                match &self.validation {
                    Some(Ok((chars, lines))) => format!("✓ {chars} chars · {lines} lines"),
                    Some(Err(error)) => format!("! {error}"),
                    None => lang
                        .tr("Enter a UTF-8 file path", "Укажите путь к файлу UTF-8")
                        .into(),
                },
            ],
        };
        for (i, line) in lines
            .iter()
            .take(usize::from(area.height.saturating_sub(1)))
            .enumerate()
        {
            buf.set_stringn(
                preview.x,
                preview.y + i as u16,
                line,
                usize::from(preview.width),
                if focused && self.row == 1 {
                    theme.selection()
                } else {
                    theme.text()
                },
            );
        }
    }

    pub(super) fn handle_editor_mouse(&mut self, event: MouseEvent) -> bool {
        if self.editor.is_none() {
            let area = self.mouse_area.get();
            if !area.contains((event.column, event.row).into()) {
                return false;
            }
            use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                let lang = crate::commands::tg_i18n::current_lang();
                let label = lang.tr("Description:", "Описание:");
                let start = area.x + ratatui_core::text::Span::raw(label).width() as u16 + 1;
                if event.row == area.y && event.column >= start {
                    let file_end = start
                        + ratatui_core::text::Span::raw(lang.tr("[File] ", "[Файл] ")).width()
                            as u16;
                    self.mode = if event.column < file_end {
                        MessageMode::File
                    } else {
                        MessageMode::Text
                    };
                } else if event.row > area.y && self.mode == MessageMode::Text {
                    self.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), lang);
                }
            }
            return true;
        }
        // A dirty-discard confirmation blocks every pointer event behind it.
        if self.discard {
            use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                let [discard, keep] = self.discard_buttons.get();
                let point = (event.column, event.row).into();
                if discard.contains(point) {
                    self.editor = None;
                    self.discard = false;
                    self.discard_buttons.set([Rect::default(); 2]);
                } else if keep.contains(point) {
                    self.discard = false;
                    self.discard_buttons.set([Rect::default(); 2]);
                }
            }
            return true;
        }
        let outcome = self
            .editor
            .as_mut()
            .map(|editor| editor.get_mut().handle_mouse(event));
        match outcome {
            Some(EditorOutcome::Accept(text)) => {
                self.text_buffer = text;
                self.editor = None;
            }
            Some(EditorOutcome::Cancel) => self.editor = None,
            Some(EditorOutcome::PromptDiscard) => self.discard = true,
            _ => {}
        }
        true
    }

    pub(super) fn draw_editor(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
    ) -> bool {
        let Some(editor) = &self.editor else {
            return false;
        };
        editor.borrow_mut().render(area, buf, theme);
        if self.discard {
            let inner = Window::centered(
                area,
                buf,
                Line::from(lang.tr("Discard editor changes?", "Отменить изменения редактора?")),
                62,
                5,
                theme,
            );
            self.discard_buttons
                .set(draw_discard_buttons(inner, buf, theme, lang));
        }
        true
    }
}

#[cfg(test)]
#[path = "message_source_tests.rs"]
mod tests;

fn draw_discard_buttons(inner: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) -> [Rect; 2] {
    let mut buttons = [Rect::default(); 2];
    if inner.is_empty() {
        return buttons;
    }
    let mut x = inner.x;
    for (index, label) in [
        lang.tr("[d] Discard", "[d] Отменить"),
        lang.tr("[Enter/Esc] Keep editing", "[Enter/Esc] Продолжить"),
    ]
    .into_iter()
    .enumerate()
    {
        let width = ratatui_core::text::Span::raw(label).width() as u16;
        // Never register a clipped destructive control.
        if width > inner.right().saturating_sub(x) {
            break;
        }
        buttons[index] = Rect::new(x, inner.y, width, 1);
        buf.set_stringn(
            x,
            inner.y,
            label,
            usize::from(width),
            if index == 0 {
                theme.danger()
            } else {
                theme.key()
            },
        );
        x = x.saturating_add(width + 2);
    }
    buttons
}
