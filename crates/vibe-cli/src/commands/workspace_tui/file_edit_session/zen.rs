#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{
    EditorWidthMode, PreviewMode,
    editor::{MinimapStyle, MinimapWidth, WrapMode},
    system::{style::SystemStyle, wrap},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

enum Display {
    Source {
        minimap: (bool, MinimapStyle, MinimapWidth),
        chrome: ([bool; 3], WrapMode, usize, u16),
    },
    Markdown {
        mode: PreviewMode,
        width: EditorWidthMode,
        column: u16,
        preview: usize,
    },
}
pub(super) struct EditorZenState {
    shell: ShellMode,
    position: EditorPosition,
    display: Display,
    hint_until: Option<Instant>,
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn editor_zen(&self) -> bool {
        self.file_edit.as_ref().is_some_and(|s| s.zen.is_some())
    }
    pub(in crate::commands::workspace_tui) fn zen_deadline(&self) -> Option<Instant> {
        self.file_edit.as_ref()?.zen.as_ref()?.hint_until
    }
    pub(in crate::commands::workspace_tui) fn expire_zen_hint(&mut self, now: Instant) -> bool {
        self.file_edit
            .as_mut()
            .and_then(|s| s.zen.as_mut())
            .is_some_and(|z| z.hint_until.take_if(|until| now >= *until).is_some())
    }
    pub(in crate::commands::workspace_tui) fn toggle_editor_zen(&mut self, now: Instant) {
        let Some(s) = self.file_edit.as_mut() else {
            return;
        };
        if s.prompt.is_some() {
            return;
        }
        let position = s.location().position;
        if let Some(z) = s.zen.take() {
            self.mode = z.shell;
            let unchanged = (position.line, position.col) == (z.position.line, z.position.col);
            match (&mut s.editor, z.display) {
                (
                    Source(e),
                    Display::Source {
                        minimap,
                        mut chrome,
                    },
                ) => {
                    e.zen = false;
                    e.widget.zen_dim = false;
                    (e.minimap_visible, e.minimap_style, e.minimap_width) = minimap;
                    if unchanged {
                        e.widget.set_scroll_top(z.position.scroll_top);
                        e.viewport_restored = true;
                    } else {
                        chrome.2 = 0;
                        chrome.3 = 0;
                    }
                    e.widget.restore_display(chrome);
                }
                (
                    Markdown(e),
                    Display::Markdown {
                        mode,
                        width,
                        column,
                        preview,
                    },
                ) => {
                    e.zen_dim = false;
                    e.width_mode = width;
                    e.column_width = column;
                    e.zen_view(
                        false,
                        mode,
                        preview,
                        if unchanged {
                            z.position.scroll_top
                        } else {
                            position.scroll_top
                        },
                    );
                }
                _ => unreachable!("session changed editor type"),
            }
            return;
        }
        let display = match &mut s.editor {
            Source(e) => {
                let state = Display::Source {
                    minimap: (e.minimap_visible, e.minimap_style, e.minimap_width),
                    chrome: e.widget.display_state(),
                };
                e.zen = true;
                e.widget.restore_display(([false; 3], WrapMode::Word, 0, 0));
                state
            }
            Markdown(e) => {
                let mode = e.mode();
                let preview = e.reading_anchor();
                let state = Display::Markdown {
                    mode,
                    width: e.width_mode,
                    column: e.column_width,
                    preview,
                };
                e.width_mode = EditorWidthMode::FitToScreen;
                e.zen_view(
                    true,
                    if mode == PreviewMode::Split {
                        PreviewMode::Live
                    } else {
                        mode
                    },
                    preview,
                    position.scroll_top,
                );
                state
            }
        };
        s.zen = Some(EditorZenState {
            shell: self.mode,
            position,
            display,
            hint_until: Some(now + Duration::from_secs(2)),
        });
    }
}
impl FileEditSession {
    // Markdown commands have already been translated to the built-in chord.
    pub(super) fn zen_key(&self, event: &Event) -> Option<bool> {
        let Event::Key(k) = event else { return None };
        let press = k.kind == KeyEventKind::Press;
        if k.code == KeyCode::Esc && !press {
            return Some(false);
        }
        if self.prompt.is_some() {
            return None;
        }
        let inner = match &self.editor {
            Source(e) => e.overlay.is_some(),
            Markdown(e) => e.inner_ui(),
        };
        if !inner && self.zen.is_some() && k.code == KeyCode::Esc && k.modifiers.is_empty() {
            return Some(press);
        }
        if matches!(self.editor, Markdown(_)) && k.code == KeyCode::F(12) && k.modifiers.is_empty()
        {
            return Some(press && !inner);
        }
        None
    }
    pub(super) fn zen_area(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        t: &Theme,
        l: UiLang,
        prefs: EditorPrefs,
        map: &vibe_actions::Keymap,
    ) -> Rect {
        let Some(z) = &self.zen else { return area };
        let ink = SystemStyle(t);
        let base = ink.base();
        for p in area.positions() {
            buf[p].reset();
            buf[p].set_style(base);
        }
        let w = area.width.min(prefs.column_width.clamp(40, 160));
        let body = Rect::new(area.x + (area.width - w) / 2, area.y, w, area.height - 1);
        let (group, mut pos) = match &mut self.editor {
            Source(e) => {
                e.widget.zen_dim = prefs.zen_focus_dim;
                ("vibe.editor", e.position())
            }
            Markdown(e) => {
                e.zen_dim = prefs.zen_focus_dim;
                ("vibe.markdown.editor", e.position())
            }
        };
        if let Markdown(e) = &self.editor
            && e.mode() == PreviewMode::Reading
        {
            pos.line = e.reading_anchor().min(e.line_count() - 1);
            pos.col = 0;
        }
        let (line, col) = (pos.line + 1, pos.col + 1);
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let dirty = if self.editor.is_dirty() { "*" } else { "" };
        let width = usize::from(area.width);
        let y = area.bottom() - 1;
        let mut location = format!("{} {line}, {} {col}", l.tr("Ln", "Стр"), l.tr("Col", "Кол"));
        let mut hint = String::new();
        if z.hint_until.is_some() {
            let addr = vibe_actions::ActionAddr::new(group, "toggle.zen").unwrap();
            let key = map
                .primary_label(&addr)
                .map(|key| format!(" {} {key}", l.tr("or", "или")))
                .unwrap_or_default();
            hint = format!("Esc{key} {}", l.tr("to exit Zen", "— выйти из дзен-режима"));
            hint = wrap::display(&hint, t.tier()).into_owned();
            if hint.width() + location.width() + 6 > width {
                hint = l.tr("Esc: exit", "Esc: выход").into();
            }
            if hint.width() + 6 > width {
                hint.clear();
            }
        }
        let available = width.saturating_sub(hint.width() + usize::from(!hint.is_empty()));
        if location.width() + 5 > available {
            location = format!("{line}:{col}");
        }
        let room = available.saturating_sub(location.width() + dirty.len() + 2);
        let name = wrap::truncate_tail(&name, room, t.tier());
        let sep = if room > 0 { "  " } else { "" };
        let status = format!("{name}{dirty}{sep}{location}");
        buf.set_stringn(area.x, y, status, available, ink.muted());
        if !hint.is_empty() {
            buf.set_string(area.right() - hint.width() as u16, y, hint, ink.muted());
        }
        body
    }
}
