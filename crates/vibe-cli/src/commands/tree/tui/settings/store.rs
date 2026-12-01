//! Canonical project-history bridge alongside legacy layered settings.
use super::{KEY_LAST_PROJECT, TreeSettings};

impl TreeSettings {
    pub(super) fn store_layout(
        &self,
    ) -> Option<crate::commands::workspace_tui::tui_store::TuiStoreLayout> {
        self.l1
            .parent()
            .map(crate::commands::workspace_tui::tui_store::TuiStoreLayout::from_settings_dir)
    }

    /// Update canonical history even when the legacy last-project key is unchanged.
    pub(crate) fn remember_project(&self, root: &std::path::Path) {
        if let Some(layout) = self.store_layout() {
            let mut store =
                crate::commands::workspace_tui::tui_store::tree::TreeStore::load(&layout);
            if store.last_project.as_deref() == Some(root)
                && store.recent_projects.first().is_some_and(|p| p == root)
            {
                return;
            }
            store.remember_project(root);
            if let Err(err) = store.save(&layout) {
                tracing::warn!(%err, "failed to persist tree project history");
            }
        }
    }

    pub(super) fn remember_setting(&self, path: &str, value: &toml::Value) {
        if path == KEY_LAST_PROJECT
            && let Some(project) = value.as_str()
        {
            if project.trim().is_empty() {
                if let Some(layout) = self.store_layout() {
                    let mut store =
                        crate::commands::workspace_tui::tui_store::tree::TreeStore::load(&layout);
                    store.last_project = None;
                    let _ = store.save(&layout);
                }
            } else {
                self.remember_project(std::path::Path::new(project.trim()));
            }
        }
    }
}
