#![deny(unsafe_code)]
use super::*;
impl Launcher {
    pub(in crate::shell::nav) fn append(
        &self,
        hits: &mut Vec<Hit>,
        l: UiLang,
        needle: &str,
        gallery: bool,
    ) {
        let mut recent = Vec::new();
        let mut installed = Vec::new();
        let mut system = Vec::new();
        for entry in self.entries.iter().filter(|e| {
            (!self.picking || !e.favorite)
                && (self.show_all
                    || self
                        .overrides
                        .get(&e.key)
                        .map_or(e.terminal, |k| !k.eq_ignore_ascii_case("gui"))
                    || e.favorite
                    || e.last_started.is_some()
                    || (e.path_command()
                        && !needle.is_empty()
                        && !self.overrides.contains_key(&e.key)))
        }) {
            let info = self.details.get(&entry.key);
            let description = info.map_or("", |d| d.description.as_str());
            if !needle.is_empty()
                && !entry.name.to_lowercase().contains(needle)
                && !description.to_lowercase().contains(needle)
            {
                continue;
            }
            let local = !matches!(entry.target, Target::System(_))
                && !self.providers.contains_key(&entry.key);
            let source = if local {
                "vibe"
            } else if entry.path_command() {
                l.tr("system · PATH", "система · PATH")
            } else {
                self.providers
                    .get(&entry.key)
                    .map_or("system", String::as_str)
            };
            let kind = if let Some(k) = self.overrides.get(&entry.key) {
                override_label(l, k)
            } else if !entry.terminal && !entry.path_command() {
                "GUI"
            } else if entry.is_tui() || info.is_some_and(|d| d.tui) {
                "tui"
            } else {
                l.tr("command", "команда")
            };
            let version = info.and_then(|d| d.version.as_deref()).unwrap_or("");
            let version = if gallery {
                version.to_owned()
            } else {
                version.split('.').take(2).collect::<Vec<_>>().join(".")
            };
            let label = entry.name.clone();
            let group = if !gallery {
                l.tr("Launch", "Запуск")
            } else if local {
                l.tr("Installed with vibe", "Установлено через vibe")
            } else {
                l.tr("Found on system", "В системе")
            };
            let hit = Hit {
                group,
                label,
                kind,
                local,
                badge: format!("{source} {version}").trim_end().into(),
                preview: description.into(),
                intent: Intent::Launch(
                    entry.key.clone(),
                    if self.picking {
                        LaunchAction::Favorite(true)
                    } else {
                        LaunchAction::NewWindow
                    },
                ),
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
                        label: self
                            .recent_commands
                            .get(&entry.key)
                            .unwrap_or(&entry.name)
                            .clone(),
                        badge: self
                            .recent_labels
                            .get(&entry.key)
                            .cloned()
                            .unwrap_or_else(|| {
                                crate::services::launcher::recent_label(
                                    time,
                                    self.desktop.max(1),
                                    l,
                                )
                            }),
                        ..hit.clone()
                    },
                ));
            }
            if gallery
                && (entry.favorite
                    || (!local
                        && (entry.last_started.is_some()
                            || (source.ends_with("PATH") && !kind.eq_ignore_ascii_case("tui")))))
            {
                continue;
            }
            if local {
                installed.push(hit);
            } else {
                system.push(hit);
            }
        }
        if gallery && (!hits.is_empty() || !recent.is_empty()) {
            gallery::add_tile(hits, l);
        }
        recent.sort_by(|a, b| b.0.cmp(a.0));
        hits.extend(recent.into_iter().map(|(_, hit)| hit));
        gallery::populate(hits, l, gallery, installed, system);
    }
}

fn override_label(l: UiLang, k: &str) -> &'static str {
    if k.eq_ignore_ascii_case("gui") {
        "GUI"
    } else if k.eq_ignore_ascii_case("tui") {
        "TUI"
    } else {
        l.tr("command", "команда")
    }
}
#[test]
fn localized_overrides() {
    assert_eq!(override_label(UiLang::Ru, "command"), "команда");
    assert_eq!(override_label(UiLang::Ru, "COMMAND"), "команда");
    assert_eq!(
        override_label(UiLang::Ru, "TUI"),
        override_label(UiLang::Ru, "tui")
    );
    assert_eq!(override_label(UiLang::En, "Gui"), "GUI");
}
