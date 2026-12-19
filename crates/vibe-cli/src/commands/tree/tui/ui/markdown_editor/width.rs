#![deny(unsafe_code)]
//! Per-document writing measure; persisted defaults are read only at open time.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");
use super::MarkdownEditor;
use crate::commands::tree::tui::settings::TreeSettings;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub(crate) const KEY_WIDTH: &str = "vibe.editor.width";
pub(crate) const KEY_COLUMN: &str = "vibe.editor.column-width";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorWidthMode {
    #[default]
    CenteredColumn,
    FitToScreen,
}

pub(super) fn saved_defaults() -> (EditorWidthMode, u16) {
    let prefs = TreeSettings::new().load();
    let mode = if prefs.get(KEY_WIDTH).and_then(toml::Value::as_str) == Some("fit-to-screen") {
        EditorWidthMode::FitToScreen
    } else {
        EditorWidthMode::CenteredColumn
    };
    let width = prefs
        .get(KEY_COLUMN)
        .and_then(toml::Value::as_integer)
        .unwrap_or(78);
    (mode, width.clamp(40, 160) as u16)
}

impl MarkdownEditor {
    pub(super) fn width_key(&mut self, key: KeyEvent) -> bool {
        if self.zen && !self.is_page_mode() {
            return false;
        }
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('u') if alt => {
                self.width_mode = match self.width_mode {
                    EditorWidthMode::CenteredColumn => EditorWidthMode::FitToScreen,
                    EditorWidthMode::FitToScreen => EditorWidthMode::CenteredColumn,
                };
            }
            KeyCode::Char('[' | ',') if alt => self.adjust_width(-4),
            KeyCode::Char(']' | '.') if alt => self.adjust_width(4),
            KeyCode::Char('-') if ctrl => self.adjust_width(-4),
            KeyCode::Char('=' | '+') if ctrl => self.adjust_width(4),
            _ => return false,
        }
        self.save_width();
        true
    }

    fn adjust_width(&mut self, delta: i32) {
        if self.is_page_mode() && self.page.prefs.size_lock {
            self.page.message = Some(
                self.lang
                    .tr("Page size locked", "Размер страницы закреплён"),
            );
            return;
        }
        self.column_width = (i32::from(self.column_width) + delta).clamp(40, 160) as u16;
        self.width_mode = EditorWidthMode::CenteredColumn;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_schema_exposes_real_editor_defaults() {
        let schema = crate::commands::tree::tui::settings::build_schema();
        assert_eq!(
            schema
                .get(KEY_WIDTH)
                .unwrap()
                .default
                .as_ref()
                .and_then(toml::Value::as_str),
            Some("centered-column")
        );
        assert_eq!(
            schema
                .get(KEY_COLUMN)
                .unwrap()
                .default
                .as_ref()
                .and_then(toml::Value::as_integer),
            Some(78)
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(
            &path,
            "[vibe.editor]\nwidth = \"fit-to-screen\"\ncolumn-width = 120\n",
        )
        .unwrap();
        let settings = TreeSettings::with_paths(
            path,
            dir.path().join("missing2"),
            dir.path().join("missing3"),
        );
        let prefs = settings.load();
        assert_eq!(
            prefs.get(KEY_WIDTH).and_then(toml::Value::as_str),
            Some("fit-to-screen")
        );
        assert_eq!(
            prefs.get(KEY_COLUMN).and_then(toml::Value::as_integer),
            Some(120)
        );
    }
}
