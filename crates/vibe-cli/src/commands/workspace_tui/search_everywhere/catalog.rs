#![deny(unsafe_code)]
use super::{Action, Item, Target, match_item};
use vibe_actions::{ActionAddr, format_chord, normalize_key_query};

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
    key: Option<String>,
}
impl Query {
    pub(super) fn new(q: &str) -> Self {
        Self {
            text: q.trim().to_lowercase(),
            key: normalize_key_query(q).map(|k| format_chord(&k)),
        }
    }
    pub(super) fn matches(&self, item: &Item) -> Option<(i64, Vec<(usize, usize)>)> {
        let entry = item.catalog();
        let group = entry.map_or(1, |e| e.group) as i64;
        let exact_key = entry
            .zip(self.key.as_ref())
            .is_some_and(|(e, k)| e.bindings.contains(k));
        // The first two aliases are the authored English and Russian names.
        let names = std::iter::once(&item.title).chain(item.aliases.iter().take(2));
        let exact_name = names.clone().any(|name| name.to_lowercase() == self.text);
        if exact_key || exact_name {
            return Some((i64::MAX - group, vec![]));
        }
        // A standalone verb also finds qualified titles such as “Удалить файлы”.
        if self.key.is_none()
            && names.clone().any(|name| {
                name.to_lowercase()
                    .strip_prefix(&self.text)
                    .is_some_and(|s| s.starts_with(' '))
            })
        {
            return Some((i64::MAX - 3 - group, vec![]));
        }
        let query = self.key.as_deref().unwrap_or(&self.text);
        let tokens: Vec<_> = query.split_whitespace().collect();
        let (score, ranges) = match_item(item, &tokens)?;
        Some((score - group, ranges))
    }
}
