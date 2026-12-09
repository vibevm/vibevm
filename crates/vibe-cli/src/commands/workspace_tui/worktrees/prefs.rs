specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use crate::commands::{
    prefs,
    tree::tui::ui::{Toast, ToastKind},
};
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn worktree_notice(&mut self, s: &str) {
        self.flash = Some(Toast::new(
            repos::safe_text(s),
            ToastKind::Warning,
            Duration::from_secs(5),
        ));
    }
    pub(in crate::commands::workspace_tui) fn apply_worktree_prefs(&mut self, p: WorktreePrefs) {
        self.worktree_prefs = p;
        self.color_policy = p.into();
        self.update_checkout_index();
        if !p.right_pane_visible {
            self.worktrees.files_focus = false;
        }
        self.worktrees.layout = Layout::default();
        self.mouse.invalidate();
    }
    pub(super) fn toggle_worktree_pref(&mut self, c: char) {
        let p = self.worktree_prefs;
        let (key, value) = match c {
            'v' => (
                ui_prefs::DEFAULT_VIEW,
                match p.default_view {
                    View::Auto => View::List,
                    View::List => View::Bricks,
                    View::Bricks => View::Treemap,
                    View::Treemap => View::Auto,
                }
                .label()
                .into(),
            ),
            'h' => (ui_prefs::FAMILY_MODE, (!p.family_mode).into()),
            'z' => (ui_prefs::RIGHT_PANE_VISIBLE, (!p.right_pane_visible).into()),
            'c' => (ui_prefs::COLOR_HEURISTIC, (!p.color_heuristic).into()),
            '[' | ']' => (
                ui_prefs::SPLIT_PERCENT,
                (i64::from(p.split_percent) + if c == '[' { -5 } else { 5 })
                    .clamp(25, 75)
                    .into(),
            ),
            _ => return,
        };
        self.persist_worktree_pref(key, value);
    }
    pub(super) fn persist_worktree_pref(&mut self, key: &str, value: toml::Value) {
        let result = (|| -> Result<_> {
            let loaded = prefs::load(&self.root)?;
            let outcome = ui_prefs::set_worktree_pref_key(&loaded.paths, key, value)?;
            let loaded = prefs::load(&self.root)?;
            let resolved = vibe_settings::resolver::resolve(
                loaded.raw,
                &loaded.schema,
                Default::default(),
                Default::default(),
            );
            self.apply_worktree_prefs(read_ui_prefs(&resolved).1);
            if self
                .settings
                .as_ref()
                .is_some_and(|s| !s.has_unsaved_changes())
            {
                self.settings = None;
                settings_screen::activate(self)?;
            }
            Ok(outcome.shadowed_by)
        })();
        match result {
            Err(e) => self.worktree_notice(&format!("Cannot update Worktrees prefs: {e:#}")),
            Ok(Some(layer)) => self.worktree_notice(&format!("Saved L1; overridden by {layer:?}")),
            _ => {}
        }
    }
}
