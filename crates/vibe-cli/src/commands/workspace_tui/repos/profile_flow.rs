//! Own the selected profile, independently of selection and asynchronous catalogue reloads.
use super::super::share_modal::ShareModal;
use super::{
    actions::{ActionKind, ActionTarget, PendingAction},
    data::RepoKind,
    forms::Form,
    package_card::{CardEvent, PackageCard},
    publish_defaults::PublishDefaults,
    *,
};

#[derive(Default)]
pub(super) struct ProfileFlow {
    pub(super) card: Option<PackageCard>,
    pub(super) repo_detail: bool,
    pub(super) repo_card: Option<super::repo_card::RepoCard>,
    pub(super) restore_repo: Option<(String, String, String, super::repo_card::Fields)>,
    pub(super) share: Option<ShareModal>,
    pub(super) batch: Option<Vec<PendingAction>>,
    restore: Option<ActionTarget>,
    defaults: Option<PublishDefaults>,
}
impl ProfileFlow {
    pub(super) fn active(&self) -> bool {
        self.card.is_some() || self.repo_detail || self.share.is_some()
    }
}

impl ReposState {
    pub(crate) fn draw_editor_overlay(
        &self,
        area: ratatui_core::layout::Rect,
        buf: &mut ratatui_core::buffer::Buffer,
        theme: &crate::commands::tree::tui::theme::Theme,
        lang: UiLang,
    ) -> bool {
        if let Some(form) = &self.form {
            return form.message.draw_editor(area, buf, theme, lang);
        }
        self.profile
            .card
            .as_ref()
            .is_some_and(|card| card.draw_editor_overlay(area, buf, theme, lang))
    }

    pub(crate) fn editor_mouse(
        &mut self,
        event: ratatui_crossterm::crossterm::event::MouseEvent,
    ) -> bool {
        if let Some(form) = &mut self.form {
            return form.message.handle_editor_mouse(event);
        }
        self.profile
            .card
            .as_mut()
            .is_some_and(|card| card.editor_mouse(event))
    }

    pub(crate) fn restore_packs(&mut self, layout: &super::super::tui_store::TuiStoreLayout) {
        self.packs = super::super::tui_store::packs::PacksState::load(layout);
    }

    pub(crate) fn save_packs(
        &mut self,
        layout: &super::super::tui_store::TuiStoreLayout,
    ) -> std::io::Result<()> {
        self.capture_pack_draft();
        self.packs.save(layout)
    }

    pub(super) fn capture_pack_draft(&mut self) {
        if let Some(card) = &self.profile.card
            && let Some(reference) = card.package_ref()
        {
            if card.discarded() {
                self.packs.clear_draft(&reference);
            } else {
                self.packs.remember_draft(reference, card.file_draft());
            }
        }
    }

    /// Called once after constructing a card, including search/project jumps.
    pub(super) fn remember_pack_open(&mut self) {
        if let Some(card) = &mut self.profile.card
            && let Some(reference) = card.package_ref()
        {
            if let Some(draft) = self.packs.draft(&reference) {
                card.set_draft(draft);
            }
            self.packs.viewed(reference);
        }
    }

