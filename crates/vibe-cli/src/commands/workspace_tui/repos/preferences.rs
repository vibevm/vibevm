#![deny(unsafe_code)]
//! Repository UI preferences and pure, deterministic package ordering.
use super::{ReposState, data::PackageRow};
use crate::commands::workspace_tui::tui_store::{
    TuiStoreLayout,
    repositories::{SortColumn, SortDirection, repo_key},
    safe_alias,
};
use std::cmp::Ordering;

pub(super) type PackageKey = (String, String, String, String);

impl ReposState {
    pub(in crate::commands::workspace_tui) fn restore_ui(&mut self, layout: &TuiStoreLayout) {
        self.ui_preferences = layout.read_toml(&layout.repos_file());
        self.ui_preferences.sanitize();
        if self.initial.is_none() {
            self.restore_ui_selection();
        }
    }

    pub(in crate::commands::workspace_tui) fn save_ui(
        &self,
        layout: &TuiStoreLayout,
    ) -> std::io::Result<()> {
        let mut store = self.ui_preferences.clone();
        // A filter is only a projection; an empty projection must not erase the last choice.
        if let Some(repo) = self.selected_repo() {
            store.selected_repo_key = safe_alias(&repo.name).then(|| repo_key(&repo.name));
        } else if let Some(alias) = &self.initial {
            store.selected_repo_key = safe_alias(alias).then(|| repo_key(alias));
        }
        store.sanitize();
        layout.write_toml(&layout.repos_file(), &store)
    }

    pub(super) fn restore_ui_selection(&mut self) {
        let Some(key) = &self.ui_preferences.selected_repo_key else {
            return;
        };
        if let Some(position) = self
            .visible_repos()
            .iter()
            .position(|&i| safe_alias(&self.repos[i].name) && repo_key(&self.repos[i].name) == *key)
        {
            self.repo_selection = position;
        }
    }

    pub(super) fn package_key(&self) -> Option<PackageKey> {
        self.visible_packages()
            .get(self.package_selection)
            .map(|p| package_key(p))
    }

    pub(super) fn restore_package_key(&mut self, key: Option<PackageKey>) {
        let rows = self.visible_packages();
        self.package_selection = key
            .and_then(|key| rows.iter().position(|p| package_key(p) == key))
            .unwrap_or_else(|| self.package_selection.min(rows.len().saturating_sub(1)));
    }

    pub(super) fn sort_packages(&self, rows: &mut [&PackageRow]) {
        rows.sort_by(|a, b| {
            let order = match self.ui_preferences.sort_column {
                SortColumn::Name => a.name.cmp(&b.name),
                SortColumn::Version => version_cmp(&a.version, &b.version),
                SortColumn::Kind => a.kind.cmp(&b.kind),
            }
            .then_with(|| {
                (&a.group, &a.name, &a.version, &a.kind, &a.repo)
                    .cmp(&(&b.group, &b.name, &b.version, &b.kind, &b.repo))
            });
            match self.ui_preferences.sort_direction {
                SortDirection::Asc => order,
                SortDirection::Desc => order.reverse(),
            }
        });
    }

    pub(super) fn set_sort(&mut self, column: SortColumn) {
        let selected = self.package_key();
        if self.ui_preferences.sort_column == column {
            self.ui_preferences.sort_direction = match self.ui_preferences.sort_direction {
                SortDirection::Asc => SortDirection::Desc,
                SortDirection::Desc => SortDirection::Asc,
            };
        } else {
            self.ui_preferences.sort_column = column;
            self.ui_preferences.sort_direction = SortDirection::Asc;
        }
        self.restore_package_key(selected);
    }

    pub(super) fn sort_label(&self, lang: crate::commands::tg_i18n::UiLang, mono: bool) -> String {
        let column = match self.ui_preferences.sort_column {
            SortColumn::Name => lang.tr("name", "имя"),
            SortColumn::Version => lang.tr("version", "версия"),
            SortColumn::Kind => lang.tr("kind", "тип"),
        };
        let direction = match self.ui_preferences.sort_direction {
            SortDirection::Asc => lang.tr("asc", if mono { "^" } else { "↑" }),
            SortDirection::Desc => lang.tr("desc", if mono { "v" } else { "↓" }),
        };
        let keys = [
            self.shortcut("name", "Alt+n"),
            self.shortcut("version", "Alt+v"),
            self.shortcut("kind", "Alt+k"),
        ];
        let label = if keys == ["Alt+n", "Alt+v", "Alt+k"] {
            "Alt+n/v/k".to_owned()
        } else {
            keys.join("/")
        };
        format!("{label} {}: {column} {direction}", lang.tr("sort", "сорт."))
    }
}

