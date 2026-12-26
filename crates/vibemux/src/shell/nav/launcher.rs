#![deny(unsafe_code)]
//! Launch is a provider for Search Everywhere, not a second modal.
use super::search::{Hit, Intent, Paint, shadow, width};
use crate::services::launcher::{Entry, LauncherService, Target};
use ratatui_core::layout::Rect;
use std::{collections::HashMap, sync::Arc};
use vibe_tui_kit::UiLang;
use vibe_tui_kit::{
    UiTier,
    theme::{mix_color, palette::*},
};

mod first_run;
mod gallery;
pub use super::launch_action::LaunchAction;
use gallery::Section::*;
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
    pub hidden_graphical: usize,
    pub path_commands: Option<String>,
    pub providers: HashMap<String, String>,
    pub usage: HashMap<String, String>,
    pub desktop: usize,
    pub(crate) folder: String,
    pub recent_labels: HashMap<String, String>,
    pub updates: HashMap<String, String>,
    pub recent_commands: HashMap<String, String>,
    pub accelerators: HashMap<String, char>,
    pub alternate_versions: HashMap<String, String>,
    pub(crate) overrides: std::collections::BTreeMap<String, String>,
    show_all: bool,
    pub(crate) picking: bool,
}

impl Launcher {
    /// Request discovery once; the first paint uses the last published rows.
    pub fn open(service: &mut LauncherService) -> Self {
        service.open_launch_gallery();
        let mut launcher = Self::default();
        launcher.sync(service);
        launcher
    }
    pub(crate) fn sync(&mut self, service: &LauncherService) {
        self.show_all = service.show_all;
        self.hidden_graphical = service.hidden_graphical_count();
        self.entries = service.all();
        self.details.clear();
        let mut paths = 0;
        for row in self.entries.iter() {
            if let Target::System(s) = &row.target {
                paths += usize::from(row.path_command());
                self.details.insert(
                    row.key.clone(),
                    Details {
                        description: s
                            .description
                            .clone()
                            .unwrap_or_else(|| s.executable.display().to_string()),
                        ..Default::default()
                    },
                );
            }
        }
        self.path_commands = Some(paths.to_string());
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
        self.sync(service);
        true
    }

