#![deny(unsafe_code)]
use super::{Hit, UiLang};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Favorites,
    Recent,
    Installed,
    System,
}

pub(super) fn add_tile(hits: &mut Vec<Hit>, l: UiLang) {
    hits.push(Hit {
        group: l.tr("Favorites", "Избранное"),
        label: l.tr("add", "добавить").into(),
        preview: String::new(),
        intent: super::Intent::AddFavorite,
        pinned: false,
        kind: "",
        badge: String::new(),
        local: false,
    });
}
pub(super) use super::first_run::draw as first_run;
pub(super) fn populate(
    hits: &mut Vec<Hit>,
    l: UiLang,
    gallery: bool,
    installed: Vec<Hit>,
    system: Vec<Hit>,
) {
    if gallery && hits.is_empty() {
        hits.push(Hit {
            group: l.tr("Start with", "Начните с"),
            label: l.tr("New terminal window", "Новое окно терминала").into(),
            preview: String::new(),
            intent: Intent::Command(crate::input::ShellAction::SplitVertical),
            pinned: false,
            kind: "shell",
            badge: String::new(),
            local: false,
        });
        hits.extend(system);
        hits.extend(installed);
        add_tile(hits, l);
    } else {
        hits.extend(installed);
        hits.extend(system);
    }
}
pub(super) fn sections(l: UiLang, hits: &[Hit]) -> (u16, Vec<(Section, &'static str, u16)>) {
    use Section::*;
    if hits.first().is_some_and(|h| h.kind == "shell") {
        return (28, vec![]);
    }
    let favorites = l.tr("Favorites", "Избранное");
    let recent = l.tr("Recent", "Недавние");
    let mut y = if hits
        .iter()
        .any(|r| r.group == favorites || r.group == recent)
    {
        7
    } else {
        10
    };
    let mut rows = Vec::new();
    for (kind, group, height) in [
        (Favorites, favorites, 7),
        (Recent, recent, 4),
        (
            Installed,
            l.tr("Installed with vibe", "Установлено через vibe"),
            7,
        ),
        (System, l.tr("Found on system", "В системе"), 3),
    ] {
        if hits.iter().any(|r| r.group == group) {
            rows.push((kind, group, y));
            y += height;
        }
    }
    (
        if hits.first().is_some_and(|r| r.kind == "shell") {
            if hits.len() == 1 { 29 } else { 28 }
        } else {
            y.min(28)
        },
        rows,
    )
}

pub(super) fn plural(
    n: usize,
    one: &'static str,
    few: &'static str,
    many: &'static str,
) -> &'static str {
    match (n % 100, n % 10) {
        (11..=14, _) => many,
        (_, 1) => one,
        (_, 2..=4) => few,
        _ => many,
    }
}

pub(super) fn summary(l: UiLang, apps: usize, paths: &str) -> String {
    let n = paths
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse::<usize>()
        .unwrap_or(0);
    let app = l.tr(
        if apps == 1 {
            "terminal app"
        } else {
            "terminal apps"
        },
        plural(
            apps,
            "терминальная программа",
            "терминальные программы",
            "терминальных программ",
        ),
    );
    let command = l.tr(
        if n == 1 {
            "PATH command — use search"
        } else {
            "PATH commands — use search"
        },
        plural(
            n,
            "команда в PATH — находится поиском",
            "команды в PATH — находятся поиском",
            "команд в PATH — находятся поиском",
        ),
    );
    format!("· {apps} {app} · {paths} {command}")
}

#[test]
fn summary_agrees_with_both_counts() {
    for (counts, app, command) in [
        (
            &[1, 21][..],
            "терминальная программа",
            "команда в PATH — находится поиском",
        ),
        (
            &[2, 3, 4, 22],
            "терминальные программы",
            "команды в PATH — находятся поиском",
        ),
        (
            &[0, 5, 11, 12, 14, 25, 2314],
            "терминальных программ",
            "команд в PATH — находятся поиском",
        ),
    ] {
        for &n in counts {
            let paths = if n == 2314 {
                "2 314".to_owned()
            } else {
                n.to_string()
            };
            assert_eq!(
                summary(UiLang::Ru, n, &paths),
                format!("· {n} {app} · {paths} {command}")
            );
        }
    }
    assert_eq!(
        summary(UiLang::Ru, 1, "2 321"),
        "· 1 терминальная программа · 2 321 команда в PATH — находится поиском"
    );
    assert_eq!(
        summary(UiLang::En, 1, "1"),
        "· 1 terminal app · 1 PATH command — use search"
    );
}

use super::Intent;
impl super::Launcher {
    pub(super) fn glyph(&self, r: &Hit, used: &[char]) -> char {
        let Intent::Launch(key, _) = &r.intent else {
            return '·';
        };
        self.accelerators
            .get(key)
            .copied()
            .into_iter()
            .chain(r.label.chars())
            .chain('a'..='z')
            .find(|c| !used.contains(c))
            .unwrap_or('·')
    }
}

use ratatui_core::layout::Rect;

pub(super) fn tile_rect(column: u16, row: u16) -> Rect {
    Rect::new(3 + column * 13, row + 1, 12, 5)
}

pub(super) fn columns(width: u16) -> usize {
    usize::from((width - 4) / 13)
}

impl super::Launcher {
    pub(in crate::shell::nav) fn add_rect(
        &self,
        hits: &[Hit],
        selected: usize,
        width: u16,
        l: UiLang,
    ) -> Option<Rect> {
        if hits.first().is_some_and(|h| h.kind == "shell") {
            return Some(Rect::new(57, 8, 12, 1));
        }
        let (_, group, y) = sections(l, hits)
            .1
            .into_iter()
            .find(|(kind, _, _)| *kind == Section::Favorites)?;
        let mut favorites = hits.iter().enumerate().filter(|(_, r)| r.group == group);
        let pos = favorites
            .clone()
            .position(|(idx, _)| idx == selected)
            .unwrap_or_default();
        let cols = columns(width);
        let column = favorites
            .by_ref()
            .skip(pos / cols * cols)
            .take(cols)
            .position(|(_, r)| r.intent == super::Intent::AddFavorite)?;
        Some(tile_rect(column as u16, y))
    }
}
