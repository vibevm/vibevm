#![deny(unsafe_code)]
//! Modal consent is local UI state, not Git force or hook approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::super::changes::{ChangesOverlayAction, ChangesProviderState};
use super::modal_ui::*;
use super::{actions::*, *};
use crate::commands::tree::tui::ui::{DangerModalState, DangerOutcome};
use ratatui_crossterm::crossterm::event::KeyEventKind;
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
                    Operation::Sleep | Operation::Wake | Operation::Remove(_) => {
                        Page::Danger(Default::default())
                    }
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
            modal.draw_localized(area, buf, &self.theme, self.lang);
            return;
        }
        if self.worktrees.overlay.is_some() {
            self.draw_slot_overlay(area, buf);
            return;
        }
        let l = self.lang;
        let invalid = l.tr(
            "Enter a valid literal branch name",
            "Введите допустимое имя ветки",
        );
        if let Some((branch, _)) = &self.worktrees.selector_prompt {
            let enabled =
                branch.trim().is_empty() || vibe_wt::is_valid_literal_branch_name(branch.trim());
            let mut blocks = vec![field(
                l.tr("Branch", "Ветка"),
                branch,
                l.tr("Automatic name", "Автоматическое имя"),
            )];
            if !enabled {
                blocks.push(ModalBlock::Warning(invalid));
            }
            let dialog = spec(
                l,
                ModalKind::Form,
                l.tr("New worktree for agent", "Новое рабочее дерево для агента"),
                blocks,
                l.tr("Create and launch", "Создать и запустить"),
                enabled,
            );
            Modal::paint(area, &dialog, &self.theme, buf);
            return;
        }
        let Some(d) = &self.worktrees.dialog else {
            return;
        };
        if let Some(picker) = &d.carry_picker {
            super::modal_ui::picker(area, buf, &self.theme, self.lang, picker);
            return;
        }
        if let Some(m) = &d.merge_modal {
            merge_modal::draw_merge_modal(m, area, buf, &self.theme, d.error.as_deref(), l);
            return;
        }
        let path = repos::safe_text(&d.job.target.canonical_path.display().to_string());
        let mut blocks = vec![ModalBlock::Paragraph(&path)];
        let summary;
        let branch;
        let mut dialog = match &d.job.operation {
            Operation::Create {
                branch,
                child,
                no_stash,
            } => {
                let valid = vibe_wt::is_valid_literal_branch_name(branch);
                blocks.push(field(
                    l.tr("Branch", "Ветка"),
                    branch,
                    l.tr("New branch name", "Имя новой ветки"),
                ));
                if !valid {
                    blocks.push(ModalBlock::Warning(invalid));
                }
                summary = format!(
                    "Tab: {} · F2: {}",
                    if *child {
                        l.tr("Child", "Дочернее")
                    } else {
                        l.tr("Independent", "Независимое")
                    },
                    if *no_stash {
                        "--no-stash"
                    } else {
                        l.tr("Transfer changes", "Перенос изменений")
                    }
                );
                blocks.push(ModalBlock::Note(&summary));
                spec(
                    l,
                    ModalKind::Form,
                    l.tr("New worktree", "Новое рабочее дерево"),
                    blocks,
                    l.tr("Create worktree", "Создать дерево"),
                    valid,
                )
            }
            Operation::Remove(_) if matches!(d.page, Page::Choose) => {
                blocks.push(ModalBlock::Paragraph(l.tr(
                    "r: Reparent children\ns: Remove entire subtree",
                    "r: Сменить родителя потомков\ns: Удалить всё поддерево",
                )));
                spec(
                    l,
                    ModalKind::Message,
                    l.tr("Choose removal mode", "Способ удаления"),
                    blocks,
                    l.tr("Cancel", "Отмена"),
                    true,
                )
            }
            Operation::Sleep | Operation::Wake => {
                let sleep = matches!(d.job.operation, Operation::Sleep);
                let names = self
                    .roster
                    .snapshot
                    .rows
                    .iter()
                    .filter(|r| {
                        !r.ended
                            && r.owner.workspace.host.0 == "local"
                            && std::path::Path::new(&r.owner.workspace.worktree_id)
                                == d.job.target.canonical_path
                    })
                    .map(|r| repos::safe_text(l.tr(&r.label().en, &r.label().ru)))
                    .collect::<Vec<_>>();
                summary = format!(
                    "{}: {}",
                    l.tr("Active agents / shells", "Активные агенты / терминалы"),
                    names.join(", ")
                );
                if !names.is_empty() {
                    blocks.push(ModalBlock::Warning(&summary));
                }
                let title = if sleep {
                    l.tr("Sleep worktree…", "Усыпить дерево…")
                } else {
                    l.tr("Wake worktree…", "Разбудить дерево…")
                };
                spec(l, ModalKind::Confirm, title, blocks, title, true)
            }
            Operation::PurgeNow => {
                branch = format!(
                    "{}: {}",
                    l.tr("Branch", "Ветка"),
                    repos::safe_text(
                        d.job
                            .target
                            .expected_branch
                            .as_deref()
                            .unwrap_or("detached")
                    )
                );
                blocks.insert(0, ModalBlock::Paragraph(&branch));
                blocks.push(ModalBlock::Warning(l.tr(
                    "Permanent purge; cannot undo",
                    "Удаление навсегда; отменить нельзя",
                )));
                spec(
                    l,
                    ModalKind::Danger,
                    l.tr(
                        "Purge worktree permanently?",
                        "Удалить рабочее дерево навсегда?",
                    ),
                    blocks,
                    l.tr("Purge permanently", "Удалить навсегда"),
                    true,
                )
            }
            Operation::Remove(mode) => {
                summary = format!(
                    "{} · {}: {}",
                    match mode {
                        Removal::Recursive => l.tr("Remove subtree", "Удалить поддерево"),
                        Removal::Reparent => l.tr("Reparent children", "Сменить родителя"),
                        _ => l.tr("Move to trash", "В корзину"),
                    },
                    l.tr("Descendants", "Потомки"),
                    d.job.descendants.len()
                );
                blocks.push(ModalBlock::Warning(&summary));
                spec(
                    l,
                    ModalKind::Danger,
                    l.tr("Remove worktree?", "Удалить рабочее дерево?"),
                    blocks,
                    l.tr("Remove worktree", "Удалить дерево"),
                    true,
                )
            }
            _ => spec(
                l,
                ModalKind::Confirm,
                l.tr("Merge", "Слияние"),
                blocks,
                l.tr("Merge branches", "Слить ветки"),
                true,
            ),
        };
        if let Page::Danger(state) = &d.page {
            dialog.focused_button = usize::from(state.confirmed_selected);
            dialog.blocks.push(ModalBlock::Note(l.tr(
                "Git safety checks remain enabled",
                "Проверки безопасности Git остаются включены",
            )));
        }
        Modal::paint(area, &dialog, &self.theme, buf);
    }
}
