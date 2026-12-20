#![deny(unsafe_code)]
use super::super::hunk_key::{Layer, SelectionKey};
use super::*;
use std::collections::HashSet;

pub fn default_display_name(russian: bool) -> &'static str {
    if russian {
        "Изменения"
    } else {
        "Changes"
    }
}
pub fn is_reserved_default_name(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "default" | "changes" | "изменения"
    )
}
pub fn resolve_list_id<'a>(place: &'a PlaceChangelists, name: &str) -> Option<&'a str> {
    resolve_list_checked(place, name).ok().flatten()
}

pub(crate) fn resolve_list_checked<'a>(
    place: &'a PlaceChangelists,
    name: &str,
) -> WtResult<Option<&'a str>> {
    let name = name.trim();
    let lower = name.to_lowercase();
    let mut ids = place
        .lists
        .iter()
        .filter(|l| {
            l.id == name
                || l.name.trim().to_lowercase() == lower
                || (l.id == DEFAULT_CHANGELIST_ID && is_reserved_default_name(name))
        })
        .map(|l| l.id.as_str());
    let first = ids.next();
    if let (Some(a), Some(b)) = (first, ids.next()) {
        return Err(invalid(format!(
            "ambiguous changelist {name:?}: IDs {a:?} and {b:?}; use an unambiguous ID"
        )));
    }
    Ok(first)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Changelist {
    pub id: String,
    pub name: String,
    pub comment: String,
    pub color_slot: Option<u8>,
    #[serde(rename = "files")]
    pub paths: Vec<String>,
    pub hunks: Vec<HunkKey>,
}
impl Changelist {
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
    pub fn files(&self) -> &[String] {
        &self.paths
    }
    pub fn display_name(&self, russian: bool) -> &str {
        if self.id == DEFAULT_CHANGELIST_ID {
            default_display_name(russian)
        } else {
            &self.name
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub key: HunkKey,
    pub variants: Vec<Layer>,
    pub mode: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub included: Vec<SelectionKey>,
    pub excluded: Vec<SelectionKey>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceChangelists {
    pub revision: u64,
    pub base_head: Option<String>,
    pub active_id: String,
    pub lists: Vec<Changelist>,
    pub anchors: Vec<Anchor>,
    pub selection: Selection,
    pub ignored_conflicts: Vec<String>,
    pub notices: Vec<String>,
}
impl Default for PlaceChangelists {
    fn default() -> Self {
        Self {
            revision: 0,
            base_head: None,
            active_id: DEFAULT_CHANGELIST_ID.into(),
            lists: vec![Changelist {
                id: DEFAULT_CHANGELIST_ID.into(),
                name: "Default".into(),
                ..Default::default()
            }],
            anchors: vec![],
            selection: Selection::default(),
            ignored_conflicts: vec![],
            notices: vec![],
        }
    }
}
impl PlaceChangelists {
    pub(super) fn validate(&self) -> WtResult<()> {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        let mut paths = HashSet::new();
        let mut hunks = HashSet::new();
        for l in &self.lists {
            if l.id.trim().is_empty()
                || !ids.insert(l.id.as_str())
                || l.name.trim().is_empty()
                || (l.id != DEFAULT_CHANGELIST_ID && is_reserved_default_name(&l.id))
            {
                return Err(invalid("invalid or duplicate changelist ID or name"));
            }
            // Old lists may have a reserved display name. Keep them addressable by ID.
            if !is_reserved_default_name(&l.name) && !names.insert(l.name.trim().to_lowercase()) {
                return Err(invalid("duplicate changelist name"));
            }
            for path in &l.paths {
                relative(path)?;
                if !paths.insert(path.as_bytes()) {
                    return Err(invalid("duplicate changelist path"));
                }
            }
            for key in &l.hunks {
                key.validate()?;
                if !hunks.insert(key) {
                    return Err(invalid("duplicate hunk ownership"));
                }
            }
        }
        if !ids.contains(DEFAULT_CHANGELIST_ID)
            || !ids.contains(self.active_id.as_str())
            || hunks.iter().any(|k| paths.contains(k.path.as_slice()))
        {
            return Err(invalid("missing list or mixed path and hunk ownership"));
        }
        let mut anchors = HashSet::new();
        for a in &self.anchors {
            a.key.validate()?;
            if !anchors.insert(&a.key)
                || (!paths.contains(a.key.path.as_slice()) && !hunks.contains(&a.key))
            {
                return Err(invalid("duplicate or unowned anchor"));
            }
        }
        let mut marks = HashSet::new();
        for mark in self
            .selection
            .included
            .iter()
            .chain(&self.selection.excluded)
        {
            if !anchors.contains(&mark.anchor) || !marks.insert(mark) {
                return Err(invalid("unknown or duplicate selection"));
            }
        }
        for path in &self.ignored_conflicts {
            relative(path)?;
        }
        Ok(())
    }
    pub(crate) fn retain_paths(&mut self, paths: &BTreeSet<String>) {
        let keep = |k: &HunkKey| std::str::from_utf8(&k.path).is_ok_and(|s| paths.contains(s));
        for l in &mut self.lists {
            l.paths.retain(|p| paths.contains(p));
            l.hunks.retain(keep);
        }
        self.anchors.retain(|a| keep(&a.key));
        self.ignored_conflicts.retain(|p| paths.contains(p));
        self.selection.included.retain(|m| keep(&m.anchor));
        self.selection.excluded.retain(|m| keep(&m.anchor));
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyList {
    id: String,
    name: String,
    paths: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LegacyPlace {
    active_id: String,
    lists: Vec<LegacyList>,
}
impl From<LegacyPlace> for PlaceChangelists {
    fn from(old: LegacyPlace) -> Self {
        Self {
            active_id: old.active_id,
            lists: old
                .lists
                .into_iter()
                .map(|l| Changelist {
                    id: l.id,
                    name: l.name,
                    paths: l.paths,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShelfChangelistSnapshot {
    schema: u32,
    #[serde(flatten)]
    pub place: PlaceChangelists,
}
impl From<PlaceChangelists> for ShelfChangelistSnapshot {
    fn from(place: PlaceChangelists) -> Self {
        Self { schema: 2, place }
    }
}
impl std::ops::Deref for ShelfChangelistSnapshot {
    type Target = PlaceChangelists;
    fn deref(&self) -> &Self::Target {
        &self.place
    }
}
impl<'de> Deserialize<'de> for ShelfChangelistSnapshot {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = serde_json::Value::deserialize(d)?;
        let place: PlaceChangelists = match value.as_object_mut().and_then(|v| v.remove("schema")) {
            None => serde_json::from_value::<LegacyPlace>(value)
                .map_err(D::Error::custom)?
                .into(),
            Some(v) if v == 2 => serde_json::from_value(value).map_err(D::Error::custom)?,
            _ => return Err(D::Error::custom("unsupported snapshot schema")),
        };
        place.validate().map_err(D::Error::custom)?;
        Ok(place.into())
    }
}
pub(super) fn snapshot(p: &PlaceChangelists) -> Option<ShelfChangelistSnapshot> {
    let mut implicit = PlaceChangelists::default();
    implicit.revision = p.revision;
    (p != &implicit).then(|| p.clone().into())
}