    /// Keep the service filter in sync when using live snapshots. A shell
    /// may also provide a complete immutable catalog for offline use.
    pub fn toggle(&mut self, service: Option<&mut LauncherService>) {
        self.show_all = !self.show_all;
        if let Some(service) = service {
            service.toggle_show_all();
            self.hidden_graphical = service.hidden_graphical_count();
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
        for entry in self.entries.iter().filter(|e| {
            (!self.picking || !e.favorite)
                && (self.show_all
                    || self
                        .overrides
                        .get(&e.key)
                        .map_or(e.terminal, |k| k != "gui")
                    || e.favorite
                    || e.last_started.is_some()
                    || (e.path_command() && !needle.is_empty()))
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
                match k.as_str() {
                    "gui" => "GUI",
                    "tui" => "TUI",
                    _ => "command",
                }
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
                    || (!local && (entry.last_started.is_some() || source.ends_with("PATH"))))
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

    pub(super) fn filter(&self, l: UiLang) -> &'static str {
        if self.show_all {
            l.tr(" All apps ▾ ", " Все приложения ▾ ")
        } else {
            l.tr(" Terminal ▾ ", " Терминальные ▾ ")
        }
    }

    pub(super) fn footer_row(&self, hits: &[Hit], l: UiLang) -> u16 {
        gallery::sections(l, hits).0
    }
    pub(super) fn gallery(&self, p: &mut Paint, hits: &[Hit], selected: usize) {
        let l = p.l;
        let (footer, sections) = gallery::sections(l, hits);
        if !matches!(sections.first(), Some((Favorites | Recent, _, _))) {
            return gallery::first_run(self, p, hits, selected);
        }
        for (kind, group, y) in sections {
            let rows: Vec<_> = hits
                .iter()
                .enumerate()
                .filter(|(_, r)| r.group == group)
                .collect();

            let x = p.text(3, y, &group.to_uppercase(), FAINT, CARD, true);
            if matches!(kind, Installed | System) {
                let mut summary = format!("· {}", rows.len());
                if kind == Installed {
                    let n=rows.iter().filter(|(_,r)|matches!(&r.intent, Intent::Launch(k,_) if self.updates.contains_key(k))).count();
                    if n > 0 {
                        let noun = match (n % 100, n % 10) {
                            (11..=14, _) => l.tr("updates", "обновлений"),
                            (_, 1) => l.tr("update", "обновление"),
                            (_, 2..=4) => l.tr("updates", "обновления"),
                            _ => l.tr("updates", "обновлений"),
                        };
                        summary.push_str(&format!(" · {n} {noun}"));
                    }
                }
                p.text(x + 2, y, &summary, DIM, CARD, false);
            }
            let cols = gallery::columns(p.w);
            let pos = rows
                .iter()
                .position(|(idx, _)| *idx == selected)
                .unwrap_or_default();
            if kind == System {
                if let Some(paths) = &self.path_commands {
                    let summary = gallery::summary(l, rows.len(), paths);
                    p.text(x + 2, y, &summary, DIM, CARD, false);
                }
                let mut x = 3;
                let size = |r: &Hit| width(&r.label).min(24) + 3;
                let mut start = pos;
                let mut used = rows.get(pos).map_or(0, |(_, r)| size(r));
                while start > 0 && used + size(rows[start - 1].1) < p.w - 4 {
                    start -= 1;
                    used += size(rows[start].1);
                }
                for &(idx, r) in &rows[start..] {
                    if x + size(r) > p.w {
                        break;
                    }
                    let bg = if idx == selected { SEL } else { CARD2 };
                    x = p.clip(
                        x,
                        y + 1,
                        &format!(" {} ", r.label),
                        size(r) - 1,
                        TXT,
                        bg,
                        idx == selected,
                    ) + 1;
                }
                continue;
            }
            let cols = if kind == Recent {
                4
            } else if kind == Installed && rows.len() > cols {
                cols - 1
            } else {
                cols
            };
            let start = pos / cols * cols;
            if kind == Installed && rows.len() > start + cols {
                let x = 3 + cols as u16 * 13;
                p.panel(
                    Rect::new(x, y + 1, 12, 5),
                    mix_color(CARD2, FAINT, 0.6),
                    CARD2,
                );
                p.text(x + 4, y + 2, " … ", BG, FAINT, true);
                let more = format!("{} {}", l.tr("more", "ещё"), rows.len() - start - cols);
                p.clip(
                    x + 1 + 10u16.saturating_sub(width(&more)) / 2,
                    y + 3,
                    &more,
                    10,
                    TXT,
                    CARD2,
                    false,
                );
            }
            let mut used_keys = Vec::new();
            for (i, &(idx, r)) in rows.iter().skip(start).take(cols).enumerate() {
                let sel = idx == selected;
                let i = i as u16;
                if kind == Recent {
                    let x = 3 + i % 2 * ((p.w - 4) / 2);
                    let y = y + 1 + i / 2;
                    let bg = if sel { SEL } else { CARD };
                    p.text(
                        x,
                        y,
                        if r.local { "◆" } else { "▸" },
                        if r.local { ACC } else { DIM },
                        bg,
                        false,
                    );
                    p.clip(x + 2, y, &r.label, 25, TXT, bg, sel);
                    let time = &r.badge;
                    let tx = x + (p.w - 4) / 2 - 3 - width(time).min(21);
                    p.text(tx, y, time, DIM, bg, false);
                    continue;
                }
                let tile = gallery::tile_rect(i, y);
                let x = tile.x;
                let bg = if sel { SEL } else { CARD2 };
                let edge = if sel {
                    ACC
                } else {
                    mix_color(CARD2, FAINT, 0.6)
                };
                p.panel(tile, edge, bg);
                if r.intent == Intent::AddFavorite {
                    p.text(x + 4, y + 2, " + ", BG, if sel { ACC } else { FAINT }, true);
                    p.text(
                        x + 1 + (10 - width(&r.label)) / 2,
                        y + 3,
                        &r.label,
                        TXT,
                        bg,
                        sel,
                    );
                    continue;
                }
                let colors = if kind == Favorites {
                    [GREEN, ORANGE, BLUE, TEAL, AMBER, BLUE, PINK, RED]
                } else {
                    [GREEN, ORANGE, AMBER, BLUE, PINK, TEAL, RED, FAINT]
                };
                let glyph = self.glyph(r, &used_keys);
                used_keys.push(glyph);
                p.text(
                    x + 4,
                    y + 2,
                    &format!(" {glyph} "),
                    BG,
                    colors[i as usize],
                    true,
                );
                let sub = if r.kind == "GUI" {
                    "GUI"
                } else if kind == Favorites && r.local {
                    "◆ vibe"
                } else if kind == Favorites {
                    if r.badge == "system" {
                        l.tr("system", "система")
                    } else {
                        &r.badge
                    }
                } else {
                    r.badge.strip_prefix("vibe ").unwrap_or(r.kind)
                };
                for (line, s, col, bold) in [
                    (y + 3, r.label.as_str(), TXT, sel),
                    (
                        y + 4,
                        sub,
                        if kind == Favorites && r.local {
                            ACC
                        } else if sub == "tui" {
                            TEAL
                        } else if sub.ends_with('↑') {
                            AMBER
                        } else {
                            DIM
                        },
                        false,
                    ),
                ] {
                    p.clip(
                        x + 1 + 10u16.saturating_sub(width(s)) / 2,
                        line,
                        s,
                        10,
                        col,
                        bg,
                        bold,
                    );
                }
            }
        }
        let counted;
        let msg = if self.show_all {
            l.tr("All applications · ", "Все приложения · ")
        } else if self.hidden_graphical > 0 {
            counted = format!(
                "{} ({}) · ",
                l.tr(
                    "Graphical applications hidden",
                    "Графические приложения скрыты"
                ),
                self.hidden_graphical
            );
            &counted
        } else {
            ""
        };
        let y = footer;
        let x = p.text(3, y, msg, FAINT, CARD, false);
        p.text(x, y, self.toggle_label(l), TEAL, CARD, false);
    }
    pub(super) fn preview(&self, p: &mut Paint, x: u16, r: &Hit) {
        let l = p.l;
        let glyph = self.glyph(r, &[]);
        p.text(x, 7, &format!(" {glyph} "), BG, ORANGE, true);
        let end = p.clip(x + 4, 7, &r.label, 16, TXT, CARD, true);
        let chip = if r.kind == "tui" { "TUI" } else { r.kind };
        let end = p.text(
            end + 1,
            7,
            &format!(" {chip} "),
            BG,
            if r.kind == "tui" { TEAL } else { DIM },
            true,
        );
        p.text(
            end + 1,
            7,
            if r.local {
                l.tr(" ◆ via vibe ", " ◆ через vibe ")
            } else {
                " system "
            },
            ACC,
            SEL,
            true,
        );
        for (y, line) in (9..p.h - 2).zip(r.preview.lines()) {
            p.text(x, y, line, DIM, CARD, false);
        }
        let Intent::Launch(key, _) = &r.intent else {
            return;
        };
        let slot = format!("{} · {}", r.label, l.tr("default", "по умолчанию"));
        if let Some(v) = self.updates.get(key) {
            p.text(
                x + 11,
                13,
                &format!("{} {v}", l.tr("available", "есть")),
                AMBER,
                CARD,
                false,
            );
        }
        let rows = [
            (
                l.tr("Version", "Версия"),
                self.details
                    .get(key)
                    .and_then(|d| d.version.as_deref())
                    .unwrap_or(""),
            ),
            ("", ""),
            (
                l.tr("Slot", "Слот"),
                if r.local { slot.as_str() } else { "" },
            ),
            (l.tr("Command", "Команда"), &r.label),
            (
                l.tr("Launches", "Запусков"),
                self.usage.get(key).map_or("", String::as_str),
            ),
            (
                l.tr("Opens", "Откроется"),
                l.tr("in a new window here", "в новом окне на этом столе"),
            ),
        ];
        if p.h > 23
            && let Some(other) = self.alternate_versions.get(key)
        {
            p.text(
                x,
                19,
                l.tr("Also installed", "Также установлено"),
                FAINT,
                CARD,
                true,
            );
            p.text(x, 20, other, DIM, CARD, false);
        }
        for (y, (k, v)) in (12..p.h - 2).zip(rows) {
            if !v.is_empty() {
                p.text(x, y, k, FAINT, CARD, false);
                p.text(x + 11, y, v, TXT, CARD, false);
            }
        }
    }

    pub(super) fn actions(&self, p: &mut Paint, r: &Hit, selected: usize) {
        let l = p.l;
        if p.w < 16 || p.h < 12 {
            return;
        }
        let w = 44.min(p.w - 4);
        let h = 14.min(p.h - 2);
        let x = p.w - w - 2;
        let y = 11.min(p.h - h - 1);
        let rect = Rect::new(x, y, w, h);
        if p.tier == UiTier::T3 {
            shadow(p.b, rect);
        }
        p.panel(rect, ACC, CARD2);
        let title = format!(" {} · {} ", l.tr("Actions", "Действия"), r.label);
        p.clip(x + 2, y, &title, w - 4, ACC, CARD2, true);
        let keys = ["Enter", "S", "G", "F", ":", "P", "H", "O"];
        for (i, a) in LaunchAction::choices(r.pinned).iter().enumerate() {
            let offset = if h < 14 { 1 } else { 2 + u16::from(i >= 5) };
            let row = y + i as u16 + offset;
            if i == 5 && h >= 14 {
                let rule = "─".repeat(w as usize - 4);
                p.text(x + 2, row - 1, &rule, FAINT, CARD2, false);
            }
            let sel = i == selected;
            let bg = if sel { SEL } else { CARD2 };
            if sel {
                p.text(x + 1, row, &" ".repeat(w as usize - 2), TXT, bg, false);
            }
            p.clip(x + 3, row, a.label(l), w - 6 - width(keys[i]), TXT, bg, sel);
            let key = keys[i];
            let fg = if sel { ACC } else { DIM };
            p.text(x + w - 3 - width(key), row, key, fg, bg, true);
        }
        if h >= 14 {
            p.clip(
                x + 2,
                y + h - 2,
                l.tr(
                    "letters — select · Esc — back",
                    "буквы — сразу · Esc — назад",
                ),
                w - 4,
                FAINT,
                CARD2,
                false,
            );
        }
    }
}
