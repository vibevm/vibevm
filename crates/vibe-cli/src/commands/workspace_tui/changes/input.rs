specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{ChangesMode, ChangesOverlayAction, ChangesProviderState};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use vibe_wt::{
    RepoContext,
    git_client::{self, RevisionSource},
};

impl ChangesProviderState {
    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> ChangesOverlayAction {
        if key.kind != KeyEventKind::Press {
            return ChangesOverlayAction::Continue;
        }
        if let Some(msg) = &mut self.commit_message {
            match key.code {
                KeyCode::Esc => {
                    self.commit_message = None;
                    self.error = None;
                }
                KeyCode::Backspace => {
                    msg.pop();
                }
                KeyCode::Char(c) if printable(key, c) => msg.push(c),
                KeyCode::Enter => {
                    match git_client::commit_selected_changes(
                        &self.worktree_root,
                        &self.selection,
                        &self.leaf_paths,
                        msg,
                    ) {
                        Ok(report) => return ChangesOverlayAction::Committed(report),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                _ => {}
            }
            return ChangesOverlayAction::Continue;
        }
        if self.filter_active {
            match key.code {
                KeyCode::Esc => {
                    self.filter.clear();
                    self.filter_active = false;
                }
                KeyCode::Enter => self.filter_active = false,
                KeyCode::Backspace => {
                    self.filter.pop();
                }
                KeyCode::Char(c) if printable(key, c) => self.filter.push(c),
                _ => {}
            }
            self.cursor = 0;
            return ChangesOverlayAction::Continue;
        }
        let visible = self.visible_rows();
        self.cursor = self.cursor.min(visible.len().saturating_sub(1));
        let current = visible.get(self.cursor).copied();
        match key.code {
            KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Down => self.cursor = (self.cursor + 1).min(visible.len().saturating_sub(1)),
            KeyCode::Right | KeyCode::Left => {
                if let Some(row) = current
                    .map(|i| &self.rows[i])
                    .filter(|r| r.is_dir && !r.is_cache)
                {
                    if key.code == KeyCode::Right {
                        self.collapsed_dirs.remove(&row.rel_path);
                    } else {
                        self.collapsed_dirs.insert(row.rel_path.clone());
                    }
                }
            }
            KeyCode::Char(' ') | KeyCode::Insert => {
                if let Some(row) = current.map(|i| &self.rows[i]) {
                    if row.is_cache {
                        self.error = Some(if matches!(self.mode, ChangesMode::CarryOutsideGit { .. }) {
                            "cache excluded from file carry (rebuilt in target; subject to trash cache-eviction quota)"
                        } else { "Ignored cache excluded from commit" }.into());
                    } else if self.leaf_paths.iter().any(|p| {
                        p == &row.rel_path || row.is_dir && super::descendant(p, &row.rel_path)
                    }) {
                        self.selection
                            .toggle_path(&row.rel_path, row.is_dir, &self.leaf_paths);
                        self.error = None;
                    } else {
                        self.error = Some("No selectable regular files in this row".into());
                    }
                }
            }
            KeyCode::Char('a' | '+') => {
                self.selection.select_all(&self.leaf_paths);
                self.error = None;
            }
            KeyCode::Char('n' | '-') => {
                self.selection.clear_all();
                self.error = None;
            }
            KeyCode::Char('/') => self.filter_active = true,
            KeyCode::Char('d') => {
                if let Some(row) = current.map(|i| &self.rows[i]).filter(|r| !r.is_dir) {
                    let path = row.rel_path.clone();
                    let same = self
                        .diff_preview
                        .as_ref()
                        .is_some_and(|d| d.rel_path == path);
                    self.diff_preview = None;
                    self.reveal_secrets = false;
                    if !same {
                        self.open_diff(&path);
                    }
                }
            }
            KeyCode::Char('r') => {
                if let Some(path) = self
                    .diff_preview
                    .as_ref()
                    .filter(|d| d.is_secret_masked)
                    .map(|d| d.rel_path.clone())
                {
                    self.reveal_secrets = true;
                    self.open_diff(&path);
                }
            }
            KeyCode::Enter => match self.mode {
                ChangesMode::CarryOutsideGit { .. } => {
                    return ChangesOverlayAction::ConfirmedCarry(self.selected_carry_paths());
                }
                ChangesMode::CommitSelected => {
                    if self
                        .selection
                        .resolve_selected_paths(&self.leaf_paths)
                        .is_empty()
                    {
                        self.error = Some("Select at least one file to commit".into());
                    } else {
                        self.commit_message = Some(String::new());
                        self.error = None;
                    }
                }
            },
            KeyCode::Esc => {
                self.reveal_secrets = false;
                if self.diff_preview.take().is_none() {
                    return ChangesOverlayAction::Cancelled;
                }
            }
            _ => {}
        }
        ChangesOverlayAction::Continue
    }

    fn open_diff(&mut self, path: &str) {
        match RepoContext::discover(&self.worktree_root).and_then(|repo| {
            git_client::build_diff_view(
                &repo,
                &self.worktree_root,
                path,
                RevisionSource::Worktree,
                self.reveal_secrets,
            )
        }) {
            Ok(diff) => {
                self.diff_preview = Some(diff);
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.reveal_secrets = false;
            }
        }
    }
}

fn printable(key: KeyEvent, c: char) -> bool {
    !c.is_control()
        && !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}
