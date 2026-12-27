#![deny(unsafe_code)]
//! Shared workspace recipe preflight. Parsing never grants script consent.
use crate::error::{WtError, WtResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};
pub mod catalog;
pub mod dispatch;
mod export;
pub mod import;
pub mod lifecycle;
pub mod preferences;
pub(crate) mod storage;
pub mod task;
pub const WORKSPACE: &str = ".vibe/agents/workspace.toml";
pub const LIMIT: usize = 256 * 1024;
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub(crate) fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "recipe".into(),
        reason: reason.into(),
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub workspace_version: u32,
    #[serde(default)]
    pub lifecycle: Lifecycle,
    #[serde(default)]
    pub default_tabs: Vec<Tab>,
    #[serde(default)]
    pub companions: Vec<Companion>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Lifecycle {
    pub setup: Vec<String>,
    pub init: Vec<String>,
    pub refresh: Vec<String>,
    pub archive: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Companion {
    pub id: String,
    pub label: String,
    pub script: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub title: String,
    pub kind: String,
    pub companion_id: Option<String>,
}
impl Workspace {
    pub fn scripts(&self) -> impl Iterator<Item = &str> {
        let l = &self.lifecycle;
        l.setup
            .iter()
            .chain(&l.init)
            .chain(&l.refresh)
            .chain(&l.archive)
            .chain(self.companions.iter().map(|c| &c.script))
            .map(String::as_str)
    }
    pub fn validate(&self) -> WtResult<()> {
        let label = |s: &str| !s.trim().is_empty() && !s.chars().any(char::is_control);
        if self.workspace_version != 1
            || self
                .scripts()
                .any(|s| s.trim().is_empty() || s.contains('\0'))
        {
            return Err(invalid(
                "expected workspace_version = 1 and nonblank scripts without NUL",
            ));
        }
        let mut ids = BTreeSet::new();
        for c in &self.companions {
            if !label(&c.label)
                || c.id.len() > 64
                || !c.id.starts_with(|x: char| x.is_ascii_lowercase())
                || !c
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
                || !ids.insert(c.id.as_str())
            {
                return Err(invalid("invalid or duplicate companion"));
            }
        }
        for t in &self.default_tabs {
            if !label(&t.title)
                || !match (t.kind.as_str(), t.companion_id.as_deref()) {
                    ("terminal", None) => true,
                    ("companion", Some(id)) => ids.contains(id),
                    _ => false,
                }
            {
                return Err(invalid("invalid default tab or companion reference"));
            }
        }
        Ok(())
    }
}
#[derive(Debug)]
pub struct RecipePair {
    pub workspace: Option<Workspace>,
    pub snapshot: String,
}
fn paths(v: &toml::Value, path: &mut Vec<String>, set: &mut BTreeSet<Vec<String>>) {
    match v {
        toml::Value::Table(t) => {
            for (k, v) in t {
                path.push(k.clone());
                set.insert(path.clone());
                paths(v, path, set);
                path.pop();
            }
        }
        toml::Value::Array(a) => {
            for v in a {
                paths(v, path, set)
            }
        }
        _ => {}
    }
}
impl RecipePair {
    pub fn parse(wt: Option<&str>, workspace: Option<&str>) -> WtResult<Self> {
        let raw = |text: Option<&str>, name: &str| -> WtResult<toml::Value> {
            let s = text.unwrap_or_default();
            if s.len() > LIMIT {
                return Err(invalid("recipe exceeds 256 KiB"));
            }
            toml::from_str(s).map_err(|_| invalid(format!("invalid TOML in {name}")))
        };
        let a = raw(wt, ".vwt.toml")?;
        let b = raw(workspace, WORKSPACE)?;
        let keys = |v: &toml::Value| {
            let mut set = BTreeSet::new();
            paths(v, &mut vec![], &mut set);
            set
        };
        let collisions = keys(&a)
            .intersection(&keys(&b))
            .map(|k| {
                k.iter()
                    .map(|s| {
                        if !s.is_empty()
                            && s.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                        {
                            s.clone()
                        } else {
                            toml::Value::String(s.clone()).to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(".")
            })
            .collect::<Vec<_>>();
        if !collisions.is_empty() {
            return Err(invalid(format!(
                "RECIPE_KEY_COLLISION: {} in .vwt.toml and {WORKSPACE}",
                collisions.join(", ")
            )));
        }
        if [
            "workspace_version",
            "lifecycle",
            "default_tabs",
            "companions",
            "sparse_presets",
        ]
        .iter()
        .any(|k| a.get(*k).is_some())
        {
            return Err(invalid("agents key in .vwt.toml"));
        }
        let parsed = if workspace.is_some() {
            let w: Workspace = b
                .try_into()
                .map_err(|_| invalid("invalid workspace.toml v1 fields"))?;
            w.validate()?;
            Some(w)
        } else {
            None
        };
        Ok(Self {
            workspace: parsed,
            snapshot: digest(&serde_json::to_vec(&(wt, workspace)).expect("string tuple")),
        })
    }
    pub fn load(root: &Path) -> WtResult<Self> {
        Self::parse(
            storage::read(&root.join(".vwt.toml"), LIMIT)?.as_deref(),
            storage::read(&root.join(WORKSPACE), LIMIT)?.as_deref(),
        )
    }
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct TrustRequired {
    pub code: &'static str,
    pub script_hash: String,
    pub apply_hint: String,
    pub exit: u8,
}
/// Immutable, preflighted selection; callers should recheck consent immediately before dispatch.
pub struct ApprovedScripts(Vec<String>);
impl ApprovedScripts {
    pub fn check<'a>(
        store: &crate::config::ApprovalsStore,
        repo: &str,
        scripts: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, TrustRequired> {
        let mut approved = vec![];
        for text in scripts {
            if !store.is_approved(repo, text) {
                let script_hash = digest(text.as_bytes());
                return Err(TrustRequired {
                    code: "TRUST_REQUIRED",
                    apply_hint: format!(
                        "Review and approve script {script_hash} for this repository"
                    ),
                    script_hash,
                    exit: 9,
                });
            }
            approved.push(text.to_owned())
        }
        Ok(Self(approved))
    }
    pub fn scripts(&self) -> &[String] {
        &self.0
    }
}
