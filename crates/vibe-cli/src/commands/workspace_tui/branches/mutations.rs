#![deny(unsafe_code)]
use super::*;
use BranchActionOutcome::{Handled, Notice, RefreshAll};
impl BranchesState {
    pub(super) fn switch_picker(&mut self) -> BranchActionOutcome {
        let Some(n) = self.selected_node() else {
            return Handled;
        };
        if n.is_remote {
            return Notice(
                self.lang
                    .get()
                    .tr(
                        "Remote-only branch: create a local branch before opening in a place",
                        "Сначала создайте локальную ветку, чтобы открыть её в месте",
                    )
                    .into(),
            );
        }
        if self.places.is_empty() {
            return Notice(
                self.lang
                    .get()
                    .tr("No places available", "Нет доступных мест")
                    .into(),
            );
        }
        self.overlay = Some(BranchOverlay::SwitchInPlace {
            branch: n.name.clone(),
            places: self.places.clone(),
            selected: 0,
            error: None,
        });
        Handled
    }
    pub(super) fn delete(&mut self) -> BranchActionOutcome {
        let Some(n) = self.selected_node() else {
            return Handled;
        };
        if n.is_default || n.is_remote {
            return Notice(
                self.lang
                    .get()
                    .tr(
                        "Cannot delete default or remote-only branch",
                        "Нельзя удалить основную или удалённую ветку",
                    )
                    .into(),
            );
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
                        "{} {name} | {} {}",
                        self.lang.get().tr("Deleted branch", "Удалена ветка"),
                        self.shortcut("undo", "Ctrl+Z"),
                        self.lang.get().tr("undo", "отменить")
                    ))
                }
                Err(e) => Notice(e.to_string()),
            };
        }
        self.overlay = Some(BranchOverlay::DeleteConfirm {
            branch: n.name.clone(),
            summary: copy::delete_summary(n, self.lang.get()),
            state: DangerModalState::new(),
        });
        Handled
    }

    pub(super) fn mutation_result<T>(
        &mut self,
        result: vibe_wt::WtResult<T>,
    ) -> BranchActionOutcome {
        match result {
            Ok(_) => {
                if self.refresh_from_repo(&self.repo_root.clone()) {
                    RefreshAll
                } else {
                    Notice(format!(
                        "{}: {}",
                        self.lang.get().tr(
                            "Operation completed; refresh failed",
                            "Операция завершена, обновление не удалось"
                        ),
                        self.last_error
                            .as_deref()
                            .unwrap_or(self.lang.get().tr("unknown error", "неизвестная ошибка"))
                    ))
                }
            }
            Err(e) => Notice(e.to_string()),
        }
    }
}
