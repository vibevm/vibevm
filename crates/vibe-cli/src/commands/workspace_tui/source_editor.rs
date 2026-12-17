#![deny(unsafe_code)]
use super::{Buffer, EditorPrefs, Rect, Theme, UiLang};
use crate::commands::tree::tui::{
    settings::ui_prefs::{MinimapStylePref, MinimapWidthPref},
    ui::{editor::*, window::Window},
};
use SourceEditorOutcome::*;
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M, MouseButton, MouseEvent,
    MouseEventKind,
};
use std::{io::Read, ops::Range, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SourceEditorOutcome {
    Keep,
    Save,
    PromptDiscard,
    Cancel,
    NavigateBack,
    NavigateForward,
}
enum SourceOverlay {
    Menu {
        selected: usize,
    },
    Find {
        query: String,
        replace: Option<String>,
        focus_replace: bool,
    },
    Goto {
        input: String,
    },
}
const MENU: [(&str, K, M); 8] = [
    ("Save (Ctrl+S)", K::Char('s'), M::CONTROL),
    ("Find (Ctrl+F)", K::Char('f'), M::CONTROL),
    ("Replace (Ctrl+H)", K::Char('h'), M::CONTROL),
    ("Go to line (Ctrl+G)", K::Char('g'), M::CONTROL),
    ("Toggle wrap (Alt+Z)", K::Char('z'), M::ALT),
    ("Minimap (Alt+V)", K::Char('v'), M::ALT),
    ("Back (Alt+Left)", K::Left, M::ALT),
    ("Forward (Alt+Right)", K::Right, M::ALT),
];
pub(super) struct SourceEditor {
    widget: TextEditorWidget,
    title: String,
    lang: UiLang,
    prefs: EditorPrefs,
    plain_only: bool,
    minimap_style: MinimapStyle,
    minimap_width: MinimapWidth,
    minimap_visible: bool,
    overlay: Option<SourceOverlay>,
    osc52: Option<String>,
    last_minimap_rect: Rect,
    capabilities: MinimapCapabilities,
    last_match: Option<usize>,
}
impl SourceEditor {
    pub(super) fn open(
        mut file: std::fs::File,
        size: u64,
        path: &Path,
        lang: UiLang,
        prefs: EditorPrefs,
    ) -> anyhow::Result<Self> {
        let mut bytes = Vec::new();
        file.by_ref().take(8192).read_to_end(&mut bytes)?;
        let plain =
            match encoding::classify_open(usize::try_from(size).unwrap_or(usize::MAX), &bytes) {
                OpenClass::Binary => anyhow::bail!("Binary file — open with F3 Viewer"),
                OpenClass::TooLarge { bytes } => {
                    anyhow::bail!("File exceeds 100 MiB ({bytes} B) — open with F3 Viewer")
                }
                OpenClass::PlainOnly => true,
                OpenClass::Full => false,
            };
        file.take(size.saturating_sub(bytes.len() as u64) + 1)
            .read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() as u64 == size, "File changed while opening");
        let doc = TextDocument::from_bytes(&bytes, Some(path.to_owned()));
        Ok(Self::from_document(
            doc,
            path.display().to_string(),
            lang,
            prefs,
            plain,
        ))
    }
    pub(super) fn from_document(
        doc: TextDocument,
        title: String,
        lang: UiLang,
        prefs: EditorPrefs,
        plain_only: bool,
    ) -> Self {
        let mut widget = TextEditorWidget::new(doc);
        if std::env::var_os("SSH_CONNECTION").is_some() {
            widget.set_clipboard_mode(ClipboardMode::Osc52);
        }
        let mut ed = Self {
            widget,
            title,
            lang,
            prefs,
            plain_only,
            minimap_style: MinimapStyle::default(),
            minimap_width: MinimapWidth::default(),
            minimap_visible: false,
            overlay: None,
            osc52: None,
            last_minimap_rect: Rect::default(),
            capabilities: Default::default(),
            last_match: None,
        };
        ed.apply_prefs(prefs);
        ed
    }
    #[cfg(test)]
    pub(super) fn from_text(
        text: &str,
        title: &str,
        lang: UiLang,
        prefs: EditorPrefs,
        plain_only: bool,
    ) -> Self {
        Self::from_document(
            TextDocument::from_str(text, None),
            title.into(),
            lang,
            prefs,
            plain_only,
        )
    }
    pub(super) fn position(&self) -> EditorPosition {
        self.widget.position(0)
    }
    pub(super) fn restore_position(&mut self, mut pos: EditorPosition) {
        pos.line = pos.line.min(self.document().len_lines() - 1);
        pos.scroll_top = pos.scroll_top.min(pos.line);
        self.widget.restore_position(pos);
    }
    pub(super) fn is_dirty(&self) -> bool {
        self.document().dirty()
    }
    pub(super) fn mark_saved(&mut self) {
        self.widget.document_mut().mark_saved();
    }
    pub(super) fn document(&self) -> &TextDocument {
        self.widget.document()
    }
    pub(super) fn to_bytes(&self) -> Vec<u8> {
        self.document().to_bytes()
    }
    pub(super) fn minimap_style(&self) -> MinimapStyle {
        self.minimap_style
    }
    pub(super) fn minimap_visible(&self) -> bool {
        self.minimap_visible
    }
    pub(super) fn take_osc52_sequence(&mut self) -> Option<String> {
        self.osc52.take()
    }
    pub(super) fn apply_prefs(&mut self, prefs: EditorPrefs) {
        self.prefs = prefs;
        self.minimap_style = match prefs.minimap_style {
            MinimapStylePref::Braille => MinimapStyle::Braille,
            MinimapStylePref::HalfBlock => MinimapStyle::HalfBlock,
            MinimapStylePref::Overview => MinimapStyle::Overview,
            MinimapStylePref::Off => MinimapStyle::Off,
        };
        self.minimap_width = match prefs.minimap_width {
            MinimapWidthPref::Normal => MinimapWidth::Normal,
            MinimapWidthPref::Narrow => MinimapWidth::Narrow,
            MinimapWidthPref::Wide => MinimapWidth::Wide,
        };
        self.minimap_visible = prefs.minimap_visible;
        self.sync_margin();
    }
    fn margin(&self) -> MinimapProvider {
        MinimapProvider::new(
            self.document().rope().clone(),
            MinimapConfig {
                style: self.minimap_style(),
                width: self.minimap_width,
                visible: self.minimap_visible && !self.plain_only,
                capabilities: self.capabilities,
            },
        )
    }
    fn sync_margin(&mut self) {
        self.widget.set_right_margin(Box::new(self.margin()));
    }
    fn close(&self) -> SourceEditorOutcome {
        if self.is_dirty() {
            PromptDiscard
        } else {
            Cancel
        }
    }
    pub(super) fn handle_key(&mut self, key: KeyEvent) -> SourceEditorOutcome {
        if key.kind == KeyEventKind::Release {
            return Keep;
        }
        if let Some(overlay) = self.overlay.take() {
            return self.overlay_key(overlay, key);
        }
        match (key.code, key.modifiers) {
            (K::F(2), M::NONE) => {
                self.overlay = Some(SourceOverlay::Menu { selected: 0 });
                return Keep;
            }
            (K::Left, M::ALT) => return NavigateBack,
            (K::Right, M::ALT) => return NavigateForward,
            (K::F(10) | K::Esc, M::NONE) | (K::Char('w'), M::CONTROL) => return self.close(),
            _ => {}
        }
        let version = self.document().version();
        let action = self.widget.handle_key(KeyStroke {
            code: key.code,
            modifiers: key.modifiers,
        });
        if self.document().version() != version {
            self.sync_margin();
            self.reveal_cursor();
        }
        match action {
            EditorAction::SaveRequested => return Save,
            EditorAction::CloseRequested => return self.close(),
            EditorAction::FindRequested | EditorAction::ReplaceRequested => {
                self.last_match = None;
                self.overlay = Some(SourceOverlay::Find {
                    query: String::new(),
                    replace: (action == EditorAction::ReplaceRequested).then(String::new),
                    focus_replace: false,
                });
            }
            EditorAction::GotoLineRequested => {
                self.overlay = Some(SourceOverlay::Goto {
                    input: String::new(),
                })
            }
            EditorAction::ToggleMinimapRequested => {
                self.prefs.minimap_visible = !self.minimap_visible;
                self.apply_prefs(self.prefs);
            }
            EditorAction::Osc52(seq) => self.osc52 = Some(seq),
            EditorAction::Edited(_) | EditorAction::None => {}
        }
        Keep
    }
    fn reveal_cursor(&mut self) {
        let pos = self.position();
        let height = usize::from(self.last_minimap_rect.height.max(1));
        self.widget.set_scroll_top(
            pos.scroll_top
                .clamp((pos.line + 1).saturating_sub(height), pos.line),
        );
    }
    fn jump(&mut self, at: usize) {
        let (line, col) = self.document().line_col(at);
        self.restore_position(EditorPosition {
            line,
            col,
            ..self.position()
        });
        self.reveal_cursor();
    }
    fn replace(&mut self, range: Range<usize>, text: &str) {
        let cursor = range.start + text.chars().count();
        let before = self.widget.selections().clone();
        self.widget.document_mut().replace_range(
            range,
            text,
            before,
            SelectionSet::point(cursor),
            "replace",
        );
        self.jump(cursor);
        self.sync_margin();
        self.last_match = None;
    }
    fn find(&mut self, query: &str, replacement: Option<&str>, all: bool) {
        let opts = SearchOptions::default();
        let rope = self.document().rope();
        if all {
            if let Some(text) = replacement
                && let Ok((result, count)) = search::replace_all(rope, query, text, opts)
                && count > 0
            {
                self.replace(0..self.document().len_chars(), &result);
            }
            return;
        }
        let cursor = self.widget.selections().primary().head;
        let start = cursor + usize::from(replacement.is_none() && self.last_match == Some(cursor));
        if let Ok(Some(hit)) = search::find_next(rope, query, start, opts) {
            if let Some(text) = replacement
                && hit.start == cursor
            {
                self.replace(hit, text);
            } else {
                self.last_match = Some(hit.start);
                self.jump(hit.start);
            }
        }
    }
    fn overlay_key(&mut self, mut overlay: SourceOverlay, key: KeyEvent) -> SourceEditorOutcome {
        if key.code == K::Esc {
            return Keep;
        }
        match &mut overlay {
            SourceOverlay::Menu { selected } => match key.code {
                K::F(2) => return Keep,
                K::Up => *selected = (*selected + MENU.len() - 1) % MENU.len(),
                K::Down => *selected = (*selected + 1) % MENU.len(),
                K::Enter => {
                    let (_, code, mods) = MENU[*selected];
                    return self.handle_key(KeyEvent::new(code, mods));
                }
                _ => {}
            },
            SourceOverlay::Goto { input } => match key.code {
                K::Char(c) if c.is_ascii_digit() => input.push(c),
                K::Backspace => {
                    input.pop();
                }
                K::Enter => {
                    if let Ok(n) = input.parse::<usize>() {
                        self.restore_position(EditorPosition {
                            line: n.saturating_sub(1),
                            col: 0,
                            ..self.position()
                        });
                        self.reveal_cursor();
                        return Keep;
                    }
                }
                _ => {}
            },
            SourceOverlay::Find {
                query,
                replace,
                focus_replace,
            } => match (key.code, key.modifiers) {
                (K::Tab, _) if replace.is_some() => *focus_replace = !*focus_replace,
                (K::Enter, _) => self.find(query, replace.as_deref(), false),
                (K::Char('a'), M::ALT) if replace.is_some() => {
                    self.find(query, replace.as_deref(), true)
                }
                (code, M::NONE | M::SHIFT) => {
                    let field = if *focus_replace {
                        replace.as_mut().unwrap_or(query)
                    } else {
                        self.last_match = None;
                        query
                    };
                    match code {
                        K::Char(c) => field.push(c),
                        K::Backspace => {
                            field.pop();
                        }
                        _ => {}
                    }
                }
                _ => {}
            },
        }
        self.overlay = Some(overlay);
        Keep
    }
    pub(super) fn handle_mouse(&mut self, m: MouseEvent) -> SourceEditorOutcome {
        if matches!(self.overlay, Some(SourceOverlay::Menu { .. })) {
            return Keep;
        }
        let rows = self.document().len_lines();
        let top = self.widget.scroll_top();
        let row = match m.kind {
            MouseEventKind::Down(MouseButton::Left)
                if self.last_minimap_rect.contains((m.column, m.row).into()) =>
            {
                self.margin()
                    .row_for_click(m.row, self.last_minimap_rect, rows)
            }
            MouseEventKind::ScrollUp => top.saturating_sub(3),
            MouseEventKind::ScrollDown => (top + 3).min(rows - 1),
            _ => return Keep,
        };
        self.widget.set_scroll_top(row);
        Keep
    }
    pub(super) fn handle_paste(&mut self, text: &str) {
        let text = clipboard::sanitize_paste(text, text.len());
        match &mut self.overlay {
            Some(SourceOverlay::Find {
                query,
                replace,
                focus_replace,
            }) => {
                self.last_match = None;
                let field = if *focus_replace {
                    replace.as_mut().unwrap_or(query)
                } else {
                    query
                };
                field.push_str(&text);
            }
            Some(SourceOverlay::Goto { input }) => {
                input.extend(text.chars().filter(char::is_ascii_digit))
            }
            Some(SourceOverlay::Menu { .. }) => {}
            None => {
                for c in text.chars() {
                    self.widget.execute(EditorCommand::InsertChar(c));
                }
                self.sync_margin();
                self.reveal_cursor();
            }
        }
    }
    pub(super) fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let dirty = if self.is_dirty() { "* " } else { "" };
        let plain = if self.plain_only {
            "[PLAIN >10 MiB] "
        } else {
            ""
        };
        buf.set_stringn(
            area.x,
            area.y,
            format!("{dirty}{plain}{}", self.title),
            area.width as usize,
            theme.panel(),
        );
        let bar = match &self.overlay {
            Some(SourceOverlay::Find {
                query,
                replace,
                focus_replace,
            }) => {
                let marker = if *focus_replace { "" } else { ">" };
                let suffix = replace
                    .as_ref()
                    .map(|r| {
                        format!(
                            "  {}Replace: {r}  Alt+A: All",
                            if *focus_replace { ">" } else { "" }
                        )
                    })
                    .unwrap_or_default();
                Some(format!("{marker}Find: {query}{suffix}"))
            }
            Some(SourceOverlay::Goto { input }) => Some(format!("Go to line: {input}")),
            _ => None,
        };
        let mut body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
        if let Some(bar) = bar
            && body.height > 0
        {
            body.height -= 1;
            buf.set_stringn(
                area.x,
                body.bottom(),
                bar,
                area.width as usize,
                theme.panel(),
            );
        }
        self.capabilities = MinimapCapabilities {
            area_width: area.width,
            supports_braille: true,
            tier: theme.tier(),
        };
        let margin = self.margin();
        let width = margin.width(theme).min(body.width);
        let first_frame = self.last_minimap_rect.height == 0;
        self.last_minimap_rect = Rect::new(
            body.right() - width,
            body.y,
            width,
            body.height - u16::from(body.height >= 2),
        );
        self.widget.set_right_margin(Box::new(margin));
        if first_frame {
            self.reveal_cursor();
        }
        self.widget.draw(body, theme, buf);
        if let Some(SourceOverlay::Menu { selected }) = self.overlay {
            let title = if matches!(self.lang, UiLang::En) {
                " Editor "
            } else {
                " Редактор "
            };
            let inner = Window::centered(area, buf, title, 32, MENU.len() as u16 + 2, theme);
            for (i, (label, _, _)) in MENU.iter().take(inner.height as usize).enumerate() {
                let prefix = if selected == i { ">" } else { " " };
                buf.set_stringn(
                    inner.x,
                    inner.y + i as u16,
                    format!("{prefix} {label}"),
                    inner.width as usize,
                    theme.panel(),
                );
            }
        }
    }
}
use super::{Event, file_edit_session::SessionEditor};
use crate::commands::tree::tui::ui::EditorOutcome;
impl SessionEditor {
    pub(super) fn is_dirty(&self) -> bool {
        match self {
            Self::Source(e) => e.is_dirty(),
            Self::Markdown(e) => e.is_dirty(),
        }
    }
    pub(super) fn take_osc52_sequence(&mut self) -> Option<String> {
        match self {
            Self::Source(e) => e.take_osc52_sequence(),
            Self::Markdown(e) => e.take_osc52_sequence(),
        }
    }
    pub(super) fn input(&mut self, event: &Event) -> SourceEditorOutcome {
        match self {
            Self::Source(e) => match event {
                Event::Key(k) => e.handle_key(*k),
                Event::Mouse(m) => e.handle_mouse(*m),
                Event::Paste(text) => {
                    e.handle_paste(text);
                    Keep
                }
                _ => Keep,
            },
            Self::Markdown(e) => {
                let outcome = match event {
                    Event::Key(k) => e.handle_key(*k),
                    Event::Mouse(m) => e.handle_mouse(*m),
                    Event::Paste(text) => {
                        e.handle_paste(text);
                        return Keep;
                    }
                    _ => return Keep,
                };
                match outcome {
                    EditorOutcome::Accept(_) => Save,
                    EditorOutcome::Cancel => Cancel,
                    EditorOutcome::PromptDiscard => PromptDiscard,
                    EditorOutcome::Keep => Keep,
                }
            }
        }
    }
}
#[cfg(test)]
#[path = "source_editor_tests.rs"]
mod source_editor_tests;
