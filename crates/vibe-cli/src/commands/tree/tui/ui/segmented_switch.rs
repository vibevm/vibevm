//! Horizontal, non-destructive switching between mutually exclusive modes.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#radio-group");

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

use super::super::theme::Theme;

#[derive(Debug, Clone)]
pub struct SegmentedSwitch {
    options: Vec<String>,
    active: usize,
    focused: bool,
    label: Option<String>,
    compact: bool,
}

impl SegmentedSwitch {
    #[must_use]
    pub fn new(options: Vec<String>) -> Self {
        Self {
            options,
            active: 0,
            focused: false,
            label: None,
            compact: false,
        }
    }

    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    #[must_use]
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    #[must_use]
    pub fn active(&self) -> usize {
        self.active
    }

    /// Out-of-range indices are ignored, including for an empty switch.
    pub fn set_active(&mut self, idx: usize) {
        if idx < self.options.len() {
            self.active = idx;
        }
    }

    pub fn prev(&mut self) {
        if !self.options.is_empty() {
            self.active = if self.active == 0 {
                self.options.len() - 1
            } else {
                self.active - 1
            };
        }
    }

    pub fn next(&mut self) {
        if !self.options.is_empty() {
            self.active = (self.active + 1) % self.options.len();
        }
    }

    /// Returns whether a focused, nonempty switch consumed the key.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        if !self.focused || self.options.is_empty() || key.kind == KeyEventKind::Release {
            return false;
        }
        match key.code {
            KeyCode::Left => self.prev(),
            KeyCode::Right | KeyCode::Char(' ') => self.next(),
            _ => return false,
        }
        true
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_segments(area, buf, theme);
    }

    pub(crate) fn render_segments(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
    ) -> Vec<(usize, Rect)> {
        let mut segments = Vec::new();
        if area.width == 0 || area.height == 0 {
            return segments;
        }
        let mut x = area.x;
        let end = area.x.saturating_add(area.width);
        if let Some(label) = &self.label {
            let text = format!("{label} ");
            let (next, _) = buf.set_stringn(x, area.y, text, usize::from(end - x), theme.border());
            x = next.min(end);
        }
        for (i, option) in self.options.iter().enumerate() {
            if x >= end {
                break;
            }
            let selected = i == self.active;
            let glyph = if selected {
                theme.glyphs().flag_on
            } else {
                theme.glyphs().flag_off
            };
            let text = if self.compact {
                format!("[{option}] ")
            } else {
                format!("[{glyph} {option}] ")
            };
            let style = if selected {
                theme.selection()
            } else {
                theme.surface()
            };
            let width = ratatui_core::text::Line::raw(text.as_str()).width() as u16;
            let (next, _) = buf.set_stringn(x, area.y, text, usize::from(end - x), style);
            if width <= end - x {
                segments.push((i, Rect::new(x, area.y, width, 1)));
            }
            x = next.min(end);
        }
        segments
    }
}

/// Both values remain owned while the switch changes which one is presented.
#[derive(Debug, Clone)]
pub struct ExclusiveGroup<A, B> {
    pub switch: SegmentedSwitch,
    pub first: A,
    pub second: B,
}

impl<A, B> ExclusiveGroup<A, B> {
    #[must_use]
    pub fn new(
        first: A,
        second: B,
        first_label: impl Into<String>,
        second_label: impl Into<String>,
    ) -> Self {
        Self {
            switch: SegmentedSwitch::new(vec![first_label.into(), second_label.into()]),
            first,
            second,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn cycling_and_focus() {
        let mut s = SegmentedSwitch::new(vec!["Text".into(), "File".into()]);
        assert!(!s.handle_key(key(KeyCode::Right)));
        s.set_focused(true);
        assert!(s.handle_key(key(KeyCode::Right)));
        assert_eq!(s.active(), 1);
        assert!(s.handle_key(key(KeyCode::Char(' '))));
        assert_eq!(s.active(), 0);
        s.prev();
        assert_eq!(s.active(), 1);
        s.set_active(999);
        assert_eq!(s.active(), 1);
        let mut empty = SegmentedSwitch::new(vec![]).focused(true);
        assert!(!empty.handle_key(key(KeyCode::Right)));
        empty.prev();
        assert_eq!(empty.active(), 0);
    }

    #[test]
    fn buffers_survive_switching() {
        let mut g = ExclusiveGroup::new(
            String::from("draft"),
            String::from("/tmp/file"),
            "Text",
            "File",
        );
        g.switch.next();
        g.second.push('2');
        g.switch.prev();
        assert_eq!(g.first, "draft");
        assert_eq!(g.second, "/tmp/file2");
    }

    #[test]
    fn renders_labels_and_selection() {
        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        SegmentedSwitch::new(vec!["Text".into(), "File".into()])
            .with_label("Mode")
            .render(area, &mut buf, &Theme::default());
        let row: String = (0..area.width).map(|x| buf[(x, 0)].symbol()).collect();
        assert!(row.contains("Mode"));
        assert!(row.contains("Text"));
        assert!(row.contains("File"));
    }
}
