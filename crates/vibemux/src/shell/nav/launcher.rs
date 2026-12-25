//! Launch is a provider for Search Everywhere, not a second modal.
use super::search::{Hit, Intent};
use crate::services::launcher::{Entry, LauncherService, Target};
use std::{collections::HashMap, sync::Arc};
use vibe_tui_kit::UiLang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchAction {
    NewWindow,
    NewDesktop,
    GridSlot,
    Floating,
    WithArguments,
    Favorite(bool),
    Hide,
    OpenFiles,
}

impl LaunchAction {
    pub fn choices(pinned: bool) -> [Self; 8] {
        use LaunchAction::*;
        [
            NewWindow,
            NewDesktop,
            GridSlot,
            Floating,
            WithArguments,
            Favorite(!pinned),
            Hide,
            OpenFiles,
        ]
    }

    pub fn label(self, l: UiLang) -> &'static str {
        use LaunchAction::*;
        match self {
            NewWindow => l.tr("Open in new window", "Открыть в новом окне"),
            NewDesktop => l.tr("Open on new desktop", "Открыть на новом столе"),
            GridSlot => l.tr("Open in grid slot", "Открыть в ячейке сетки"),
            Floating => l.tr("Open floating", "Открыть поверх окон"),
            WithArguments => l.tr("Open with arguments", "Открыть с аргументами"),
            Favorite(true) => l.tr("Pin to favorites", "В избранное"),
            Favorite(false) => l.tr("Unpin from favorites", "Убрать из избранного"),
            Hide => l.tr("Hide", "Скрыть"),
            OpenFiles => l.tr("Open folder", "Открыть папку"),
        }
    }
}

/// Optional catalog details not retained by the discovery service. Never
/// resolve these on the rendering thread.
#[derive(Default, Debug, Clone)]
pub struct Details {
    pub version: Option<String>,
    pub tui: bool,
    pub description: String,
}

#[derive(Default)]
pub struct Launcher {
    entries: Arc<[Entry]>,
    pub details: HashMap<String, Details>,
    show_all: bool,
}

impl Launcher {
    /// Request discovery once; the first paint uses the last published rows.
    pub fn open(service: &mut LauncherService) -> Self {
        Self::from_snapshot(service.open_launch_gallery())
    }

    pub fn from_snapshot(entries: Arc<[Entry]>) -> Self {
        Self {
            entries,
            ..Self::default()
        }
    }

    pub fn poll(&mut self, service: &mut LauncherService) -> bool {
        if !service.poll_refresh() {
            return false;
        }
        self.entries = service.rows();
        true
    }

    /// Keep the service filter in sync when using live snapshots. A shell
    /// may also provide a complete immutable catalog for offline use.
    pub fn toggle(&mut self, service: Option<&mut LauncherService>) {
        self.show_all = !self.show_all;
        if let Some(service) = service {
            service.toggle_show_all();
            self.entries = service.rows();
        }
    }

    pub(super) fn toggle_label(&self, l: UiLang) -> &'static str {
        if self.show_all {
            l.tr("terminal only", "только терминальные")
        } else {
            l.tr("show all", "показать все")
        }
    }

    pub(super) fn append(&self, hits: &mut Vec<Hit>, l: UiLang, needle: &str, gallery: bool) {
        let mut recent = Vec::new();
        let mut installed = Vec::new();
        let mut system = Vec::new();
        for entry in self.entries.iter().filter(|e| self.show_all || e.terminal) {
            let info = self.details.get(&entry.key);
            let description = info.map_or("", |d| d.description.as_str());
            if !needle.is_empty()
                && !entry.name.to_lowercase().contains(needle)
                && !description.to_lowercase().contains(needle)
            {
                continue;
            }
            let local = matches!(entry.target, Target::Installed);
            let source = if local { "vibe" } else { "system" };
            let kind = if !entry.terminal {
                "GUI"
            } else if info.is_some_and(|d| d.tui) {
                "TUI"
            } else {
                "CLI"
            };
            let version = info.and_then(|d| d.version.as_deref()).unwrap_or("");
            let label = format!("  {} {version}  [{kind}] [{source}]", entry.name);
            let group = if !gallery {
                l.tr("Launchers", "Программы")
            } else if local {
                l.tr("Installed with vibe", "Установлено с vibe")
            } else {
                l.tr("Found on system", "Найдено в системе")
            };
            let hit = Hit {
                group,
                label,
                preview: format!(
                    "  {}\n  {kind}  /  {source}  {version}\n\n  {description}\n\n  Tab  {}",
                    entry.name,
                    l.tr("Actions", "Действия")
                ),
                intent: Intent::Launch(entry.key.clone(), LaunchAction::NewWindow),
                pinned: entry.favorite,
            };
            if gallery && entry.favorite {
                hits.push(Hit {
                    group: l.tr("Favorites", "Избранное"),
                    ..hit.clone()
                });
            }
            if gallery && let Some(time) = &entry.last_started {
                recent.push((
                    time,
                    Hit {
                        group: l.tr("Recent", "Недавние"),
                        ..hit.clone()
                    },
                ));
            }
            if local {
                installed.push(hit);
            } else {
                system.push(hit);
            }
        }
        recent.sort_by(|a, b| b.0.cmp(a.0));
        hits.extend(recent.into_iter().take(5).map(|(_, hit)| hit));
        hits.extend(installed);
        hits.extend(system);
    }
}
