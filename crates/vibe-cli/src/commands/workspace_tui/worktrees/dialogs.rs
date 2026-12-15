//! Modal consent is local UI state, not Git force or hook approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::super::changes::{ChangesOverlayAction, ChangesProviderState};
use super::{actions::*, *};
use crate::commands::tree::tui::ui::{DangerModal, DangerModalState, DangerOutcome};
use ratatui_core::widgets::Widget;
use ratatui_crossterm::crossterm::event::KeyEventKind;
use ratatui_widgets::{
    block::Block,
    clear::Clear,
    paragraph::{Paragraph, Wrap},
};

enum Page {
    Edit,
    Choose,
    Danger(DangerModalState),
}
pub(super) struct Dialog {
    pub(super) job: WorktreeJobRequest,
    pub(super) merge_modal: Option<merge_modal::MergeModalModel>,
    pub(super) carry_picker: Option<Box<ChangesProviderState>>,
    page: Page,
    error: Option<String>,
}
impl WorkspaceApp {
    pub(super) fn open_purge(&mut self) {
        match self.lifecycle_request(WorktreeCommand::Remove) {
            Ok(mut job) => {
                job.operation = Operation::PurgeNow;
                self.worktrees.dialog = Some(Dialog {
                    job,
                    merge_modal: None,
                    carry_picker: None,
                    page: Page::Danger(Default::default()),
                    error: None,
                });
            }
            Err(e) => self.worktree_notice(&e.to_string()),
        }
    }
    pub(super) fn open_lifecycle(&mut self, cmd: WorktreeCommand) {
        if let Err(e) = merge_modal::inspect_readonly(|| {
            self.open_lifecycle_inner(cmd);
            Ok(())
        }) {
            self.worktree_notice(&e.to_string());
        }
    }
    fn open_lifecycle_inner(&mut self, cmd: WorktreeCommand) {
        match self.lifecycle_request(cmd) {
            Ok(mut job) => {
                let merge_modal = if matches!(job.operation, Operation::Merge { .. }) {
                    let inspected = if self.worktrees.dual.marks.ids().len() >= 2 {
                        merge_modal::MergeModalModel::inspect_batch(self, &mut job)
                    } else {
                        merge_modal::MergeModalModel::inspect_single(
                            &job.target.canonical_path,
                            job.target.expected_branch.as_deref().unwrap_or_default(),
                            &self
                                .worktrees
                                .model
                                .nodes
                                .iter()
                                .find(|n| n.key.path == job.target.canonical_path)
                                .map(inventory::Node::display_coordinate)
                                .unwrap_or_else(|| job.target.canonical_path.display().to_string()),
                        )
                    };
                    match inspected {
                        Ok(m) => {
                            m.apply(&mut job);
                            Some(m)
                        }
                        Err(e) => {
                            self.worktree_notice(&e.to_string());
                            return;
                        }
                    }
                } else {
                    None
                };
                let page = match job.operation {
                    Operation::Remove(_) if !job.descendants.is_empty() => Page::Choose,
                    Operation::Remove(_) => Page::Danger(Default::default()),
                    _ => Page::Edit,
                };
                self.worktrees.dialog = Some(Dialog {
                    job,
                    merge_modal,
                    carry_picker: None,
                    page,
                    error: None,
                });
                self.dismiss_toasts();
            }
            Err(e) => self.worktree_notice(&e.to_string()),
        }
    }
    pub(in crate::commands::workspace_tui) fn lifecycle_event(
        &mut self,
        event: &Event,
    ) -> Option<Control<AppEvent>> {
        if let Some((repo_hint, selector, mut modal)) = self.worktrees.subtree_modal.take() {
            use super::super::subtree_modal::{SubtreeModalAction::*, exec::*};
            let action = match event {
                Event::Key(k) if k.kind == KeyEventKind::Press => modal.handle_key(*k),
                _ => Continue,
            };
            let result = match action {
                Continue => {
                    self.worktrees.subtree_modal = Some((repo_hint, selector, modal));
                    return Some(Control::Changed);
                }
                Cancelled => return Some(Control::Changed),
                ConfirmCopy(req) => execute_copy(&repo_hint, &selector, &req),
                ConfirmMove(req) => execute_move(&repo_hint, &selector, &req),
            };
            match result {
                Ok(msg) => {
                    self.refresh_worktrees(None);
                    self.worktree_notice(&msg);
                }
                Err(msg) => {
                    self.refresh_worktrees(None);
                    self.worktree_notice(&msg);
                }
            }
            return Some(Control::Changed);
        }
        if let Some(mut picker) = self.worktrees.commit_modal.take() {
            let action = match event {
                Event::Key(k) => picker.handle_key(*k),
                _ => ChangesOverlayAction::Continue,
            };
            match action {
                ChangesOverlayAction::Cancelled => {}
                ChangesOverlayAction::Committed(rep) => {
                    self.worktree_notice(&format!(
                        "Committed {} ({} files)",
                        &rep.commit_oid[..7.min(rep.commit_oid.len())],
                        rep.committed_paths.len()
                    ));
                    self.refresh_worktrees(None);
                }
                _ => self.worktrees.commit_modal = Some(picker),
            }
            return Some(Control::Changed);
        }
        if self.worktrees.overlay.is_some() {
            return self.slot_overlay_event(event);
        }
        if let Some((mut branch, mut err)) = self.worktrees.selector_prompt.take() {
            use super::super::SelectorChoice;
            match event {
                Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                    K::Esc => return Some(Control::Changed),
                    K::Backspace => {
                        branch.pop();
                        err = None;
                    }
                    K::Char(c)
                        if !c.is_control()
                            && !k
                                .modifiers
                                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        branch.push(c);
                        err = None;
                    }
                    K::Enter => {
                        let trimmed = branch.trim();
                        if trimmed.is_empty() {
                            self.worktrees.selector_create = Some(SelectorChoice::CreateAuto);
                            return Some(Control::Quit);
                        } else if vibe_wt::is_valid_literal_branch_name(trimmed) {
                            self.worktrees.selector_create =
                                Some(SelectorChoice::CreateNamed(trimmed.to_owned()));
                            return Some(Control::Quit);
                        }
                        err = Some(
                            "Enter a valid literal branch name or leave empty for auto petname"
                                .into(),
                        );
                    }
                    _ => {}
                },
                Event::Paste(text) => {
                    branch.extend(text.chars().filter(|c| !c.is_control()));
                    err = None;
                }
                _ => {}
            }
            self.worktrees.selector_prompt = Some((branch, err));
            return Some(Control::Changed);
        }
        let mut d = self.worktrees.dialog.take()?;
        if let Some(mut picker) = d.carry_picker.take() {
            let action = match event {
                Event::Key(k) => picker.handle_key(*k),
                _ => ChangesOverlayAction::Continue,
            };
            match action {
                ChangesOverlayAction::Cancelled => {}
                ChangesOverlayAction::ConfirmedCarry(paths) => {
                    if let Some(m) = &mut d.merge_modal {
                        m.carry_paths = paths;
                        m.apply(&mut d.job);
                    }
                }
                _ => d.carry_picker = Some(picker),
            }
            self.worktrees.dialog = Some(d);
            return Some(Control::Changed);
        }
        let mut launch = false;
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
        {
            if k.code == K::Esc {
                return Some(Control::Changed);
            }
            if let Some(m) = &mut d.merge_modal {
                match k.code {
                    K::Char('c') if m.outside_git_count > 0 && m.batch_items.is_empty() => {
                        match vibe_wt::git::audit::without_preview_writes(|| {
                            let repo = vibe_wt::RepoContext::discover(&m.source_path)?;
                            ChangesProviderState::for_carry(
                                &repo,
                                &m.source_path,
                                m.target_worktree_path.as_deref(),
                                m.source_label.clone(),
                                m.selected_target().to_owned(),
                            )
                        }) {
                            Ok(picker) => {
                                d.carry_picker = Some(Box::new(picker));
                                d.error = None;
                            }
                            Err(e) => d.error = Some(e.to_string()),
                        }
                    }
                    K::Left | K::Right | K::Char('t') => {
                        if let Err(e) = m.switch_target(k.code != K::Left) {
                            d.error = Some(e.to_string());
                        }
                    }
                    K::Tab => m.toggle_keep(),
                    K::Enter => launch = true,
                    _ => {}
                }
                m.apply(&mut d.job);
            } else {
                match &mut d.page {
                    Page::Danger(s) => match s.handle_key(*k) {
                        DangerOutcome::Cancelled => return Some(Control::Changed),
                        DangerOutcome::Confirmed => launch = true,
                        _ => {}
                    },
                    Page::Choose => match k.code {
                        K::Char('r' | 'к') | K::Char('s' | 'ы') => {
                            d.job.operation =
                                Operation::Remove(if matches!(k.code, K::Char('r' | 'к')) {
                                    Removal::Reparent
                                } else {
                                    Removal::Recursive
                                });
                            d.page = Page::Danger(Default::default());
                        }
                        K::Enter => return Some(Control::Changed),
                        _ => {}
                    },
                    Page::Edit => match &mut d.job.operation {
                        Operation::Create {
                            branch,
                            child,
                            no_stash,
                        } => match k.code {
                            K::Tab => *child = !*child,
                            K::F(2) => *no_stash = !*no_stash,
                            K::Backspace => {
                                branch.pop();
                            }
                            K::Char(c)
                                if !c.is_control()
                                    && !k
                                        .modifiers
                                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                            {
                                branch.push(c);
                                d.error = None;
                            }
                            K::Enter if vibe_wt::is_valid_literal_branch_name(branch) => {
                                launch = true
                            }
                            K::Enter => d.error = Some("Enter a valid literal branch name".into()),
                            _ => {}
                        },
                        Operation::Merge { keep, .. } => match k.code {
                            K::Tab => *keep = !*keep,
                            K::Enter if !*keep => d.page = Page::Danger(Default::default()),
                            K::Enter => launch = true,
                            _ => {}
                        },
                        _ => {}
                    },
                }
            }
        } else if let Event::Paste(text) = event
            && matches!(d.page, Page::Edit)
            && let Operation::Create { branch, .. } = &mut d.job.operation
        {
            branch.extend(text.chars().filter(|c| !c.is_control()));
        }
        if launch {
            return Some(self.submit(PendingAction::Worktree(Box::new(d.job))));
        }
        self.worktrees.dialog = Some(d);
        Some(Control::Changed)
    }
    pub(in crate::commands::workspace_tui) fn draw_lifecycle(&self, area: Rect, buf: &mut Buffer) {
        if let Some((_, _, modal)) = &self.worktrees.subtree_modal {
            modal.draw(area, buf, &self.theme);
            return;
        }
        if let Some(picker) = &self.worktrees.commit_modal {
            Clear.render(area, buf);
            picker.draw(area, buf, &self.theme, self.lang);
            return;
        }
        if self.worktrees.overlay.is_some() {
            self.draw_slot_overlay(area, buf);
            return;
        }
        if let Some((branch, err)) = &self.worktrees.selector_prompt {
            let w = area.width.min(76);
            let h = area.height.min(8);
            let r = Rect::new(
                area.x + (area.width - w) / 2,
                area.y + (area.height - h) / 2,
                w,
                h,
            );
            let mut frame = Block::bordered().title(" New worktree for agent ");
            if self.theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
                frame = frame.border_set(super::render::ASCII_BORDER);
            }
            Clear.render(r, buf);
            Paragraph::new(format!("Branch (empty = auto petname): {branch}_\nEnter: Create & launch   Esc: Cancel\n{}", err.as_deref().unwrap_or("")))
                .wrap(Wrap { trim: false }).style(self.theme.panel()).block(frame).render(r,buf);
            return;
        }
        let Some(d) = &self.worktrees.dialog else {
            return;
        };
        if let Some(picker) = &d.carry_picker {
            Clear.render(area, buf);
            picker.draw(area, buf, &self.theme, self.lang);
            return;
        }
        if let Some(m) = &d.merge_modal {
            merge_modal::draw_merge_modal(m, area, buf, &self.theme, d.error.as_deref());
            return;
        }
        let path = repos::safe_text(&d.job.target.canonical_path.display().to_string());
        let op = match &d.job.operation {
            Operation::Create {
                branch,
                child,
                no_stash,
            } => format!(
                "Branch: {branch}\nTab: {}   F2: {}",
                if *child { "Child" } else { "Independent" },
                if *no_stash {
                    "--no-stash"
                } else {
                    "Dirty transfer"
                }
            ),
            Operation::Merge { target, keep, .. } => format!(
                "{} -> {} @ {}\nTab: {}",
                d.job
                    .target
                    .expected_branch
                    .as_deref()
                    .unwrap_or("detached"),
                target,
                d.job.target.expected_target_oid.as_deref().unwrap_or("?"),
                if *keep {
                    "Keep source"
                } else {
                    "Remove source"
                }
            ),
            Operation::MergeBatch(items) => format!("Batch merge: {} worktrees", items.len()),
            Operation::PurgeNow => "Permanent purge; cannot undo".into(),
            Operation::Remove(mode) => {
                format!("Remove ({mode:?}); {} descendants", d.job.descendants.len())
            }
        };
        if let Page::Danger(state) = &d.page {
            let purge = matches!(d.job.operation, Operation::PurgeNow);
            let headline = if purge {
                self.lang.tr(
                    "Purge worktree permanently?",
                    "Удалить рабочее дерево навсегда?",
                )
            } else if matches!(d.job.operation, Operation::Remove(_)) {
                self.lang.tr("Remove worktree?", "Удалить рабочее дерево?")
            } else {
                self.lang
                    .tr("Confirm worktree action", "Подтвердите действие")
            };
            let summary = if purge {
                vec![
                    format!(
                        "Branch: {}",
                        repos::safe_text(
                            d.job
                                .target
                                .expected_branch
                                .as_deref()
                                .unwrap_or("detached")
                        )
                    ),
                    format!("Path: {path}"),
                    self.lang
                        .tr(
                            "Permanent purge; cannot undo",
                            "Удаление навсегда; отменить нельзя",
                        )
                        .into(),
                ]
            } else {
                vec![path, op]
            };
            let mut modal = DangerModal::new(
                headline,
                summary,
                self.lang.tr(
                    "Git safety checks remain enabled",
                    "Проверки безопасности Git остаются включены",
                ),
                self.lang,
            );
            if purge {
                modal = modal.with_buttons(
                    self.lang.tr("[ Cancel ]", "[ Отмена ]"),
                    self.lang
                        .tr("[ Purge permanently ]", "[ Удалить навсегда ]"),
                );
            }
            modal.render(area, buf, &self.theme, state);
            return;
        }
        let w = area.width.min(84);
        let h = area.height.min(10);
        let r = Rect::new(
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
            w,
            h,
        );
        let hint = if matches!(d.page, Page::Choose) {
            "Enter/Esc: Cancel   r: Reparent children   s: Recursive subtree"
        } else {
            "Enter: Continue   Esc: Cancel"
        };
        Clear.render(r, buf);
        Paragraph::new(format!(
            "{path}\n{op}\n{hint}\n{}",
            d.error.as_deref().unwrap_or("")
        ))
        .wrap(Wrap { trim: false })
        .style(self.theme.panel())
        .block(Block::bordered().title(" Worktree action "))
        .render(r, buf);
    }
}