fn package_key(p: &PackageRow) -> PackageKey {
    (
        p.group.clone(),
        p.name.clone(),
        p.version.clone(),
        p.kind.clone(),
    )
}

fn version_cmp(a: &str, b: &str) -> Ordering {
    match (semver::Version::parse(a), semver::Version::parse(b)) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Packages, Pane};
    use super::*;
    use crate::commands::tg_i18n::UiLang;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn prefs_round_trip_restore_repo_without_draft_or_raw_alias() {
        let root = tempfile::tempdir().unwrap();
        let layout = TuiStoreLayout::from_settings_dir(root.path());
        let mut state = super::super::profile_nav_fixture(true);
        state.repo_selection = 1;
        state.filter = "DRAFT_SENTINEL".into();
        state.pane = Pane::Packages;
        state.set_sort(SortColumn::Version);
        state.set_sort(SortColumn::Version);
        state.save_ui(&layout).unwrap();
        let text = std::fs::read_to_string(layout.repos_file()).unwrap();
        assert!(!text.contains("two") && !text.contains("DRAFT_SENTINEL"));
        let mut restored = super::super::profile_nav_fixture(true);
        restored.restore_ui(&layout);
        assert_eq!(restored.selected_repo().unwrap().name, "two");
        assert_eq!(restored.ui_preferences.sort_column, SortColumn::Version);
        assert_eq!(restored.ui_preferences.sort_direction, SortDirection::Desc);
    }

    #[test]
    fn all_sort_keys_toggle_direction_preserve_identity_and_compare_versions() {
        let mut state = super::super::profile_nav_fixture(false);
        let Packages::Ready(rows) = state.packages.get_mut("one").unwrap() else {
            panic!()
        };
        let mut second = rows[0].clone();
        second.name = "aaa".into();
        second.version = "1.9.0".into();
        second.kind = "zzz".into();
        rows.push(second);
        state.pane = Pane::Packages;
        let selected = state.package_key();
        for (key, column) in [
            ('n', SortColumn::Name),
            ('v', SortColumn::Version),
            ('k', SortColumn::Kind),
        ] {
            state.handle(
                KeyEvent::new(KeyCode::Char(key), KeyModifiers::ALT),
                UiLang::En,
            );
            assert_eq!(state.ui_preferences.sort_column, column);
            assert_eq!(state.package_key(), selected);
            state.handle(
                KeyEvent::new(KeyCode::Char(key), KeyModifiers::ALT),
                UiLang::En,
            );
            assert_eq!(state.package_key(), selected);
        }
        assert_eq!(version_cmp("1.9.0", "1.10.0"), Ordering::Less);
        assert_eq!(version_cmp("invalid", "2.0.0"), Ordering::Greater);
    }

    #[test]
    fn refreshed_rows_keep_the_same_package_selected() {
        let mut state = super::super::profile_nav_fixture(false);
        state.pane = Pane::Packages;
        let selected = state.package_key().unwrap();
        let Packages::Ready(rows) = state.packages.remove("one").unwrap() else {
            panic!()
        };
        state.package_anchors.insert("one".into(), selected.clone());
        state.package_generations.insert("one".into(), 1);
        let mut rows = rows;
        let mut earlier = rows[0].clone();
        earlier.name = "aaa".into();
        rows.push(earlier);
        state
            .tx
            .send(super::super::LoadResult::Packages(
                "one".into(),
                1,
                Ok(rows),
            ))
            .unwrap();
        state.poll();
        assert_eq!(state.package_key(), Some(selected));
        assert_eq!(state.package_selection, 1);
    }

    #[test]
    fn absent_preferences_read_is_pure() {
        let root = tempfile::tempdir().unwrap();
        super::super::profile_nav_fixture(false)
            .restore_ui(&TuiStoreLayout::from_settings_dir(root.path()));
        assert!(!root.path().join("tui").exists());
    }
}
