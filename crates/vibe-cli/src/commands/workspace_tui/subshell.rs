//! Shared foreground subshell admission and per-tab directory selection.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

pub(super) fn resolve_subshell_dir(app: &WorkspaceApp) -> PathBuf {
    let selected = match app.active {
        Screen::Log => return app.log.worktree_root().unwrap_or(&app.root).to_owned(),
        Screen::Commit => return app.commit.worktree_root().unwrap_or(&app.root).to_owned(),
        Screen::Files => return app.active_files_cwd(),
        Screen::Worktrees => app.worktrees.selected_worktree_path(),
        Screen::Branches => app.branches.selected_node().and_then(|n| {
            let vibe_wt::family::BranchHome::Active { place_id } = &n.home else {
                return None;
            };
            app.branches
                .places
                .iter()
                .find(|p| &p.id == place_id)
                .map(|p| p.path.clone())
        }),
        _ => None,
    };
    selected
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| app.root.clone())
}
pub(super) fn handle_ctrl_o(app: &mut WorkspaceApp) -> Option<Control<AppEvent>> {
    if !matches!(
        app.active,
        Screen::Log | Screen::Files | Screen::Commit | Screen::Worktrees | Screen::Branches
    ) || (app.active == Screen::Commit && app.commit.captures())
        || (app.active == Screen::Log && app.log.captures())
        || app.cache_open()
        || app.help.open
        || app.navigation_open()
        || app.file_edit_open()
        || app.composer_open()
        || app.project_picker.is_some()
        || app.keyboard_modal.is_some()
        || app.worktrees.has_blocking_overlay()
        || app.branches.captures()
        || app.branches.snapshot_viewer.is_some()
        || (app.active == Screen::Files && app.files.captures())
        || (app.embedded_focused() && app.embedded_files.captures())
    {
        return None;
    }
    if app.worktree_job_running() {
        app.worktree_notice("Worktree operation in progress; subshell refused");
        return Some(Control::Changed);
    }
    if app.jobs_open() {
        return None;
    }
    Some(app.request_foreground(ForegroundRequest::Subshell(resolve_subshell_dir(app))))
}
