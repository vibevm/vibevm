#![deny(unsafe_code)]
//! Editor-owned pointer routing; hosts must route here before background controls.
use super::{EditorOutcome, MarkdownEditor, PreviewMode};
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use std::time::{Duration, Instant};
#[derive(Default)]
pub(super) struct Clicks {
    last: Option<(Instant, u16, u16)>,
    count: u8,
}
impl MarkdownEditor {
    pub fn handle_mouse(&mut self, event: MouseEvent) -> EditorOutcome {
        self.handle_mouse_at(event, Instant::now())
    }
    pub(super) fn handle_mouse_at(&mut self, event: MouseEvent, now: Instant) -> EditorOutcome {
        let point = (event.column, event.row).into();
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left) => {
                if matches!(event.kind, MouseEventKind::Down(_)) && self.copy_at(point) {
                    return EditorOutcome::Keep;
                }
                let drag = matches!(event.kind, MouseEventKind::Drag(_));
                if let Some((_, key)) = self
                    .mouse_keys
                    .iter()
                    .find(|(rect, _)| !drag && rect.contains(point))
                {
                    return self.handle_key(*key);
                }
                if !self.search.open
                    && let Some((_, row, col)) = self
                        .mouse_cells
                        .iter()
                        .find(|(rect, _, _)| rect.contains(point))
                {
                    let hit = (*row, *col);
                    self.begin_move(drag || event.modifiers.contains(KeyModifiers::SHIFT));
                    (self.cursor_row, self.cursor_col) = hit;
                    self.leave_transient();
                    self.clamp_cursor();
                    let hit = (self.cursor_row, self.cursor_col);
                    if !drag && event.modifiers.is_empty() {
                        let clicks = &mut self.clicks;
                        clicks.count = if clicks.last.is_some_and(|(t, x, y)| {
                            (x, y) == (event.column, event.row)
                                && now.saturating_duration_since(t) <= Duration::from_millis(450)
                        }) {
                            clicks.count % 3 + 1
                        } else {
                            1
                        };
                        clicks.last = Some((now, event.column, event.row));
                        match clicks.count {
                            2 => {
                                let w = self.word_range();
                                self.selection_anchor = Some((hit.0, w.start));
                                self.cursor_col = w.end;
                            }
                            3 => {
                                let rows = self.paragraph();
                                self.selection_anchor = Some((rows.start, 0));
                                self.cursor_row = rows.end - 1;
                                self.cursor_col = self.line_text(self.cursor_row).chars().count();
                            }
                            _ if self.mode == PreviewMode::Reading => {}
                            _ => {
                                let line = self.line_text(hit.0);
                                let pad = line.len() - line.trim_start().len();
                                if (pad..pad + 5).contains(&hit.1)
                                    && line.trim_start().starts_with("- [")
                                {
                                    self.execute_action("task.toggle");
                                }
                            }
                        }
                    } else {
                        self.clicks = Default::default();
                    }
                    self.mouse_scrolled = true;
                    self.page.scroll.mouse_click();
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let offset = if self.mode == PreviewMode::Reading {
                    &mut self.preview_scroll
                } else {
                    &mut self.scroll_row
                };
                *offset = if event.kind == MouseEventKind::ScrollDown {
                    offset.saturating_add(3)
                } else {
                    offset.saturating_sub(3)
                };
                self.mouse_scrolled = true;
                self.page.scroll.mouse_click();
                self.mouse_cells.clear();
            }
            _ => {}
        }
        EditorOutcome::Keep
    }

    pub(super) fn chip(
        &mut self,
        area: Rect,
        label: &str,
        code: KeyCode,
        modifiers: KeyModifiers,
        buf: &mut Buffer,
        theme: &Theme,
    ) -> u16 {
        if area.is_empty() {
            return 0;
        }
        let width = ratatui_core::text::Span::raw(label)
            .width()
            .min(usize::from(area.width)) as u16;
        use crate::commands::tree::tui::theme::Role;
        let style = match code {
            KeyCode::F(3) if self.mode != PreviewMode::Split => theme.cursor_active(),
            KeyCode::F(4) if self.mode == PreviewMode::Split => theme.cursor_active(),
            _ if self.mode == PreviewMode::Reading => theme.dim().bg(theme.color(Role::Surface1)),
            _ => theme.text().bg(theme.color(Role::Surface1)),
        };
        buf.set_stringn(area.x, area.y, label, usize::from(width), style);
        self.mouse_keys.push((
            Rect::new(area.x, area.y, width, 1),
            KeyEvent::new(code, modifiers),
        ));
        width
    }
}
