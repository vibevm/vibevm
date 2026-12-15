specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

impl SubtreeModalState {
    pub(crate) fn handle_key(&mut self, key: KeyEvent) -> SubtreeModalAction {
        use SubtreeModalAction::*;
        if key.kind != KeyEventKind::Press {
            return Continue;
        }
        let field = self.fields()[self.focus % self.fields().len()];
        match key.code {
            KeyCode::Esc => return Cancelled,
            KeyCode::Tab => self.focus = (self.focus + 1) % self.fields().len(),
            KeyCode::BackTab => {
                self.focus = (self.focus + self.fields().len() - 1) % self.fields().len()
            }
            KeyCode::Enter if self.cannot_confirm().is_none() => {
                let destination = self.destinations[self.dest_idx].clone();
                return match self.kind {
                    SubtreeModalKind::Copy => ConfirmCopy(SubtreeCopyModalRequest {
                        by_place: self.by_place,
                        source_label: self.source_label.clone(),
                        destination,
                        strategy: self.strategy,
                        name_template: self.name_template.clone(),
                        create_worktrees: self.create_worktrees,
                        with_uncommitted: self.with_uncommitted,
                        all_living_branches: self.all_living_branches,
                        run_hooks: self.run_hooks,
                    }),
                    SubtreeModalKind::Move => ConfirmMove(SubtreeMoveModalRequest {
                        by_place: self.by_place,
                        source_label: self.source_label.clone(),
                        destination,
                        strategy: self.strategy,
                        descendants_together: self.descendants_together,
                        include_external_dependents: self.include_external_dependents,
                        catch_up: self.catch_up,
                    }),
                };
            }
            KeyCode::Char(c)
                if field == Field::NameTemplate
                    && !c.is_control()
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.name_template.push(c)
            }
            KeyCode::Backspace if field == Field::NameTemplate => {
                self.name_template.pop();
            }
            KeyCode::Char('1') => self.strategy = SubtreeModalStrategy::AsIs,
            KeyCode::Char('2') => self.strategy = SubtreeModalStrategy::Accumulate,
            KeyCode::Char('3') => self.strategy = SubtreeModalStrategy::OwnWork,
            KeyCode::Left | KeyCode::Right => {
                let right = key.code == KeyCode::Right;
                if field == Field::Destination && !self.destinations.is_empty() {
                    let n = self.destinations.len();
                    self.dest_idx = (self.dest_idx % n + if right { 1 } else { n - 1 }) % n;
                } else if field == Field::Strategy {
                    use SubtreeModalStrategy::*;
                    let strategies = [AsIs, Accumulate, OwnWork];
                    let i = strategies
                        .iter()
                        .position(|s| *s == self.strategy)
                        .unwrap_or(0);
                    self.strategy = strategies[(i + if right { 1 } else { 2 }) % 3];
                }
            }
            KeyCode::Char(' ') => {
                let flag = match field {
                    Field::CreateWorktrees => Some(&mut self.create_worktrees),
                    Field::WithUncommitted => Some(&mut self.with_uncommitted),
                    Field::AllLivingBranches => Some(&mut self.all_living_branches),
                    Field::CatchUp => Some(&mut self.catch_up),
                    Field::RunHooks => Some(&mut self.run_hooks),
                    Field::DescendantsTogether => Some(&mut self.descendants_together),
                    Field::ExternalDependents => Some(&mut self.include_external_dependents),
                    _ => None,
                };
                if let Some(flag) = flag {
                    *flag = !*flag;
                }
            }
            _ => {}
        }
        Continue
    }
}