    pub(super) fn open_action_form(
        &mut self,
        kind: ActionKind,
        target: ActionTarget,
        lang: UiLang,
    ) {
        let rows = self
            .selected_repo()
            .and_then(|r| self.packages.get(&r.name))
            .and_then(|p| match p {
                Packages::Ready(v) => Some(v.as_slice()),
                _ => None,
            })
            .unwrap_or_default();
        let selected = target.coordinate.as_deref().and_then(|coord| {
            rows.iter()
                .find(|r| format!("{}/{}@{}", r.group, r.name, r.version) == coord)
        });
        self.form = Some(Form::new_in(kind, target, lang, &self.root, selected, rows));
        let path = self.form.as_ref().and_then(|f| f.image_preview_path());
        self.preview.form(&self.root, path);
    }
    pub(super) fn capture_publish_defaults(&mut self) {
        self.profile.defaults = self.form.as_ref().and_then(Form::publish_defaults_snapshot);
    }
    pub(in crate::commands::workspace_tui) fn remember_publish(&mut self, a: &PendingAction) {
        if let PendingAction::Publish(values) = a
            && let Some(prefs) = self.profile.defaults.take()
        {
            prefs.remember_success(&values.target.repo);
        }
    }
    pub(in crate::commands::workspace_tui) fn take_profile_batch(
        &mut self,
    ) -> Option<Vec<PendingAction>> {
        self.profile.batch.take()
    }
    pub(in crate::commands::workspace_tui) fn finish_profile_batch(&mut self, success: bool) {
        if self.finish_repo_batch(success) {
            return;
        }
        if success && let Some(target) = self.profile.card.as_ref().map(|c| c.target().clone()) {
            if let Some(reference) = self
                .profile
                .card
                .as_ref()
                .and_then(PackageCard::package_ref)
            {
                self.packs.clear_draft(&reference);
            }
            // Do not recapture the successfully applied controls during reload.
            self.profile.card = None;
            self.resume_after_action(Some(target.repo.clone()));
            self.profile.restore = Some(target);
        }
    }
    pub(super) fn restore_profile(&mut self) -> bool {
        if self.restore_repo_card() {
            return true;
        }
        let Some(target) = self.profile.restore.as_ref() else {
            return false;
        };
        if self.repo_loading {
            return false;
        }
        let Some(repo) = self.selected_repo() else {
            self.profile.restore = None;
            return false;
        };
        if repo.source_scope != target.scope
            || repo.registry.as_ref().and_then(actions::registry_identity)
                != target.registry_identity
        {
            self.profile.restore = None;
            return false;
        }
        let Some(Packages::Ready(rows)) = self.packages.get(&repo.name) else {
            return false;
        };
        let pos = rows.iter().position(|r| {
            Some(format!("{}/{}@{}", r.group, r.name, r.version)) == target.coordinate
        });
        self.profile.restore = None;
        if let Some(i) = pos {
            self.pane = Pane::Packages;
            self.filter.clear();
            self.package_selection = i;
            self.open_detail();
        }
        true
    }
    pub(super) fn open_detail(&mut self) {
        self.profile.restore = None;
        let Some(repo) = self.selected_repo().cloned() else {
            return;
        };
        if self.pane == Pane::Repos {
            self.open_repo_card();
            return;
        }
        let Some(row) = self
            .visible_packages()
            .get(self.package_selection)
            .map(|p| (*p).clone())
        else {
            return;
        };
        let target = self.action_target();
        self.preview.package(&repo, &row, self.offline, false);
        self.capture_pack_draft();
        self.profile.card = Some(PackageCard::new(repo, row, target, self.root.clone()));
        self.remember_pack_open();
    }
    pub(super) fn open_share(&mut self) {
        let pair = self
            .profile
            .card
            .as_ref()
            .map(|c| (c.repo(), Some(c.package())))
            .or_else(|| self.profile.repo_card.as_ref().map(|c| (&c.repo, None)))
            .or_else(|| {
                let repo = self.selected_repo()?;
                let row = (self.pane == Pane::Packages)
                    .then(|| self.visible_packages().get(self.package_selection).copied())
                    .flatten();
                Some((repo, row))
            });
        let Some((repo, row)) = pair else {
            return;
        };
        let public = repo.registry.as_ref().and_then(|reg| match repo.kind {
            RepoKind::Git => Some(reg.url.as_str()),
            RepoKind::SpotPlain | RepoKind::SpotRaw => reg
                .spot
                .as_ref()
                .filter(|s| s.key_ref.is_none())
                .and_then(|s| {
                    let endpoint = if row.is_some() {
                        s.data.as_ref().unwrap_or(&s.registry)
                    } else {
                        &s.registry
                    };
                    endpoint.url.as_deref()
                }),
            _ => None,
        });
        self.profile.share = Some(match row {
            Some(row) => ShareModal::package(
                &format!("{}/{}@{}", row.group, row.name, row.version),
                public,
                row.post_msg_id,
            ),
            None => ShareModal::repository(
                repo.registry
                    .as_ref()
                    .map_or(repo.name.as_str(), |r| r.name.as_str()),
                public,
            ),
        });
    }
    pub(super) fn profile_key(&mut self, key: KeyEvent, lang: UiLang) {
        use ratatui_crossterm::crossterm::event::KeyCode;
        if let Some(share) = &mut self.profile.share {
            if share.handle(key, lang) {
                self.profile.share = None;
            }
            return;
        }
        if self.preview.full {
            if key.code == KeyCode::Esc {
                self.preview.full = false;
            }
            return;
        }
        if self.profile.repo_card.is_some() {
            self.repo_card_key(key, lang);
            return;
        }
        let Some(card) = self.profile.card.as_mut() else {
            return;
        };
        let old = card.preview_path().map(str::to_owned);
        let event = card.handle(key, lang);
        if old.as_deref() != card.preview_path() {
            if let Some(path) = card.preview_path() {
                self.preview.form(card.preview_root(), Some(path));
            } else {
                self.preview
                    .package(card.repo(), card.package(), self.offline, false);
            }
        }
        self.profile_event(event, lang);
    }
    pub(super) fn profile_event(&mut self, event: CardEvent, lang: UiLang) {
        let Some(card) = self.profile.card.as_mut() else {
            return;
        };
        match event {
            CardEvent::Keep => {}
            CardEvent::Close => {
                self.capture_pack_draft();
                self.profile.card = None;
                self.preview.clear();
            }
            CardEvent::Share => self.open_share(),
            CardEvent::Zoom => {
                self.preview.full = true;
            }
            CardEvent::Cover => {
                self.preview
                    .package(card.repo(), card.package(), self.offline, !self.offline)
            }
            CardEvent::Save(batch) => self.profile.batch = Some(batch),
            CardEvent::Install | CardEvent::Remove => {
                let target = card.target().clone();
                let kind = if matches!(event, CardEvent::Install) {
                    ActionKind::Install
                } else {
                    ActionKind::RemoveVersion
                };
                if kind.available(&target) {
                    self.open_action_form(kind, target, lang);
                }
            }
        }
    }
}
