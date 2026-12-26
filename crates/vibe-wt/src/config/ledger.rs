#![deny(unsafe_code)]
use super::approvals::{ApprovalsStore, approval_domain};
use crate::{
    error::WtResult,
    recipe::{digest, invalid, storage},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
const MAX: usize = 16 * 1024 * 1024;
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    schema: u32,
    projects: BTreeMap<String, Vec<String>>,
    scripts: BTreeMap<String, Vec<Record>>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    repo: String,
    domain: String,
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Legacy {
    projects: BTreeMap<String, Vec<String>>,
}
fn domain(text: &str) -> String {
    let render = if crate::template::is_jinja(text) {
        "jinja-3.1"
    } else {
        "plain"
    };
    format!("{render}/shell-v1/{}", std::env::consts::OS)
}
fn validate(repo: &str) -> WtResult<()> {
    if repo.contains("*") || repo.trim().is_empty() {
        return Err(crate::error::WtError::ApprovalWildcardRejected {
            repo_key: repo.to_owned(),
        });
    }
    let p = Path::new(repo);
    if !p.is_absolute()
        || repo.contains(['*', '\0', '\u{fffd}'])
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || p.canonicalize().is_ok_and(|c| c.to_str() != Some(repo))
    {
        return Err(invalid("ambiguous approval identity"));
    }
    Ok(())
}
fn decode(raw: Option<&str>) -> WtResult<ApprovalsStore> {
    let mut store = ApprovalsStore::default();
    let Some(raw) = raw else { return Ok(store) };
    if let Ok(old) = toml::from_str::<Legacy>(raw) {
        for (key, list) in old.projects {
            let repo = key.split_once('\0').map_or(key.as_str(), |(_, r)| r);
            validate(repo)?;
            if !ApprovalsStore::project_domains(repo).contains(&key) {
                return Err(invalid("invalid legacy domain"));
            }
            for text in list {
                if approval_domain(repo, &text) == key {
                    store.approve(repo, &text)?
                }
            }
        }
        return Ok(store);
    }
    let ledger: Ledger = toml::from_str(raw).map_err(|_| invalid("invalid approvals ledger"))?;
    if ledger.schema != 2 || !ledger.projects.is_empty() {
        return Err(invalid("unsupported approvals schema"));
    }
    for (hash, records) in ledger.scripts {
        if records.is_empty() {
            return Err(invalid("empty approval bucket"));
        }
        for r in records {
            validate(&r.repo)?;
            if domain(&r.text) != r.domain || digest(r.text.as_bytes()) != hash {
                return Err(invalid("invalid script digest or execution domain"));
            }
            store.approve(&r.repo, &r.text)?
        }
    }
    Ok(store)
}
impl ApprovalsStore {
    pub fn load(path: &Path) -> WtResult<Self> {
        decode(storage::read(path, MAX)?.as_deref())
    }
    fn write_locked(&self, path: &Path, old: Option<&str>) -> WtResult<()> {
        let mut ledger = Ledger {
            schema: 2,
            projects: BTreeMap::new(),
            scripts: BTreeMap::new(),
        };
        for (key, list) in &self.projects {
            let repo = key.split_once('\0').map_or(key.as_str(), |(_, r)| r);
            validate(repo)?;
            for text in list {
                if approval_domain(repo, text) != *key {
                    return Err(invalid("invalid approval domain"));
                }
                ledger
                    .scripts
                    .entry(digest(text.as_bytes()))
                    .or_default()
                    .push(Record {
                        repo: repo.into(),
                        domain: domain(text),
                        text: text.clone(),
                    })
            }
        }
        let data = toml::to_string(&ledger).map_err(|_| invalid("cannot encode approvals"))?;
        storage::atomic(path, &data, true, old, MAX)
    }
    pub fn update(path: &Path, change: impl FnOnce(&mut Self) -> WtResult<()>) -> WtResult<Self> {
        let _guard = storage::lock(path)?;
        let raw = storage::read(path, MAX)?;
        let mut store = decode(raw.as_deref())?;
        change(&mut store)?;
        store.write_locked(path, raw.as_deref())?;
        Ok(store)
    }
    pub fn save(&self, path: &Path) -> WtResult<()> {
        Self::update(path, |s| {
            *s = self.clone();
            Ok(())
        })
        .map(drop)
    }
}
