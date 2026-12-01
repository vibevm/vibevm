//! Bounded repository browser preferences; never store sources or draft text.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) fn repo_key(alias: &str) -> String {
    format!("{:x}", Sha256::digest(format!("vibe-tui-repo:{alias}")))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SortColumn {
    #[default]
    Name,
    Version,
    Kind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SortDirection {
    #[default]
    Asc,
    Desc,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct RepositoriesStore {
    pub schema: u32,
    pub selected_repo_key: Option<String>,
    pub sort_column: SortColumn,
    pub sort_direction: SortDirection,
}

impl Default for RepositoriesStore {
    fn default() -> Self {
        Self {
            schema: 1,
            selected_repo_key: None,
            sort_column: SortColumn::Name,
            sort_direction: SortDirection::Asc,
        }
    }
}

impl RepositoriesStore {
    pub(crate) fn sanitize(&mut self) {
        if self.schema != 1 {
            *self = Self::default();
        }
        if self
            .selected_repo_key
            .as_ref()
            .is_some_and(|key| key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            self.selected_repo_key = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_selection_and_schema_are_discarded() {
        let mut store = RepositoriesStore {
            selected_repo_key: Some("https://t.me/+private".into()),
            ..Default::default()
        };
        store.sanitize();
        assert!(store.selected_repo_key.is_none());
        store.schema = 2;
        store.sort_direction = SortDirection::Desc;
        store.sanitize();
        assert_eq!(store.sort_direction, SortDirection::Asc);
        assert_eq!(repo_key("demo").len(), 64);
    }
}
