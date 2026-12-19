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
use ratatui_crossterm::crossterm::event::KeyCode;
use std::collections::HashMap;
use vibe_actions::{ActionAddr, format_chord};

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub addr: ActionAddr,
    en: String,
    ru: String,
    search: String,
    shortcut: String,
}
impl Entry {
    pub fn label(&self, lang: UiLang) -> &str {
        tr(lang, &self.en, &self.ru)
    }
    pub fn hint(&self, lang: UiLang, path: &str, mac: bool) -> String {
        let prefix = tr(lang, "path", "путь");
        let path = format!("{prefix}: {path}");
        if self.shortcut.is_empty() {
            path
        } else if mac {
            format!("{path} · {}", self.shortcut)
        } else {
            format!("{} · {path}", self.shortcut)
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
                search: format!(
                    "{} {}",
                    bundle.search_text_for(addr, &bundle.keymap),
                    addr.name()
                )
                .to_lowercase(),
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
    pub fn sync(&mut self, map: &vibe_actions::Keymap) {
        for e in &mut self.entries {
            e.shortcut = map.primary_label(&e.addr).unwrap_or_default();
        }
    }
    pub fn get(&self, action: &str) -> Option<&Entry> {
        self.index.get(action).map(|&i| &self.entries[i])
    }
}
#[derive(Default, Clone, Debug)]
pub(crate) struct AllCommandsModal {
    query: String,
    selected: usize,
    matching: Vec<usize>,
}
impl AllCommandsModal {
    pub(super) fn open(&mut self, catalog: &Catalog) {
        self.query.clear();
        self.filter(catalog);
    }
    fn filter(&mut self, catalog: &Catalog) {
        let query = self.query.to_lowercase();
        self.matching = catalog
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| query.split_whitespace().all(|word| e.search.contains(word)))
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
    }
    pub(super) fn entry<'a>(&self, catalog: &'a Catalog) -> Option<&'a Entry> {
        self.matching
            .get(self.selected)
            .map(|&i| &catalog.entries[i])
    }
    pub(super) fn key(&mut self, key: KeyCode, catalog: &Catalog) -> Option<ActionAddr> {
        match key {
            KeyCode::Char(c) => {
                self.query.push(c);
                self.filter(catalog)
            }
            KeyCode::Backspace => {
                self.query.pop();
                self.filter(catalog)
            }
            KeyCode::Down | KeyCode::Tab => {
                self.selected = (self.selected + 1) % self.matching.len().max(1)
            }
            KeyCode::Up | KeyCode::BackTab => {
                let n = self.matching.len().max(1);
                self.selected = (self.selected + n - 1) % n
            }
            KeyCode::Enter => return self.entry(catalog).map(|e| e.addr.clone()),
            _ => {}
        }
        None
    }
    pub(super) fn click(&mut self, i: usize, catalog: &Catalog) -> Option<ActionAddr> {
        self.selected = i;
        self.key(KeyCode::Enter, catalog)
    }
    pub(super) fn draw(&self, view: &MenuView<'_>, buf: &mut Buffer) -> Vec<(usize, Rect)> {
        let lang = view.lang;
        let mut paths = HashMap::new();
        for tab in view.tabs {
            let Some(key) = tab.keytip else { continue };
            for item in tab.items() {
                let path = format!("F9 {} {}", key.letter(lang), item.keytip.letter(lang));
                for child in submenu(item.action) {
                    paths.insert(
                        child.action,
                        format!("{path} {}", child.keytip.letter(lang)),
                    );
                }
                paths.entry(item.action).or_insert(path);
            }
        }
        let rows = self
            .matching
            .iter()
            .map(|&i| {
                let e = &view.catalog.entries[i];
                let uri = e.addr.to_string();
                let path = paths.get(uri.as_str()).map_or("F9 F9", String::as_str);
                let hint = e.hint(lang, path, view.mac);
                let hint = if e.shortcut.is_empty() {
                    format!("— · {hint}")
                } else {
                    hint
                };
                (e.label(lang).to_owned(), hint)
            })
            .collect::<Vec<_>>();
        let title = format!(
            "⋯ {}: {}",
            tr(lang, "All commands", "Все команды"),
            self.query
        );
        view.draw(&title, &rows, self.selected, buf)
    }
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
    pub mac: bool,
    pub tabs: &'a [RibbonTabSpec],
    pub catalog: &'a Catalog,
}
impl MenuView<'_> {
    fn draw(
        &self,
        title: &str,
        rows: &[(String, String)],
        idx: usize,
        buf: &mut Buffer,
    ) -> Vec<(usize, Rect)> {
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
        let height = Modal::measure(self.area, &spec, self.theme).body.height;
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
