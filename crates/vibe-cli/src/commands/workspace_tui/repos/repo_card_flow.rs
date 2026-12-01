use super::{
    repo_card::{Event, Mode, RepoCard},
    *,
};
use std::collections::BTreeMap;
impl ReposState {
    pub(super) fn open_repo_card(&mut self) {
        let Some(repo) = self.selected_repo().cloned() else {
            return;
        };
        let count = self.packages.get(&repo.name).and_then(|p| match p {
            Packages::Ready(v) => Some(v.len()),
            _ => None,
        });
        let target = self.action_target();
        let tx = self.tx.clone();
        let identity = target.registry_identity.clone().unwrap_or_default();
        let copy = repo.clone();
        std::thread::spawn(move || {
            let _ = tx.send(LoadResult::RepoCard(
                identity,
                repo_card_data::Snapshot::load(&copy),
            ));
        });
        self.profile.repo_card = Some(RepoCard::new(repo, target, count));
        self.profile.repo_detail = true;
    }
    pub(super) fn repo_card_key(&mut self, key: KeyEvent, lang: UiLang) {
        let Some(card) = &mut self.profile.repo_card else {
            return;
        };
        match card.handle(key) {
            Event::Keep => {}
            Event::Close => {
                self.profile.repo_card = None;
                self.profile.repo_detail = false;
            }
            Event::Share => self.open_share(),
            Event::Save(batch) => self.profile.batch = Some(batch),
            Event::Action(kind) => {
                let target = card.target.clone();
                if !kind.available(&target) {
                    return;
                }
                match kind {
                    actions::ActionKind::Gc => {
                        self.action =
                            Some(kind.pending(
                                target,
                                BTreeMap::from([("dry_run".into(), "true".into())]),
                            ))
                    }
                    actions::ActionKind::Recover => {
                        self.action = Some(kind.pending(target, BTreeMap::new()))
                    }
                    actions::ActionKind::DeleteRemote
                        if target.peer_id.as_deref().is_none_or(str::is_empty) =>
                    {
                        preparation::start(self, target, lang)
                    }
                    _ => self.open_action_form(kind, target, lang),
                }
            }
        }
    }
    pub(super) fn finish_repo_batch(&mut self, success: bool) -> bool {
        let Some(card) = &mut self.profile.repo_card else {
            return false;
        };
        if card.mode != Mode::Saving {
            return false;
        }
        if !success {
            // A batch can have applied a prefix. Never silently retry a stale draft.
            card.mode = Mode::Edit;
            card.error = true;
            card.failed = true;
            return true;
        }
        let target = card.target.clone();
        let fields = card.fields.clone();
        let Some(mut registry) = card.repo.registry.clone() else {
            return true;
        };
        if let Some(spot) = &mut registry.spot {
            if fields.depth != card.original.depth {
                spot.depth = fields.depth.parse().ok();
            }
            if fields.account != card.original.account {
                spot.account = (fields.account != "default").then(|| fields.account.clone());
            }
        }
        registry.enabled = fields.enabled;
        let expected = actions::registry_identity(&registry).unwrap_or_default();
        self.resume_after_action(Some(target.repo.clone()));
        self.profile.restore_repo = Some((target.repo, target.scope, expected, fields));
        true
    }
    pub(super) fn restore_repo_card(&mut self) -> bool {
        let Some((alias, scope, expected, _)) = self.profile.restore_repo.as_ref() else {
            return false;
        };
        if self.repo_loading {
            return false;
        }
        let Some(index) = self.repos.iter().position(|r| {
            r.source_scope == *scope
                && r.registry.as_ref().is_some_and(|r| {
                    r.name == *alias && actions::registry_identity(r).as_ref() == Some(expected)
                })
        }) else {
            self.profile.restore_repo = None;
            return true;
        };
        self.repo_selection = index;
        self.pane = Pane::Repos;
        self.filter.clear();
        let restored = self
            .profile
            .restore_repo
            .take()
            .map(|(_, _, _, fields)| fields);
        self.open_repo_card();
        if let Some(fields) = restored
            && let Some(card) = &mut self.profile.repo_card
        {
            card.fields = fields.clone();
            card.original = fields;
            card.accept_cached_metadata = false;
        }
        true
    }
    pub(in crate::commands::workspace_tui) fn repo_card_dismissible(&self) -> bool {
        self.profile
            .repo_card
            .as_ref()
            .is_some_and(RepoCard::dismissible)
    }
    pub(in crate::commands::workspace_tui) fn repo_card_buttons(
        &self,
        area: Rect,
        lang: UiLang,
    ) -> Vec<(Rect, KeyEvent)> {
        if self.profile.share.is_some() || self.form.is_some() || self.preparation.is_some() {
            return Vec::new();
        }
        self.profile
            .repo_card
            .as_ref()
            .map(|c| {
                repo_card_render::buttons(c, area, lang)
                    .into_iter()
                    .map(|(r, _, k)| (r, k))
                    .collect()
            })
            .unwrap_or_default()
    }
}
