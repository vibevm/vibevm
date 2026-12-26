#![deny(unsafe_code)]
use crate::{
    error::{WtError, WtResult},
    lifetime,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct Metadata {
    pub host: String,
    pub id: String,
    pub instance: String,
    pub name: Option<String>,
    pub pinned: bool,
    pub pending_rename: bool,
    pub rename_error: Option<String>,
    pub blocked: bool,
    pub order: usize,
}
fn validate(host: &str) -> WtResult<()> {
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
    {
        return Err(WtError::InvalidInput {
            field: "execution host".into(),
            reason: "malformed identity".into(),
        });
    }
    Ok(())
}
pub fn rename(
    common: &Path,
    host: &str,
    id: &str,
    instance: &str,
    name: &str,
    notify: impl FnOnce(&Metadata),
) -> WtResult<Option<Metadata>> {
    validate(host)?;
    let result =
        lifetime::update_store(common, "workspace-metadata", |rows: &mut Vec<Metadata>| {
            let Some(row) = rows
                .iter_mut()
                .find(|r| r.id == id && r.host == host && r.instance == instance && !r.blocked)
            else {
                return (None, false);
            };
            row.name = (!name.trim().is_empty()).then(|| name.trim().into());
            row.pinned = row.name.is_some();
            row.pending_rename = false;
            row.rename_error = None;
            (Some(row.clone()), true)
        })?;
    if let Some(row) = &result {
        notify(row)
    }
    Ok(result)
}
pub fn sort(common: &Path, host: &str, ids: &[String]) -> WtResult<()> {
    validate(host)?;
    if ids.is_empty() {
        return Ok(());
    }
    lifetime::update_store(common, "workspace-metadata", |rows: &mut Vec<Metadata>| {
        let mut changed = false;
        for row in rows.iter_mut().filter(|r| r.host == host && !r.blocked) {
            if let Some(i) = ids.iter().position(|id| *id == row.id) {
                row.order = ids.len() - i;
                changed = true
            }
        }
        ((), changed)
    })
}
pub fn rename_error(common: &Path, host: &str, id: &serde_json::Value) -> WtResult<Option<String>> {
    validate(host)?;
    let Some(id) = id.as_str().filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    Ok(
        lifetime::read_store::<Metadata>(common, "workspace-metadata")?
            .into_iter()
            .find(|r| r.host == host && r.id == id)
            .and_then(|r| r.rename_error),
    )
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Status {
    pub id: String,
    pub label: String,
    pub color: String,
    pub icon: String,
}
pub fn normalize(value: &serde_json::Value) -> Vec<Status> {
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    for v in value.as_array().into_iter().flatten() {
        let Ok(mut s) = serde_json::from_value::<Status>(v.clone()) else {
            continue;
        };
        s.label = s
            .label
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(32)
            .collect();
        if s.label.is_empty() {
            continue;
        }
        let base = if s.id.is_empty() { &s.label } else { &s.id }
            .to_ascii_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>();
        let base = base.trim_matches('-');
        let base = if base.is_empty() { "status" } else { base };
        let Some(id) = (1..=99)
            .map(|i| {
                if i == 1 {
                    base.to_string()
                } else {
                    format!("{base}-{i}")
                }
            })
            .find(|i| seen.insert(i.clone()))
        else {
            continue;
        };
        s.id = id;
        if !matches!(
            s.color.as_str(),
            "blue" | "green" | "red" | "yellow" | "gray" | "purple"
        ) {
            s.color = "gray".into()
        }
        if !matches!(
            s.icon.as_str(),
            "circle" | "check" | "clock" | "pause" | "x"
        ) {
            s.icon = "circle".into()
        }
        out.push(s)
    }
    if out.is_empty() {
        out.push(Status {
            id: "in-progress".into(),
            label: "In progress".into(),
            color: "blue".into(),
            icon: "circle".into(),
        })
    }
    out
}
pub fn merge(mut local: Vec<Status>, remote: Vec<Status>) -> Vec<Status> {
    for s in remote {
        if !local.iter().any(|l| l.id == s.id) {
            local.push(s)
        }
    }
    local
}
pub fn bounds(width: Option<u32>, opacity: Option<f64>) -> (u32, f64) {
    let opacity = opacity
        .filter(|o| o.is_finite())
        .unwrap_or(1.)
        .clamp(0.2, 1.);
    (
        width.unwrap_or(308).clamp(220, 520),
        (opacity * 100.).round() / 100.,
    )
}
#[derive(Default)]
pub struct Visibility {
    pub external: Option<bool>,
    pub scratch: bool,
    pub sources: BTreeMap<String, (PathBuf, bool)>,
    pub forgotten: BTreeSet<PathBuf>,
}
impl Visibility {
    pub fn visible(&self, path: &Path, scratch: bool, default: bool) -> bool {
        !self.forgotten.contains(path)
            && if scratch {
                self.scratch
            } else {
                self.sources
                    .values()
                    .filter(|(root, _)| path.starts_with(root))
                    .max_by_key(|(root, _)| root.components().count())
                    .map(|(_, show)| *show)
                    .unwrap_or(self.external.unwrap_or(default))
            }
    }
}
pub fn parent(path: &str) -> Option<String> {
    let s = if path.as_bytes().get(1) == Some(&b':')
        || path.starts_with("\\\\")
        || path.starts_with("//wsl$")
    {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    s.trim_end_matches('/')
        .rsplit_once('/')
        .map(|(p, _)| if p.is_empty() { "/".into() } else { p.into() })
}
