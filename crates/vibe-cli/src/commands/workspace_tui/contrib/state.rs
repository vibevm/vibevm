use super::{ContribState, Pane, helpers, modals::Modal};
use crate::commands::workspace_tui::tui_store::contrib::{
    ContribArea, EVERYTHING_AREA_ID, ManagedPackage,
};

impl ContribState {
    pub(crate) fn selected_area_id(&self) -> &str {
        self.store
            .areas
            .get(self.area_selection)
            .map_or(EVERYTHING_AREA_ID, |a| a.id.as_str())
    }
    pub(crate) fn selected_package_id(&self) -> Option<&str> {
        let ids = self.visible_packages();
        let id = ids.get(self.package_selection)?;
        self.store
            .managed_packages
            .iter()
            .find(|p| p.id == *id)
            .map(|p| p.id.as_str())
    }
    pub(crate) fn focus(&mut self, area: &str, package: Option<&str>) -> bool {
        let Some(index) = self.store.areas.iter().position(|a| a.id == area) else {
            return false;
        };
        if package.is_some_and(|id| !self.store.areas[index].package_ids.iter().any(|p| p == id)) {
            return false;
        }
        self.area_selection = index;
        self.filter.clear();
        self.searching = false;
        self.folded.remove(area);
        self.package_selection = package
            .and_then(|id| self.visible_packages().iter().position(|p| p == id))
            .unwrap_or(0);
        self.pane = if package.is_some() {
            Pane::Packages
        } else {
            Pane::Areas
        };
        true
    }
    pub(super) fn visible_packages(&self) -> Vec<String> {
        self.store
            .areas
            .get(self.area_selection)
            .map(|a| {
                let area_match = self.matches(&a.name);
                a.package_ids
                    .iter()
                    .filter(|id| area_match || self.package_matches(id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
    pub(super) fn matches(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.filter.to_lowercase())
    }
    pub(super) fn package_matches(&self, id: &str) -> bool {
        self.metadata
            .get(id)
            .is_some_and(|p| self.matches(&p.coordinate) || self.matches(&p.path.to_string_lossy()))
            || self
                .store
                .managed_packages
                .iter()
                .any(|p| p.id == id && (self.matches(&p.path) || self.matches(&p.id)))
    }
    pub(super) fn visible_areas(&self) -> Vec<usize> {
        self.store
            .areas
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                self.matches(&a.name) || a.package_ids.iter().any(|id| self.package_matches(id))
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub(super) fn refresh_metadata(&mut self) {
        self.metadata = self
            .store
            .managed_packages
            .iter()
            .filter_map(|p| {
                helpers::package_info(std::path::Path::new(&p.path))
                    .ok()
                    .map(|info| (p.id.clone(), info))
            })
            .collect();
    }
    pub(super) fn add_package(&mut self, info: super::PackageInfo) -> bool {
        let path = info.path.to_string_lossy().into_owned();
        let id = self
            .store
            .managed_packages
            .iter()
            .find(|p| p.path == path)
            .map(|p| p.id.clone())
            .unwrap_or_else(|| {
                (1..=512)
                    .map(|i| format!("pkg-{i}"))
                    .find(|id| !self.store.managed_packages.iter().any(|p| p.id == *id))
                    .unwrap_or_default()
            });
        let area = self.selected_area_id().to_owned();
        if !self.store.manage(
            ManagedPackage {
                id: id.clone(),
                path,
                staged: true,
            },
            Some(&area),
        ) {
            return false;
        }
        if let Some(Modal::Members { checked, .. }) = self.member_draft.as_deref_mut() {
            checked.insert(id.clone());
        }
        self.metadata.insert(id, info);
        true
    }
    pub(super) fn new_area(&mut self, name: String) -> bool {
        let id = (1..=128)
            .map(|i| format!("area-{i}"))
            .find(|id| !self.store.areas.iter().any(|a| a.id == *id))
            .unwrap_or_default();
        self.store.areas.push(ContribArea {
            id: id.clone(),
            name,
            package_ids: Vec::new(),
            unstaged_package_ids: Vec::new(),
        });
        self.store.sanitize();
        self.focus(&id, None)
    }
    pub(super) fn toggle_fold(&mut self) {
        let id = self.selected_area_id().to_owned();
        if !self.folded.remove(&id) {
            self.folded.insert(id);
        } else if self.accordion {
            self.folded = self
                .store
                .areas
                .iter()
                .filter(|a| a.id != id)
                .map(|a| a.id.clone())
                .collect();
        }
    }
    pub(super) fn stage_all(&mut self, staged: bool) {
        let area = self.selected_area_id().to_owned();
        let ids = self
            .store
            .areas
            .get(self.area_selection)
            .map(|a| a.package_ids.clone())
            .unwrap_or_default();
        for id in ids {
            self.store.set_staged_in(&area, &id, staged);
        }
        self.persist();
    }
}
