#![deny(unsafe_code)]
use super::{
    contribution::RibbonTabSpec,
    ribbon_tabs::{submenu, tr},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::modal::{MenuItem, Modal, ModalBlock, ModalKind, ModalSpec},
    },
    workspace_tui::actions_catalog::{
        SCOPE_EDITOR_SHELL, SCOPE_MARKDOWN_EDITOR, SCOPE_SOURCE_EDITOR, WorkspaceActionBundle,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::collections::HashMap;
use vibe_actions::{ActionAddr, format_chord};

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub addr: ActionAddr,
    en: String,
    ru: String,
    shortcut: String,
}
impl Entry {
    pub fn label(&self, lang: UiLang) -> &str {
        tr(lang, &self.en, &self.ru)
    }
    pub fn description(&self, lang: UiLang) -> &str {
        match self.addr.name() {
            "bold" => tr(
                lang,
                "Bold: wrap selection in **text**",
                "Жирный: **текст** вокруг выделения",
            ),
            "italic" => tr(
                lang,
                "Italic: wrap selection in *text*",
                "Курсив: *текст* вокруг выделения",
            ),
            "margins.dialog" => tr(lang, "Custom margins…", "Настраиваемые поля…"),
            _ => self.label(lang),
        }
    }
    pub fn hint(&self, lang: UiLang, path: &str, mac: bool) -> String {
        let shortcut = self
            .shortcut
            .replace("+Left", "+←")
            .replace("+Right", "+→")
            .replace("+Up", "+↑")
            .replace("+Down", "+↓");
        if path.is_empty() {
            return shortcut;
        }
        let path = format!("{}: {path}", tr(lang, "path", "путь"));
        if shortcut.is_empty() {
            path
        } else if mac {
            format!("{path} · {shortcut}")
        } else {
            format!("{shortcut} · {path}")
        }
    }
}
#[derive(Clone, Debug)]
pub(super) struct Catalog {
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
}
impl Catalog {
    pub fn new(bundle: &WorkspaceActionBundle, prose: bool) -> Self {
        let defaults;
        let bundle = if bundle.order.is_empty() {
            defaults = WorkspaceActionBundle::build();
            &defaults
        } else {
            bundle
        };
        let editor = if prose {
            SCOPE_MARKDOWN_EDITOR.id
        } else {
            SCOPE_SOURCE_EDITOR.id
        };
        let mut entries = vec![];
        let mut index = HashMap::new();
        for addr in &bundle.order {
            let Some(action) = bundle.registry.get(addr) else {
                continue;
            };
            if ![editor, SCOPE_EDITOR_SHELL.id].contains(&action.scope().id) {
                continue;
            }
            index.insert(addr.to_string(), entries.len());
            entries.push(Entry {
                addr: addr.clone(),
                en: bundle.label_en_ru(addr, UiLang::En).0,
                ru: bundle.label_en_ru(addr, UiLang::Ru).0,
                shortcut: bundle
                    .keymap
                    .bindings_for(addr)
                    .first()
                    .map(|b| format_chord(&b.chord))
                    .unwrap_or_default(),
            });
        }
        Self { entries, index }
    }
    pub fn include_tabs(&mut self, tabs: &[RibbonTabSpec]) {
        for item in tabs
            .iter()
            .flat_map(|tab| tab.items())
            .flat_map(|c| std::iter::once(c.clone()).chain(submenu(c.action)))
        {
            if self.index.contains_key(item.action) {
                continue;
            }
            let Ok(addr) = ActionAddr::parse(item.action) else {
                continue;
            };
            let label = |lang| {
                super::ribbon_tabs::short_label(lang, addr.name())
                    .map_or_else(|| addr.name().to_owned(), str::to_owned)
            };
            let (en, ru) = (label(UiLang::En), label(UiLang::Ru));
            self.index.insert(item.action.into(), self.entries.len());
            self.entries.push(Entry {
                addr,
                en,
                ru,
                shortcut: String::new(),
            });
        }
    }
    pub fn sync(&mut self, map: &vibe_actions::Keymap) {
        for e in &mut self.entries {
            e.shortcut = map.primary_label(&e.addr).unwrap_or_default();
        }
    }
    pub fn get(&self, action: &str) -> Option<&Entry> {
        self.index.get(action).map(|&i| &self.entries[i])
    }
}
pub(crate) fn ribbon_paths(tabs: &[RibbonTabSpec], lang: UiLang) -> HashMap<String, String> {
    let mut paths = HashMap::new();
    for tab in tabs {
        let Some(key) = tab.keytip else { continue };
        for item in tab.items() {
            let path = format!("F9 {} {}", key.letter(lang), item.keytip.letter(lang));
            for child in submenu(item.action) {
                if child.action != item.action {
                    paths
                        .entry(child.action.to_owned())
                        .or_insert_with(|| format!("{path} {}", child.keytip.letter(lang)));
                }
            }
            paths.insert(item.action.to_owned(), path);
        }
    }
    paths
}
pub(crate) struct FileMenuModal;
impl FileMenuModal {
    pub(super) fn draw(view: &MenuView<'_>, idx: usize, buf: &mut Buffer) -> Vec<(usize, Rect)> {
        let file = &view.tabs[0];
        let rows = file
            .items()
            .map(|item| {
                let label = match item.keytip.physical {
                    'S' => tr(view.lang, "Save", "Сохранить"),
                    'I' => tr(view.lang, "Info", "Сведения"),
                    'W' => tr(view.lang, "Statistics", "Статистика"),
                    'A' => tr(view.lang, "Appearance…", "Оформление…"),
                    _ => view
                        .catalog
                        .get(item.action)
                        .map_or(item.action, |e| e.label(view.lang)),
                };
                (label.into(), item.keytip.letter(view.lang).to_string())
            })
            .collect::<Vec<_>>();
        view.draw(&file.label, &rows, idx, buf)
    }
}
pub(super) struct MenuView<'a> {
    pub area: Rect,
    pub theme: &'a Theme,
    pub lang: UiLang,

    pub tabs: &'a [RibbonTabSpec],
    pub catalog: &'a Catalog,
}
impl MenuView<'_> {
    fn mono(&self) -> bool {
        self.theme.tier() == crate::commands::tree::tui::theme::Tier::T0
    }
    fn draw(
        &self,

        title: &str,
        rows: &[(String, String)],
        idx: usize,
        buf: &mut Buffer,
    ) -> Vec<(usize, Rect)> {
        let mut rows = rows.to_vec();
        if self.mono() {
            for (label, key) in &mut rows {
                *label = super::glyphs::ascii_chrome(label);
                *key = super::glyphs::ascii_chrome(key);
            }
        }
        let items = rows
            .iter()
            .enumerate()
            .map(|(i, (label, key))| MenuItem {
                label,
                key,
                group: None,
                danger: false,
                active: i == idx,
            })
            .collect();
        let spec = ModalSpec {
            kind: ModalKind::Menu,
            title,
            blocks: vec![ModalBlock::MenuItems(items)],
            buttons: vec![],
            focused_button: 0,
            max_width: 96,
            max_height: 26,
            hint_entries: vec![],
        };
        let body = Modal::measure(self.area, &spec, self.theme).body;
        let height = body.height;
        Modal::paint_scrolled(
            self.area,
            &spec,
            (idx + 1).saturating_sub(height.into()),
            self.theme,
            buf,
        )
        .items
    }
}
