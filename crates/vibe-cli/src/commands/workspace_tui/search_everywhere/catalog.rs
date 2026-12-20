#![deny(unsafe_code)]
use super::{Action, Item, Target, match_item};
use vibe_actions::{ActionAddr, Key, KeyCode, normalize_key_query, parse_chord};

// Only the stable address belongs in recents. Resolve presentation on each open.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct CatalogAction {
    pub addr: ActionAddr,
    #[serde(skip)]
    pub group: usize,
    #[serde(skip)]
    pub disabled: bool,
    #[serde(skip)]
    pub note: String,
    #[serde(skip)]
    pub bindings: Vec<String>,
    #[serde(skip)]
    pub editor: Option<EditorCommand>,
}
#[derive(Debug, Clone)]
pub(crate) struct EditorCommand {
    pub shortcut: String,
    pub ribbon_path: String,
}
impl EditorCommand {
    pub fn label(&self, mono: bool, width: usize) -> String {
        use unicode_width::UnicodeWidthStr;
        let shortcut = if mono {
            self.shortcut
                .replace('←', "Left")
                .replace('→', "Right")
                .replace('↑', "Up")
                .replace('↓', "Down")
        } else {
            self.shortcut.clone()
        };
        if shortcut.is_empty() {
            return self.ribbon_path.clone();
        }
        if self.ribbon_path.is_empty() || shortcut.width() + 3 + self.ribbon_path.width() > width {
            return shortcut;
        }
        format!(
            "{} {} {}",
            shortcut,
            if mono { "|" } else { "·" },
            self.ribbon_path
        )
    }
}
impl PartialEq for CatalogAction {
    fn eq(&self, other: &Self) -> bool {
        self.addr == other.addr
    }
}
impl Eq for CatalogAction {}
impl Item {
    pub(crate) fn catalog(&self) -> Option<&CatalogAction> {
        match &self.target {
            Target::Action(Action::Catalog(e)) => Some(e),
            _ => None,
        }
    }
}
pub(super) struct Query {
    text: String,
    key: Option<Vec<Key>>,
}
impl Query {
    pub(super) fn new(q: &str) -> Self {
        Self {
            text: q.trim().to_lowercase(),
            key: normalize_key_query(q),
        }
    }
    pub(super) fn matches(&self, item: &Item) -> Option<(i64, Vec<(usize, usize)>)> {
        let entry = item.catalog();
        let group = entry.map_or(1, |e| e.group) as i64;
        if let Some(keys) = &self.key {
            let mut superset = false;
            for binding in &entry?.bindings {
                let Ok(bound) = parse_chord(binding) else {
                    continue;
                };
                if bound == *keys {
                    return Some((i64::MAX - group, vec![]));
                }
                superset |= bound.len() == keys.len()
                    && bound.iter().zip(keys).all(|(b, q)| {
                        // Shift changes the stored case of modified ASCII letters.
                        b == q
                            || (b.mods != q.mods
                                && b.mods.contains(q.mods)
                                && match (b.code, q.code) {
                                    (KeyCode::Char(x), KeyCode::Char(y)) => {
                                        x.eq_ignore_ascii_case(&y)
                                    }
                                    (x, y) => x == y,
                                })
                    });
            }
            return superset.then(|| (i64::MAX / 2 - group, vec![]));
        }
        // The first two aliases are the authored English and Russian names.
        let names = std::iter::once(&item.title).chain(item.aliases.iter().take(2));
        let exact_name = names.clone().any(|name| name.to_lowercase() == self.text);
        if exact_name {
            return Some((i64::MAX - group, vec![]));
        }
        // A standalone verb also finds qualified titles such as “Удалить файлы”.
        if names.clone().any(|name| {
            name.to_lowercase()
                .strip_prefix(&self.text)
                .is_some_and(|s| s.starts_with(' '))
        }) {
            return Some((i64::MAX - 3 - group, vec![]));
        }
        let tokens: Vec<_> = self.text.split_whitespace().collect();
        let (score, ranges) = match_item(item, &tokens)?;
        Some((score - group, ranges))
    }
}
