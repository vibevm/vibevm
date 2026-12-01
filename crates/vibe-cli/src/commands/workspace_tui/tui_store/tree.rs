//! Local project history only; legacy layered preferences stay in vibe-settings.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::TuiStoreLayout;

const MAX_RECENT: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct TreeStore {
    pub schema: u32,
    pub last_project: Option<PathBuf>,
    pub recent_projects: Vec<PathBuf>,
}

impl Default for TreeStore {
    fn default() -> Self {
        Self {
            schema: 1,
            last_project: None,
            recent_projects: Vec::new(),
        }
    }
}

impl TreeStore {
    pub(crate) fn load(layout: &TuiStoreLayout) -> Self {
        let mut state: Self = layout.read_toml(&layout.tree_file());
        if state.schema != 1 {
            return Self::default();
        }
        state.last_project = state.last_project.filter(|p| local_path(p));
        let mut unique = Vec::new();
        for path in state.recent_projects {
            if local_path(&path) && !unique.contains(&path) {
                unique.push(path);
            }
            if unique.len() == MAX_RECENT {
                break;
            }
        }
        state.recent_projects = unique;
        state
    }

    pub(crate) fn save(&self, layout: &TuiStoreLayout) -> std::io::Result<()> {
        layout.write_toml(&layout.tree_file(), self)
    }

    pub(crate) fn remember_project(&mut self, project: &Path) {
        if !local_path(project) {
            return;
        }
        self.last_project = Some(project.to_owned());
        self.recent_projects.retain(|p| p != project);
        self.recent_projects.insert(0, project.to_owned());
        self.recent_projects.truncate(MAX_RECENT);
    }
}

fn local_path(path: &Path) -> bool {
    super::safe_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_history_is_bounded_deduplicated_and_isolated() {
        let temp = tempfile::tempdir().unwrap();
        let layout = TuiStoreLayout::from_settings_dir(temp.path());
        let mut state = TreeStore::load(&layout);
        assert!(!layout.root().exists());
        for i in 0..20 {
            state.remember_project(&temp.path().join(format!("project-{i}")));
        }
        let project = temp.path().join("project-10");
        state.remember_project(&project);
        state.save(&layout).unwrap();
        let loaded = TreeStore::load(&layout);
        assert_eq!(loaded.recent_projects.len(), 16);
        assert_eq!(loaded.last_project.as_deref(), Some(project.as_path()));
        assert_eq!(loaded.recent_projects[0], project);
        assert_eq!(
            loaded
                .recent_projects
                .iter()
                .filter(|p| **p == project)
                .count(),
            1
        );
        assert!(temp.path().join("tui/tree/state.toml").is_file());
    }

    #[test]
    fn corrupt_unknown_schema_and_unsafe_project_history_fall_back() {
        let temp = tempfile::tempdir().unwrap();
        let layout = TuiStoreLayout::from_settings_dir(temp.path());
        let path = layout.tree_file();
        for text in [
            "not = valid = toml",
            "schema = 2\nlast_project = '/old'",
            "schema = 1\nlast_project = 'https://example.test'\nrecent_projects = ['ok', 'ok', 'https://example.test']",
        ] {
            layout.write_bytes(&path, text.as_bytes()).unwrap();
            let state = TreeStore::load(&layout);
            assert!(state.last_project.is_none());
            assert!(state.recent_projects.len() <= 1);
        }
    }
}
