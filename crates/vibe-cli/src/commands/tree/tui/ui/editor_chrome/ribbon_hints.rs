#![deny(unsafe_code)]
use super::*;
impl RibbonState {
    pub(super) fn apply_availability(&mut self) {
        for tab in &mut self.tabs {
            let key = tab.physical();
            for c in tab.groups.iter_mut().flat_map(|g| &mut g.commands) {
                let name = c.action.rsplit('/').next().unwrap_or_default();
                let reason = match (key, name) {
                    (
                        Some('H'),
                        "bold" | "italic" | "strike" | "underline" | "spoiler" | "code"
                        | "clear.formatting" | "styles.gallery",
                    ) if self.toggles.in_code_injection => tr(
                        self.lang,
                        "Code rules apply inside code block",
                        "Внутри блока кода действуют правила кода",
                    ),
                    (Some('L'), "width.focus" | "layout.symmetric" | "margins.menu")
                        if self.toggles.size_locked =>
                    {
                        tr(
                            self.lang,
                            "Sheet size is locked — Ctrl+L or Layout → Lock",
                            "Размеры листа закреплены — Ctrl+L или Макет → Замок",
                        )
                    }
                    _ => continue,
                };
                c.disabled_reason = Some(reason.into());
            }
        }
        if let Dropdown { item_idx, .. } | StyleGallery { idx: item_idx } = self.focus {
            let item_idx = if matches!(self.focus, StyleGallery { .. }) {
                self.gallery()
            } else {
                item_idx
            };
            if self
                .tab()
                .items()
                .nth(item_idx)
                .is_some_and(|c| c.disabled_reason.is_some())
            {
                self.focus = TabBody { item_idx };
            }
        }
    }
    pub fn status_hint(&self, lang: UiLang, macos_option_no: bool, mono: bool) -> Option<String> {
        let tab = if matches!(self.focus, FileMenu { .. }) {
            &self.tabs[0]
        } else {
            self.tab()
        };
        let sep = if mono { "|" } else { "·" };
        let mut path = format!("F9 {}", tab.keytip?.letter(lang));
        let children = self.children();
        let item = match self.focus {
            Inactive => return None,
            TabStrip => {
                return Some(format!(
                    "{} {} {}: {path} {} Enter: {} {} Esc: {}",
                    tab.label,
                    sep,
                    tr(lang, "path", "путь"),
                    sep,
                    tr(lang, "open", "открыть"),
                    sep,
                    tr(lang, "editor", "в текст")
                ));
            }
            AllCommands => {
                let text = self.all.selected_status_hint(lang);
                return Some(if mono {
                    super::super::glyphs::ascii_chrome(&text)
                } else {
                    text
                });
            }
            FileMenu { idx } | TabBody { item_idx: idx } => tab.items().nth(idx)?,
            Dropdown {
                item_idx: COLLAPSE, ..
            } => return Some(tr(lang, "Ribbon mode", "Режим ленты").into()),
            Dropdown { item_idx, sub_idx } => {
                path.push_str(&format!(
                    " {}",
                    tab.items().nth(item_idx)?.keytip.letter(lang)
                ));
                children.get(sub_idx)?
            }
            StyleGallery { idx } => {
                path.push_str(&format!(
                    " {}",
                    tab.items().nth(self.gallery())?.keytip.letter(lang)
                ));
                children.get(idx)?
            }
        };
        if item.disabled_reason.is_some() {
            return item.disabled_reason.clone();
        }
        let entry = self.catalog.get(item.action)?;
        path.push_str(&format!(" {}", item.keytip.letter(lang)));
        let label = entry.description(lang);
        let mut text = format!("{label} · {}", entry.hint(lang, &path, macos_option_no));
        if entry.addr.name() == "toggle.lock" {
            let (label, action) = if self.toggles.size_locked {
                (
                    tr(lang, "Sheet size locked", "Замок размеров закрыт"),
                    tr(lang, "unlock", "открыть"),
                )
            } else {
                (
                    tr(lang, "Sheet size unlocked", "Замок размеров открыт"),
                    tr(lang, "lock", "закрыть"),
                )
            };
            text = format!(
                "{label} · {} · Enter: {action} · Esc: {}",
                entry.hint(lang, &path, macos_option_no),
                tr(lang, "back", "назад")
            );
        }
        Some(if mono {
            super::super::glyphs::ascii_chrome(&text)
        } else {
            text
        })
    }
}
