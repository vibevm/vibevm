use super::{ReposState, actions::ActionKind, menu};
use crate::commands::tg_i18n::UiLang;

impl ReposState {
    pub(in crate::commands::workspace_tui) fn create_for_account(
        &mut self,
        alias: &str,
        lang: UiLang,
    ) {
        self.profile = Default::default();
        self.preparation = None;
        self.menu_selection = None;
        self.searching = false;
        self.open_action_form(ActionKind::CreateSpot, Default::default(), lang);
        if let Some(field) = self
            .form
            .as_mut()
            .and_then(|f| f.fields.iter_mut().find(|f| f.id == "account"))
            && let super::form_fields::FieldKind::Text { value, .. } = &mut field.kind
        {
            *value = alias.to_owned();
        }
    }
    pub(in crate::commands::workspace_tui) fn network_action(
        &mut self,
        repo: &str,
        toggle: Option<bool>,
    ) -> Option<super::actions::PendingAction> {
        if !self.jump_repo(repo, "global") {
            return None;
        }
        let target = self.action_target();
        let kind = if toggle.is_some() {
            ActionKind::Toggle
        } else {
            ActionKind::InfoAndLink
        };
        if !kind.available(&target)
            || target.repo != repo
            || toggle.is_some_and(|desired| target.enabled == desired)
        {
            return None;
        }
        Some(kind.pending(target, Default::default()))
    }
    /// A read-only profile is navigable; drafts, share, cover zoom and forms remain captive.
    pub(super) fn navigable_card(&self) -> bool {
        !self.preview.full
            && self.profile.share.is_none()
            && self.form.is_none()
            && self.preparation.is_none()
            && self.menu_selection.is_none()
            && self.profile.card.as_ref().is_some_and(|c| c.in_view())
    }
    pub(in crate::commands::workspace_tui) fn set_return_hint(&mut self, project: Option<&str>) {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        if let Some(card) = self.profile.card.as_mut() {
            let group = super::bindings::GROUP;
            card.tree_key = (
                self.keys.label(group, "tree", "g"),
                self.keys.primary(
                    group,
                    "tree",
                    KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
                ),
            );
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
            || (self.repo_card_dismissible() && self.profile.share.is_none() && self.form.is_none())
    }
    pub(in crate::commands::workspace_tui) fn quick_action(
        &mut self,
        kind: ActionKind,
        lang: UiLang,
    ) -> bool {
        if self
            .profile
            .repo_card
            .as_ref()
            .is_some_and(|c| !c.dismissible())
        {
            return false;
        }
        self.profile.card = None;
        self.profile.repo_card = None;
        self.profile.repo_detail = false;
        if !kind.available(&self.action_target()) {
            return false;
        }
        menu::start(self, kind, lang);
        true
    }
}
