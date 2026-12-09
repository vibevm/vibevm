//! Replace the project-bound workspace state only after the new tree is available.
use super::*;
use crate::commands::tree::tui::settings::parse_palette;
use std::path::Path;

impl WorkspaceApp {
    pub(crate) fn open_project_in_tree(&mut self, project_dir: &Path) -> Result<()> {
        anyhow::ensure!(
            self.navigate(Screen::Tree, NavIntent::OpenProject(project_dir.into())),
            "cannot open project"
        );
        Ok(())
    }
    pub(super) fn prepare_project(&mut self, project_dir: &Path) -> Result<()> {
        anyhow::ensure!(
            !self
                .settings
                .as_ref()
                .is_some_and(|s| s.has_unsaved_changes()),
            "save settings before switching projects"
        );
        let root = super::super::resolve_project_root(project_dir)?;
        let model = super::super::tree::workspace_tree(&root)?;
        let paths = super::super::prefs::layer_paths(&root)?;
        let mut tree = TreeApp::new(model);
        tree.apply_prefs(TreeSettings::with_paths(paths.l1, paths.l2, paths.l3));
        tree.theme = Theme::new(
            parse_palette(Some(self.theme.palette_name())),
            self.theme.tier(),
        );
        if !tree.rows.is_empty() {
            tree.table.select(Some(0));
        }
        let mut repos = repos::ReposState::new(root.clone(), None, self.offline);
        repos.set_has_project(true);
        if let Some(layout) = &self.layout {
            let _ = self.repos.save_ui(layout);
            let _ = self.repos.save_packs(layout);
            repos.restore_ui(layout);
            repos.restore_packs(layout);
            let mut recent = tui_store::tree::TreeStore::load(layout);
            recent.remember_project(&root);
            let _ = recent.save(layout);
        }
        // Drop the former root's async receivers and cached settings layer paths.
        repos.start_index();
        self.repos = repos;
        self.settings = None;
        self.omni = Default::default();
        self.tree_origin = match self.active {
            Screen::Contribute => Some(TreeOrigin::Contribute),
            Screen::Worktrees => self
                .checkouts
                .containing(&root)
                .map(|c| TreeOrigin::Worktrees {
                    common_dir: c.common.clone(),
                    path: c.path.clone(),
                }),
            _ => None,
        };
        self.tree = Some(tree);
        self.root = root;
        self.prober.invalidate();
        self.refresh_worktrees(None);
        if let Err(e) = search_providers::prepare(self) {
            self.worktree_notice(&format!("Search settings unavailable: {e}"));
        }
        self.update_checkout_index();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switch_unlocks_tree_and_binds_the_new_root_without_chdir() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let project = tmp.path().join("project");
        std::fs::create_dir(&project)?;
        std::fs::write(
            project.join("vibe.toml"),
            "[package]\ngroup='org.demo'\nname='example'\nversion='1.0.0'\nkind='feat'\nlicense='UPL-1.0'\n",
        )?;
        let mut app = WorkspaceApp::new(Screen::Contribute, None, tmp.path().into(), None, true);
        let layout = tui_store::TuiStoreLayout::from_settings_dir(tmp.path().join("settings"));
        app.layout = Some(layout.clone());
        let cwd = std::env::current_dir()?;
        assert!(
            app.open_project_in_tree(&tmp.path().join("absent"))
                .is_err()
        );
        assert!(app.tree.is_none());
        app.open_project_in_tree(&project)?;
        assert_eq!(app.active, Screen::Tree);
        assert_eq!(app.tree_origin, Some(TreeOrigin::Contribute));
        assert_eq!(app.root, project.canonicalize()?);
        assert_eq!(
            app.tree.as_ref().unwrap().tree.project.self_coord,
            "org.demo/example"
        );
        assert_eq!(
            tui_store::tree::TreeStore::load(&layout).last_project,
            Some(app.root.clone())
        );
        assert_eq!(std::env::current_dir()?, cwd);
        Ok(())
    }
}
