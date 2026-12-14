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
        use slot_engine::history::SlotViewKind;
        self.worktrees.active_slot_mut().view_mode = if self.worktrees.columns_mode {
            SlotViewKind::Columns
        } else {
            match p.default_view {
                View::Bricks => SlotViewKind::Bricks,
                View::Treemap => SlotViewKind::Treemap,
                _ => SlotViewKind::List,
            }
        };
        self.color_policy = p.into();
        self.update_checkout_index();
        if !p.right_pane_visible {
            self.set_embedded_focus(false);
        }
        self.worktrees.layout = Layout::default();
        self.mouse.invalidate();
    }
    pub(super) fn toggle_worktree_pref(&mut self, c: char) {
        let mut p = self.worktree_prefs;
        let (key, value) = match c {
            'v' => {
                if p.default_view == View::List && !self.worktrees.columns_mode {
                    self.worktrees.columns_mode = true;
                    self.worktrees.active_slot_mut().view_mode =
                        slot_engine::history::SlotViewKind::Columns;
                    self.worktrees.layout = Layout::default();
                    return;
                }
                self.worktrees.columns_mode = false;
                p.default_view = match p.default_view {
                    View::Auto => View::List,
                    View::List => View::Bricks,
                    View::Bricks => View::Treemap,
                    View::Treemap => View::List,
                };
                (ui_prefs::DEFAULT_VIEW, p.default_view.label().into())
            }
            'h' => {
                p.family_mode = !p.family_mode;
                (ui_prefs::FAMILY_MODE, p.family_mode.into())
            }
            'z' => {
                p.right_pane_visible = !p.right_pane_visible;
                (ui_prefs::RIGHT_PANE_VISIBLE, p.right_pane_visible.into())
            }
            'w' => {
                p.treemap_metric = match p.treemap_metric {
                    TreemapMetric::Descendants => TreemapMetric::DiskBytes,
                    TreemapMetric::DiskBytes => TreemapMetric::Descendants,
                };
                (ui_prefs::TREEMAP_METRIC, p.treemap_metric.label().into())
            }
            'c' => {
                p.color_heuristic = !p.color_heuristic;
                (ui_prefs::COLOR_HEURISTIC, p.color_heuristic.into())
            }
            '[' | ']' => {
                p.split_percent = if c == '[' {
                    p.split_percent.saturating_sub(5)
                } else {
                    p.split_percent.saturating_add(5)
                }
                .clamp(25, 75);
                (ui_prefs::SPLIT_PERCENT, i64::from(p.split_percent).into())
            }
            _ => return,
        };
        self.change_worktree_pref(p, key, value);
    }
    pub(super) fn change_worktree_pref(&mut self, p: WorktreePrefs, key: &str, value: toml::Value) {
        if self.is_selector() {
            self.apply_worktree_prefs(p);
            return;
        }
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
