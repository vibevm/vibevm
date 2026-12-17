//! Caption drafts are session-only. File mode persists only an explicit source path.
use std::{
    cell::{Cell, RefCell},
    io::Read,
    path::Path,
};

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, MouseEvent};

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
    discard_buttons: Cell<[Rect; 2]>,
    mouse_area: Cell<Rect>,
}

impl Caption {
    pub fn new(mode: MessageMode, file: String) -> Self {
        Self {
            inline: String::new(),
            file,
            mode,
            editor: None,
            discard: false,
            discard_buttons: Cell::new([Rect::default(); 2]),
            mouse_area: Cell::new(Rect::default()),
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
                EditorOutcome::Keep
                | EditorOutcome::NavigateBack
                | EditorOutcome::NavigateForward
                | EditorOutcome::NavigateLastEdit => {}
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
        self.mouse_area.set(area);
        let mut switch = SegmentedSwitch::new(vec![
            lang.tr("File", "Файл").into(),
            lang.tr("Text", "Текст").into(),
        ])
        .focused(focused)
        .compact();
        switch.set_active(usize::from(self.mode == MessageMode::Text));
        if area.is_empty() {
            return;
        }
        let label = lang.tr("Description:", "Описание:");
        let offset = (ratatui_core::text::Span::raw(label).width() as u16 + 1).min(area.width);
        buf.set_stringn(
            area.x,
            area.y,
            label,
            usize::from(area.width),
            theme.title(),
        );
        switch.render(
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
                preview.x,
                preview.y,
                text,
                usize::from(preview.width),
                theme.dim(),
            );
        }
    }

    pub fn handle_editor_mouse(&mut self, event: MouseEvent) -> bool {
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
                self.inline = text;
                self.editor = None;
            }
            Some(EditorOutcome::Cancel) => self.editor = None,
            Some(EditorOutcome::PromptDiscard) => self.discard = true,
            _ => {}
        }
        true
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
                self.discard_buttons
                    .set(draw_discard_buttons(inner, buf, theme, lang));
            }
        }
    }
}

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
