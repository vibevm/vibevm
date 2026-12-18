specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::subtree_modal::{SubtreeModalKind, exec as subtree_exec};
use super::*;
use crate::commands::tree::tui::ui::DangerOutcome;
use BranchActionOutcome::{Handled, Notice, RefreshAll};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use slot_engine::{
    SlotRootAnchor,
    actions::{ActionContext, resolve_actions},
};

impl BranchesState {
    fn page_step(&self) -> usize {
        match self.last_list_height.get() {
            0 => 20,
            height => height.saturating_sub(1).max(1),
        }
    }
    pub(crate) fn handle_key(&mut self, key: KeyEvent, selector_mode: bool) -> BranchActionOutcome {
        if key.kind != KeyEventKind::Press {
            return Handled;
        }
        if selector_mode
            && self.overlay.as_ref().is_some_and(|o| {
                matches!(
                    o,
                    BranchOverlay::Create { .. }
                        | BranchOverlay::Rename { .. }
                        | BranchOverlay::SwitchInPlace { .. }
                        | BranchOverlay::DeleteConfirm { .. }
                        | BranchOverlay::UndoConfirm { .. }
                        | BranchOverlay::Merge(_)
                        | BranchOverlay::Subtree { .. }
                )
            })
        {
            self.overlay = None;
            return Notice("Selection mode: inspection only".into());
        }
        if self.overlay.is_some() {
            return self.overlay_key(key, selector_mode);
        }
        let Some(key) = self.translate(key) else {
            return Handled;
        };
        self.command(key, selector_mode)
    }
    fn command(&mut self, key: KeyEvent, selector_mode: bool) -> BranchActionOutcome {
        let ctrl = key.modifiers.contains(M::CONTROL);
        let alt = key.modifiers.contains(M::ALT);
        let shift = key.modifiers.contains(M::SHIFT);
        if selector_mode
            && (matches!(key.code, K::F(4..=8) | K::Char('d' | 'n' | 'm' | 'M'))
                || (ctrl && key.code == K::Char('z')))
        {
            return Notice("Selection mode: inspection only".into());
        }
        let page = self.page_step();
        if (self.dual.focus == 1 || key.code == K::Esc)
            && let Some(viewer) = self.snapshot_viewer.as_mut()
        {
            let snap_page = match viewer.last_body_height.get() {
                0 => 20,
                height => height.saturating_sub(1).max(1),
            };
            match key.code {
                K::PageDown => viewer.move_cursor(snap_page as isize),
                K::PageUp => viewer.move_cursor(-(snap_page as isize)),
                K::Home => viewer.move_cursor(isize::MIN / 2),
                K::End => viewer.move_cursor(isize::MAX / 2),
                K::Up => viewer.move_cursor(-1),
                K::Down => viewer.move_cursor(1),
                K::Enter | K::Right => viewer.enter(),
                K::Backspace | K::Left => {
                    viewer.go_up();
                }
                K::Esc if viewer.preview.is_some() => {
                    viewer.go_up();
                }
                K::Esc => {
                    self.snapshot_viewer = None;
                    self.focus_branch();
                }
                K::Tab => self.dual.toggle_focus(),
                _ => {}
            }
            return Handled;
        }
        if self.tag_key(key.code) {
            return Handled;
        }
        match key.code {
            K::F(5) => return subtree_exec::open_branch(self, SubtreeModalKind::Copy),
            K::Char('M') => return subtree_exec::open_branch(self, SubtreeModalKind::Move),
            K::Char('m') if !selector_mode => return merge_modal::open_branch_merge(self),
            K::Tab => self.dual.toggle_focus(),
            K::Char('u') if ctrl => self.dual.swap_slots(),
            K::Char('t') if ctrl => self.dual.cycle_slot_kind(self.dual.focus),
            K::Char('y' | 'u') if alt => {
                let slot = self.active_slot_mut();
                if key.code == K::Char('y') {
                    slot.history_back();
                } else {
                    slot.history_forward();
                }
            }
            K::Char('h') if alt => self.overlay = Some(BranchOverlay::History(0)),
            K::Char('>' | '<')
                if key.modifiers == M::ALT || key.modifiers == (M::ALT | M::SHIFT) =>
            {
                self.tree_columns = slot_engine::columns::adjust_tree_columns(
                    self.tree_columns,
                    if key.code == K::Char('>') { 1 } else { -1 },
                );
                self.dual.tree_columns = self.tree_columns;
                self.columns_mode = true;
                self.move_selection(0);
            }
            K::Char('v') => {
                self.columns_mode = !self.columns_mode;
                self.move_selection(0);
            }
            K::Char('/') => self.overlay = Some(BranchOverlay::Filter),
            K::Esc => {
                self.filter.clear();
                self.dual.quick_preview = false;
            }
            K::Char(' ') => {
                self.dual.quick_preview = !self.dual.quick_preview;
                if self.dual.quick_preview {
                    self.snapshot_viewer = None;
                }
            }
            K::PageDown => self.move_selection(page as isize),
            K::PageUp if !ctrl => self.move_selection(-(page as isize)),
            K::Home => self.move_selection(isize::MIN / 2),
            K::End => self.move_selection(isize::MAX / 2),
            K::Up | K::Down => self.move_selection(if key.code == K::Up { -1 } else { 1 }),
            K::Right | K::Left => {
                if let Some(inv) = &self.inventory
                    && let Some(n) = inv
                        .nodes
                        .iter()
                        .find(|n| Some(&n.full_ref) == self.selected_ref.as_ref())
                {
                    if key.code == K::Right {
                        if let Some(&child) = n.children.first() {
                            let expand_only =
                                !self.columns_mode && self.collapsed.contains(&n.full_ref);
                            self.collapsed.remove(&n.full_ref);
                            if !expand_only {
                                self.selected_ref = Some(inv.nodes[child].full_ref.clone());
                            }
                        }
                    } else if !self.columns_mode
                        && !n.children.is_empty()
                        && !self.collapsed.contains(&n.full_ref)
                    {
                        self.collapsed.insert(n.full_ref.clone());
                    } else if let Some(parent) = n.parent_index {
                        self.selected_ref = Some(inv.nodes[parent].full_ref.clone());
                    }
                }
            }
            K::Enter => {
                if let Some(n) = self.selected_node()
                    && let Some(anchor) = self.node_anchor(n)
                {
                    self.active_slot_mut().enter_node(anchor);
                }
            }
            K::Backspace | K::PageUp if key.code == K::Backspace || ctrl => return self.go_up(),
            K::Insert | K::Char('+') | K::Char('-') | K::Char('*') => {
                let Some(inv) = &self.inventory else {
                    return Handled;
                };
                let ids: Vec<_> = self
                    .visible_rows()
                    .iter()
                    .map(|(i, _, _)| inv.nodes[*i].full_ref.clone())
                    .collect();
                match key.code {
                    K::Insert => {
                        if let Some(id) = &self.selected_ref {
                            self.dual.marks.toggle(id.clone());
                        }
                    }
                    K::Char('+') => self.dual.marks.extend_range(ids),
                    K::Char('-') => self.dual.marks.clear(),
                    _ => self.dual.marks.invert(ids.iter().map(String::as_str)),
                }
            }
            K::F(2 | 9) => self.overlay = Some(BranchOverlay::Menu(0)),
            K::F(3) => return self.open_files(shift),
            K::F(4) => {
                if let Some(n) = self.selected_node()
                    && matches!(n.home, BranchHome::Active { .. })
                    && let Some(path) = &n.place_path
                    && let Some(inv) = &self.inventory
                {
                    return BranchActionOutcome::JumpToPlace {
                        common_dir: inv.common_dir.clone(),
                        path: path.clone(),
                    };
                }
                return self.switch_picker();
            }
            K::F(6) if shift => {
                let Some(n) = self.selected_node() else {
                    return Handled;
                };
                if n.is_default || n.is_remote {
                    return Notice("Cannot rename default or remote-only branch".into());
                }
                self.overlay = Some(BranchOverlay::Rename {
                    old_name: n.name.clone(),
                    new_name: String::new(),
                    error: None,
                });
            }
            K::F(6) => return self.switch_picker(),
            K::F(7) | K::Char('n') => {
                let from = self
                    .selected_node()
                    .map(|n| n.name.clone())
                    .or_else(|| self.inventory.as_ref().map(|i| i.default_branch.clone()));
                if let Some(from_branch) = from {
                    self.overlay = Some(BranchOverlay::Create {
                        from_branch,
                        name: String::new(),
                        error: None,
                    });
                }
            }
            K::F(8) | K::Char('d') => return self.delete(),
            K::Char('z') if ctrl => match vibe_wt::run_undo(
                &self.repo_root,
                &vibe_wt::WtEnv::empty(),
                &vibe_wt::UndoOptions {
                    op_id: None,
                    list: false,
                    dry_run: true,
                },
            ) {
                Ok(r) => {
                    self.overlay = Some(BranchOverlay::UndoConfirm {
                        cwd: self.repo_root.clone(),
                        op_id: r.op_id,
                        summary: r.summary,
                        state: DangerModalState::new(),
                    })
                }
                Err(e) => return Notice(e.to_string()),
            },
            _ => {}
        }
        Handled
    }
    fn go_up(&mut self) -> BranchActionOutcome {
        let anchor = self.active_slot_mut().root_anchor.clone();
        if matches!(anchor, SlotRootAnchor::RepoRoot { .. }) {
            return BranchActionOutcome::JumpToRepos;
        }
        let parent = if let SlotRootAnchor::BranchNode { full_ref, .. } = anchor {
            self.inventory.as_ref().and_then(|inv| {
                inv.nodes
                    .iter()
                    .find(|n| n.full_ref == full_ref)
                    .and_then(|n| n.parent_index)
                    .and_then(|p| self.node_anchor(&inv.nodes[p]))
            })
        } else {
            None
        };
        if let Some(anchor) = parent.or_else(|| self.root_anchor()) {
            self.active_slot_mut().go_up(anchor);
        }
        Handled
    }
    fn open_files(&mut self, shift: bool) -> BranchActionOutcome {
        let Some(n) = self.selected_node() else {
            return Handled;
        };
        if matches!(n.home, BranchHome::Active { .. })
            && let Some(path) = &n.place_path
        {
            let path = path.clone();
            self.snapshot_viewer = None;
            return if shift {
                BranchActionOutcome::OpenInFilesTab(path)
            } else {
                BranchActionOutcome::OpenLiveFiles(path)
            };
        }
        if shift {
            return Notice("Branch has no live checkout; press F3 for read-only snapshot".into());
        }
        match BranchSnapshotViewer::open(self.repo_root.clone(), &n.full_ref) {
            Ok(viewer) => {
                // Keep the list opposite the dedicated right-hand snapshot, even after a swap.
                if self.branch_slot() == 1 {
                    self.dual.swap_slots();
                }
                self.snapshot_viewer = Some(viewer);
                self.dual.focus = 1;
                self.dual.quick_preview = false;
                Handled
            }
            Err(e) => Notice(e),
        }
    }
    fn switch_picker(&mut self) -> BranchActionOutcome {
        let Some(n) = self.selected_node() else {
            return Handled;
        };
        if n.is_remote {
            return Notice(
                "Remote-only branch: create a local branch before opening in a place".into(),
            );
        }
        if self.places.is_empty() {
            return Notice("No places available".into());
        }
        self.overlay = Some(BranchOverlay::SwitchInPlace {
            branch: n.name.clone(),
            places: self.places.clone(),
            selected: 0,
            error: None,
        });
        Handled
    }
    fn delete(&mut self) -> BranchActionOutcome {
        let Some(n) = self.selected_node() else {
            return Handled;
        };
        if n.is_default || n.is_remote {
            return Notice("Cannot delete default or remote-only branch".into());
        }
        if !n.has_shelf
            && n.integrated
            && n.ahead_of_target == 0
            && matches!(n.home, BranchHome::Shelved)
        {
            let name = n.name.clone();
            let result = vibe_wt::run_branch_delete(
                &self.repo_root,
                &vibe_wt::WtEnv::empty(),
                &name,
                false,
                false,
            );
            return match result {
                Ok(_) => {
                    self.refresh_from_repo(&self.repo_root.clone());
                    Notice(format!(
                        "Deleted branch {name} · {} undo",
                        self.shortcut("undo", "Ctrl+Z")
                    ))
                }
                Err(e) => Notice(e.to_string()),
            };
        }
        let target = n
            .merge_target
            .as_deref()
            .map(vibe_wt::family::display_branch_name)
            .unwrap_or("target");
        self.overlay = Some(BranchOverlay::DeleteConfirm {
            branch: n.name.clone(),
            summary: vec![
                n.where_label.clone(),
                match n.ahead_of_target {
                    0 => format!("No unmerged commits ahead of {target}"),
                    1 => format!("1 commit is not merged into {target}"),
                    k => format!("{k} commits are not merged into {target}"),
                },
                if n.has_shelf {
                    format!(
                        "Shelf: {} will be deleted too",
                        n.shelf_summary.as_deref().unwrap_or("uncommitted changes")
                    )
                } else {
                    "No shelved changes".into()
                },
            ],
            state: DangerModalState::new(),
        });
        Handled
    }
    fn mutation_result<T>(&mut self, result: vibe_wt::WtResult<T>) -> BranchActionOutcome {
        match result {
            Ok(_) => {
                if self.refresh_from_repo(&self.repo_root.clone()) {
                    RefreshAll
                } else {
                    Notice(format!(
                        "Operation completed; refresh failed: {}",
                        self.last_error.as_deref().unwrap_or("unknown error")
                    ))
                }
            }
            Err(e) => Notice(e.to_string()),
        }
    }
    fn overlay_key(&mut self, key: KeyEvent, selector_mode: bool) -> BranchActionOutcome {
        let Some(mut overlay) = self.overlay.take() else {
            return Handled;
        };
        if key.code == K::Esc {
            return Handled;
        }
        let env = vibe_wt::WtEnv::empty();
        match &mut overlay {
            BranchOverlay::Subtree { .. } => {
                let BranchOverlay::Subtree { selector, modal } = overlay else {
                    unreachable!()
                };
                return subtree_exec::branch_key(self, selector, modal, key);
            }
            BranchOverlay::Merge(_) => {
                let BranchOverlay::Merge(m) = overlay else {
                    unreachable!()
                };
                return merge_modal::handle_branch_merge(self, m, key);
            }
            BranchOverlay::Menu(row) => {
                let actions = resolve_actions(ActionContext { selector_mode });
                match key.code {
                    K::Up => *row = row.saturating_sub(1),
                    K::Down => *row = (*row + 1).min(actions.len() - 1),
                    K::Enter => return self.command(actions[*row].id.key(), selector_mode),
                    _ => {}
                }
            }
            BranchOverlay::Create {
                from_branch,
                name,
                error,
            } => {
                if key.code == K::Enter {
                    let result = vibe_wt::run_branch_create(
                        &self.repo_root,
                        &env,
                        name,
                        Some(from_branch),
                        None,
                        false,
                    );
                    if let Err(e) = &result {
                        *error = Some(e.to_string());
                    } else {
                        return self.mutation_result(result);
                    }
                } else {
                    edit(name, key);
                }
            }
            BranchOverlay::Rename {
                old_name,
                new_name,
                error,
            } => {
                if key.code == K::Enter {
                    let result = vibe_wt::run_branch_rename(
                        &self.repo_root,
                        &env,
                        old_name,
                        new_name,
                        false,
                    );
                    if let Err(e) = &result {
                        *error = Some(e.to_string());
                    } else {
                        self.selected_ref = Some(format!("refs/heads/{new_name}"));
                        return self.mutation_result(result);
                    }
                } else {
                    edit(new_name, key);
                }
            }
            BranchOverlay::SwitchInPlace {
                branch,
                places,
                selected,
                error,
            } => match key.code {
                K::Up => *selected = selected.saturating_sub(1),
                K::Down => *selected = (*selected + 1).min(places.len().saturating_sub(1)),
                K::Enter => {
                    if let Some(place) = places.get(*selected) {
                        let result = vibe_wt::run_switch_in_place(
                            &self.repo_root,
                            &env,
                            &vibe_wt::InPlaceSwitchOptions {
                                target: branch.clone(),
                                in_place: Some(place.id.clone()),
                                create: false,
                                base: None,
                                execute: Vec::new(),
                                no_cd: true,
                                yes: false,
                                is_tty: false,
                            },
                        );
                        if let Err(e) = &result {
                            *error = Some(e.to_string());
                        } else {
                            return self.mutation_result(result);
                        }
                    }
                }
                _ => {}
            },
            BranchOverlay::DeleteConfirm { branch, state, .. } => match state.handle_key(key) {
                DangerOutcome::Cancelled => return Handled,
                DangerOutcome::Confirmed => {
                    return self.mutation_result(vibe_wt::run_branch_delete(
                        &self.repo_root,
                        &env,
                        branch,
                        true,
                        false,
                    ));
                }
                DangerOutcome::Pending => {}
            },
            BranchOverlay::UndoConfirm {
                cwd, op_id, state, ..
            } => match state.handle_key(key) {
                DangerOutcome::Cancelled => return Handled,
                DangerOutcome::Confirmed => {
                    return self.mutation_result(vibe_wt::run_undo(
                        cwd,
                        &env,
                        &vibe_wt::UndoOptions {
                            op_id: op_id.clone(),
                            list: false,
                            dry_run: false,
                        },
                    ));
                }
                DangerOutcome::Pending => {}
            },
            BranchOverlay::Filter => {
                if key.code == K::Enter {
                    return Handled;
                }
                edit(&mut self.filter, key);
                self.move_selection(0);
            }
            BranchOverlay::History(row) => {
                let slot = self.active_slot_mut();
                match key.code {
                    K::Up => *row = row.saturating_sub(1),
                    K::Down => {
                        *row = (*row + 1).min(slot.history.entries().len().saturating_sub(1))
                    }
                    K::Enter => {
                        while slot.history.position() > *row {
                            if !slot.history_back() {
                                break;
                            }
                        }
                        while slot.history.position() < *row {
                            if !slot.history_forward() {
                                break;
                            }
                        }
                        return Handled;
                    }
                    _ => {}
                }
            }
        }
        let error = match &overlay {
            BranchOverlay::Create { error, .. }
            | BranchOverlay::Rename { error, .. }
            | BranchOverlay::SwitchInPlace { error, .. } => error.clone(),
            _ => None,
        };
        self.overlay = Some(overlay);
        error.map_or(Handled, Notice)
    }
}
fn edit(text: &mut String, key: KeyEvent) {
    match key.code {
        K::Char(c) if !c.is_control() && !key.modifiers.intersects(M::CONTROL | M::ALT) => {
            text.push(c)
        }
        K::Backspace => {
            text.pop();
        }
        _ => {}
    }
}
