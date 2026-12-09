//! Modal consent is local UI state, not Git force or hook approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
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
    page: Page,
    error: Option<String>,
}
impl WorkspaceApp {
    pub(super) fn open_lifecycle(&mut self, cmd: WorktreeCommand) {
        match self.lifecycle_request(cmd) {
            Ok(job) => {
                let page = match job.operation {
                    Operation::Remove(_) if !job.descendants.is_empty() => Page::Choose,
                    Operation::Remove(_) => Page::Danger(Default::default()),
                    _ => Page::Edit,
                };
                self.worktrees.dialog = Some(Dialog {
                    job,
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
        let mut d = self.worktrees.dialog.take()?;
        let mut launch = false;
        if let Event::Key(k) = event
            && k.kind == KeyEventKind::Press
        {
            if k.code == K::Esc {
                return Some(Control::Changed);
            }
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
                        K::Enter if vibe_wt::is_valid_literal_branch_name(branch) => launch = true,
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
        let Some(d) = &self.worktrees.dialog else {
            return;
        };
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
            Operation::Merge { target, keep } => format!(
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
            Operation::Remove(mode) => {
                format!("Remove ({mode:?}); {} descendants", d.job.descendants.len())
            }
        };
        if let Page::Danger(state) = &d.page {
            DangerModal::new(
                "Confirm worktree action",
                vec![path, op],
                "Git safety checks remain enabled",
                self.lang,
            )
            .render(area, buf, &self.theme, state);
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
