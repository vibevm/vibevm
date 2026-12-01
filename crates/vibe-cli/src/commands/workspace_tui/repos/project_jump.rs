use super::{ReposState, actions::ActionKind, menu};
use crate::commands::tg_i18n::UiLang;

impl ReposState {
    /// A read-only profile is navigable; drafts, share, cover zoom and forms remain captive.
    fn navigable_card(&self) -> bool {
        !self.preview.full
            && self.profile.share.is_none()
            && self.form.is_none()
            && self.preparation.is_none()
            && self.menu_selection.is_none()
            && self.profile.card.as_ref().is_some_and(|c| c.in_view())
    }
    pub(in crate::commands::workspace_tui) fn set_return_hint(&mut self, project: Option<&str>) {
        if let Some(card) = self.profile.card.as_mut() {
            let p = card.package();
            card.tree_link = project
                .is_some_and(|s| s.split_once('/') == Some((p.group.as_str(), p.name.as_str())));
        }
    }
    pub(in crate::commands::workspace_tui) fn return_from_profile(
        &mut self,
        project: &str,
    ) -> bool {
        self.set_return_hint(Some(project));
        if self.navigable_card() && self.profile.card.as_ref().is_some_and(|c| c.tree_link) {
            self.profile.card = None;
            self.preview.clear();
            true
        } else {
            false
        }
    }
    pub(in crate::commands::workspace_tui) fn palette_allowed(&self) -> bool {
        !self.captures_keys()
            || self.navigable_card()
            || (self.profile.repo_detail && self.profile.share.is_none() && self.form.is_none())
    }
    pub(in crate::commands::workspace_tui) fn quick_action(
        &mut self,
        kind: ActionKind,
        lang: UiLang,
    ) -> bool {
        self.profile.card = None;
        self.profile.repo_detail = false;
        if !kind.available(&self.action_target()) {
            return false;
        }
        menu::start(self, kind, lang);
        true
    }
}
