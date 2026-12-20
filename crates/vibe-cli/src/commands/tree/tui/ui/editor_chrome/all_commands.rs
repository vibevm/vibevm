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
                search: format!("{en} {ru} {addr}").to_lowercase(),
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
#[derive(Default, Clone, Debug)]
pub(crate) struct AllCommandsModal {
    query: String,
    selected: usize,
    matching: Vec<usize>,
    lang: Option<UiLang>,
    descriptions: Vec<[String; 2]>,
    hints: Vec<[String; 2]>,
}
impl AllCommandsModal {
    pub fn selected_status_hint(&self, lang: UiLang) -> String {
        self.matching
            .get(self.selected)
            .map(|&i| {
                let locale = usize::from(matches!(lang, UiLang::Ru));
                let description = &self.descriptions[i][locale];
                let hint = &self.hints[i][locale];
                if hint.is_empty() {
                    description.clone()
                } else {
                    format!("{description} · {hint}")
                }
            })
            .unwrap_or_default()
    }
    pub(super) fn open(&mut self, catalog: &Catalog, tabs: &[RibbonTabSpec], lang: UiLang) {
        self.lang = Some(lang);
        self.descriptions = catalog
            .entries
            .iter()
            .map(|e| [UiLang::En, UiLang::Ru].map(|l| e.description(l).to_owned()))
            .collect();
        self.hints = vec![Default::default(); catalog.entries.len()];
        for (locale, lang) in [UiLang::En, UiLang::Ru].into_iter().enumerate() {
            let mut paths = HashMap::new();
            for tab in tabs {
                let Some(key) = tab.keytip else { continue };
                for item in tab.items() {
                    let path = format!("F9 {} {}", key.letter(lang), item.keytip.letter(lang));
                    for child in submenu(item.action) {
                        if child.action == item.action {
                            continue;
                        }
                        paths.insert(
                            child.action,
                            format!("{path} {}", child.keytip.letter(lang)),
                        );
                    }
                    paths.entry(item.action).or_insert(path);
                }
            }
            for (i, e) in catalog.entries.iter().enumerate() {
                let path = paths
                    .get(e.addr.to_string().as_str())
                    .map_or("", String::as_str);
                self.hints[i][locale] = e.hint(lang, path, false);
            }
        }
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
        let lang = self.lang.unwrap_or(UiLang::En);
        self.matching.sort_by_cached_key(|&i| {
            let entry = &catalog.entries[i];
            let complete = !entry.shortcut.is_empty() && self.hints[i][0].contains("F9 ");
            (
                query.is_empty() && !complete,
                entry.label(lang).to_lowercase(),
            )
        });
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
        let rows = self
            .matching
            .iter()
            .map(|&i| {
                let e = &view.catalog.entries[i];
                let hint = self.hints[i][usize::from(matches!(lang, UiLang::Ru))].clone();
                let hint = if hint.is_empty() {
                    String::from("—")
                } else if e.shortcut.is_empty() {
                    format!("— · {hint}")
                } else if !hint.contains(" · ") {
                    format!("{hint} · —")
                } else {
                    hint
                };
                (e.label(lang).to_owned(), hint)
            })
            .collect::<Vec<_>>();
        let mono = view.mono();
        let title = format!(
            "{} {}",
            if mono { "..." } else { "⋯" },
            tr(lang, "All commands", "Все команды")
        );
        let search = format!(
            "{}{}: {}{}",
            if mono { "" } else { "⌕ " },
            tr(lang, "Find command", "Найти команду"),
            self.query,
            if mono { "|" } else { "▏" }
        );
        view.draw(&title, Some(&search), &rows, self.selected, buf)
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
        view.draw(&file.label, None, &rows, idx, buf)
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
        search: Option<&str>,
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
        let offset = usize::from(search.is_some());
        if let Some(input) = search {
            rows.insert(0, (input.to_owned(), String::new()));
        }
        let idx = idx + offset;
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
        let mut hits = Modal::paint_scrolled(
            self.area,
            &spec,
            (idx + 1).saturating_sub(height.into()),
            self.theme,
            buf,
        )
        .items;
        if let Some(search) = search
            && !body.is_empty()
        {
            let style = self.theme.editor_text_on(self.theme.ribbon_body());
            buf.set_stringn(
                body.x,
                body.y,
                " ".repeat(body.width.into()),
                body.width.into(),
                style,
            );
            buf.set_stringn(body.x, body.y, search, body.width.into(), style);
            hits.retain(|(i, r)| *i > 0 && r.y > body.y);
            for (i, _) in &mut hits {
                *i -= 1;
            }
        }
        hits
    }
}
