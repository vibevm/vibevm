#![deny(unsafe_code)]

#[cfg(test)]
use super::PathBuf;
use super::Source;
use super::{Arc, EditorPrefs, HistorySink, WorkspaceApp};
#[cfg(test)]
use crate::commands::tree::tui::ui::editor::MinimapStyle;

impl WorkspaceApp {
    pub(in crate::commands) fn apply_editor_prefs(&mut self, prefs: EditorPrefs) {
        self.editor_prefs = prefs;
        if let Some(Source(e)) = self.file_edit.as_mut().map(|s| &mut s.editor) {
            e.apply_prefs(prefs);
        }
    }
    #[cfg(test)]
    pub(in crate::commands) fn active_editor_path(&self) -> Option<PathBuf> {
        self.file_edit.as_ref().map(|s| s.path.clone())
    }
    #[cfg(test)]
    pub(in crate::commands) fn active_editor_minimap_style(&self) -> Option<MinimapStyle> {
        match &self.file_edit.as_ref()?.editor {
            Source(e) => Some(e.minimap_style()),
            _ => None,
        }
    }
    #[cfg(test)]
    pub(in crate::commands) fn active_editor_minimap_visible(&self) -> Option<bool> {
        match &self.file_edit.as_ref()?.editor {
            Source(e) => Some(e.minimap_visible()),
            _ => None,
        }
    }

    pub(in crate::commands) fn set_history_sink(&mut self, sink: Arc<dyn HistorySink>) {
        self.files.set_history_sink(sink.clone());
        self.embedded_files.set_history_sink(sink.clone());
        self.history_sink = sink;
    }
    #[cfg(test)]
    pub(in crate::commands) fn set_editor_prefs_for_test(&mut self, prefs: EditorPrefs) {
        self.apply_editor_prefs(prefs);
    }
    #[cfg(test)]
    pub(in crate::commands) fn files_status_text(&self) -> &str {
        &self.files.status
    }
}
