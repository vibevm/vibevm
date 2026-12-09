//! Connect the maintainer workbench to the project tree and confirmed job runner.
use super::{
    contrib::{
        Outcome,
        deploy::{DeployConfirmation, DeployDecision, DeployPlan, DeployRequest},
        settings::{SettingsEditor, SettingsEvent},
    },
    tui_store::contrib::{AreaPublishDefaults, PackagePublishDefaults, PublishSettings},
    *,
};
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyEventKind};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Area(String),
    Package(String),
}
enum Overlay {
    Settings(Owner, Box<SettingsEditor>),
    Confirm(DeployConfirmation),
}
#[derive(Default)]
pub(super) struct Composer {
    overlay: Option<Overlay>,
    captions: BTreeMap<Owner, String>,
}
impl WorkspaceApp {
    pub(super) fn activate_contrib(&mut self) {
        if let Some(layout) = &self.layout {
            self.contrib.activate(layout);
        }
    }
    fn settings_for(&self, area: &str, package: Option<&str>) -> (PublishSettings, String) {
        let store = &self.contrib.store;
        let area_settings = store
            .area_publish_defaults
            .iter()
            .find(|r| r.area_id == area);
        let override_settings = package.and_then(|id| {
            store
                .package_publish_defaults
                .iter()
                .find(|r| r.package_id == id)
        });
        let (mut settings, owner) = if let Some(row) = override_settings {
            (row.settings.clone(), Owner::Package(row.package_id.clone()))
        } else {
            (
                area_settings
                    .map(|r| r.settings.clone())
                    .unwrap_or_default(),
                Owner::Area(area.into()),
            )
        };
        if settings.targets.is_empty() && settings.target_alias.is_empty() {
            if let Some(row) = area_settings {
                settings.targets.clone_from(&row.settings.targets);
                settings.target_alias.clone_from(&row.settings.target_alias);
            }
            if settings.targets.is_empty()
                && settings.target_alias.is_empty()
                && let Some(coord) = package.and_then(|id| self.contrib.coordinate(id))
            {
                let matches = self.repos.publish_choices(Some(coord));
                if let [target] = matches.as_slice() {
                    settings.targets.push(target.clone());
                }
            }
        }
        (
            settings,
            self.composer
                .captions
                .get(&owner)
                .cloned()
                .unwrap_or_default(),
        )
    }
    pub(super) fn contrib_key(&mut self, key: KeyEvent) -> Result<Control<AppEvent>> {
        match self.contrib.handle(key, self.lang) {
            Outcome::Keep => {}
            Outcome::Quit => {
                self.quit = true;
                return Ok(Control::Quit);
            }
            Outcome::OpenFiles(left) => {
                self.navigate(Screen::Files, NavIntent::OpenFiles { left, right: None });
            }
            Outcome::FocusWorktree { common_dir, path } => {
                self.navigate(
                    Screen::Worktrees,
                    NavIntent::FocusWorktree { common_dir, path },
                );
            }
            Outcome::OpenProject(path) => {
                if self.open_project_in_tree(&path).is_err() {
                    self.contrib.status=self.lang.tr("Cannot open project; check its manifest and unsaved settings","Не удалось открыть проект: проверьте манифест и несохранённые настройки").into();
                }
            }
            Outcome::EditSettings {
                area_id,
                package_id,
            } => {
                let (settings, caption) = self.settings_for(&area_id, package_id.as_deref());
                let base = package_id
                    .as_ref()
                    .and_then(|id| {
                        self.contrib
                            .store
                            .managed_packages
                            .iter()
                            .find(|p| &p.id == id)
                    })
                    .map(|p| PathBuf::from(&p.path))
                    .unwrap_or_else(|| self.root.clone());
                let owner = package_id
                    .map(Owner::Package)
                    .unwrap_or(Owner::Area(area_id));
                let editor = SettingsEditor::new(settings, base, self.repos.publish_choices(None))
                    .with_inline_text(caption);
                self.composer.overlay = Some(Overlay::Settings(owner, Box::new(editor)));
            }
            Outcome::Deploy {
                area_id,
                package_ids,
            } => {
                let mut requests = Vec::new();
                for id in package_ids {
                    let Some(p) = self
                        .contrib
                        .store
                        .managed_packages
                        .iter()
                        .find(|p| p.id == id)
                    else {
                        self.contrib.status = self
                            .lang
                            .tr("Managed package not found", "Управляемый пакет не найден")
                            .into();
                        return Ok(Control::Changed);
                    };
                    let (settings, inline_text) = self.settings_for(&area_id, Some(&id));
                    requests.push(DeployRequest {
                        package_id: id,
                        directory: PathBuf::from(&p.path),
                        settings,
                        inline_text,
                    });
                }
                match DeployPlan::build(requests) {
                    Ok(plan) => {
                        self.composer.overlay =
                            Some(Overlay::Confirm(DeployConfirmation::new(plan)))
                    }
                    Err(error) => {
                        if let Some(id) = error.package_id {
                            self.contrib.focus(&area_id, Some(&id));
                        }
                        self.contrib.status = format!(
                            "{} · [e] {}",
                            error.message,
                            self.lang.tr("Edit settings", "Настроить")
                        );
                    }
                }
            }
        }
        Ok(Control::Changed)
    }
    pub(super) fn composer_event(&mut self, event: &Event) -> Result<Option<Control<AppEvent>>> {
        let Some(overlay) = self.composer.overlay.as_mut() else {
            return Ok(None);
        };
        let Event::Key(key) = event else {
            return Ok(Some(Control::Continue));
        };
        if key.kind != KeyEventKind::Press {
            return Ok(Some(Control::Continue));
        }
        match overlay {
            Overlay::Confirm(confirm) => match confirm.key(*key) {
                DeployDecision::Stay => {}
                DeployDecision::Cancel => self.composer.overlay = None,
                DeployDecision::Deploy(plan) => {
                    self.composer.overlay = None;
                    return Ok(Some(self.submit(PendingAction::Deploy(plan))));
                }
            },
            Overlay::Settings(owner, editor) => match editor.handle(*key, self.lang) {
                SettingsEvent::Keep => {}
                SettingsEvent::Cancel => self.composer.overlay = None,
                SettingsEvent::Save(draft) => {
                    let store = &mut self.contrib.store;
                    match &*owner {
                        Owner::Area(id) => {
                            store.area_publish_defaults.retain(|p| p.area_id != *id);
                            store.area_publish_defaults.push(AreaPublishDefaults {
                                area_id: id.clone(),
                                settings: draft.settings,
                            });
                        }
                        Owner::Package(id) => {
                            store
                                .package_publish_defaults
                                .retain(|p| p.package_id != *id);
                            store.package_publish_defaults.push(PackagePublishDefaults {
                                package_id: id.clone(),
                                settings: draft.settings,
                            });
                        }
                    }
                    self.composer
                        .captions
                        .insert(owner.clone(), draft.inline_text);
                    self.composer.overlay = None;
                    self.contrib.persist();
                }
            },
        }
        Ok(Some(Control::Changed))
    }
    pub(super) fn composer_open(&self) -> bool {
        self.composer.overlay.is_some()
    }
    pub(super) fn composer_editor_mouse(
        &mut self,
        m: ratatui_crossterm::crossterm::event::MouseEvent,
    ) -> bool {
        if let Some(Overlay::Settings(_, ed)) = &mut self.composer.overlay {
            ed.editor_mouse(m)
        } else {
            false
        }
    }
    pub(super) fn draw_composer(&self, area: Rect, buf: &mut Buffer) {
        match &self.composer.overlay {
            Some(Overlay::Settings(_, editor)) => {
                editor.draw(area, buf, &self.theme, self.lang);
                editor.draw_editor_overlay(area, buf, &self.theme, self.lang);
            }
            Some(Overlay::Confirm(confirm)) => confirm.draw(area, buf, &self.theme, self.lang),
            None => {}
        }
    }
    pub(super) fn poll_composer(&mut self) -> bool {
        match &mut self.composer.overlay {
            Some(Overlay::Settings(_, editor)) => editor.refresh_preview(),
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "contrib_bridge_tests.rs"]
mod tests;
