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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Approval {
    #[serde(alias = "hash", alias = "sha256")]
    content_hash: String,
    #[serde(alias = "timestamp", alias = "approved_at_ms")]
    approved_at: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Grants {
    One(Approval),
    Many(Vec<Approval>),
    ByHash(BTreeMap<String, u64>),
}
impl Grants {
    fn allows(&self, hash: &str) -> bool {
        let matches = |a: &Approval| a.approved_at > 0 && a.content_hash == hash;
        match self {
            Self::One(a) => matches(a),
            Self::Many(list) => list.iter().any(matches),
            Self::ByHash(map) => map.get(hash).is_some_and(|t| *t > 0),
        }
    }
}

pub(super) type Scoped = BTreeMap<String, BTreeMap<String, Grants>>;
const KEY: &str = "hook_trust_approvals";
const EXACT: &str = "vwt-exact";
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Exact {
    content_hash: String,
    approved_at: u64,
    text: String,
    domain: String,
}

fn register(doc: &mut toml::Table) -> WtResult<&mut toml::Table> {
    let mut node = doc;
    for key in ["agents", "repo", KEY] {
        node = node
            .entry(key)
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .ok_or_else(|| invalid("invalid host hook ledger"))?;
    }
    Ok(node)
}
fn host(raw: &str) -> WtResult<ApprovalsStore> {
    let mut doc: toml::Table = toml::from_str(raw).map_err(|_| invalid("invalid host settings"))?;
    let mut store = ApprovalsStore::default();
    for (repo, value) in std::mem::take(register(&mut doc)?) {
        if repo.contains('*') || repo.trim().is_empty() {
            return Err(invalid("invalid host approval identity"));
        }
        let mut kinds: toml::Table = value
            .try_into()
            .map_err(|_| invalid("invalid approval kinds"))?;
        if let Some(value) = kinds.remove(EXACT) {
            validate(&repo)?;
            let records: Vec<Exact> = value
                .try_into()
                .map_err(|_| invalid("invalid exact approvals"))?;
            for r in records {
                if r.approved_at == 0
                    || r.domain != domain(&r.text)
                    || r.content_hash != digest(r.text.as_bytes())
                {
                    return Err(invalid("invalid exact approval"));
                }
                store.approve(&repo, &r.text)?;
            }
        }
        if !kinds.is_empty() {
            store.scoped.insert(
                repo,
                toml::Value::Table(kinds)
                    .try_into()
                    .map_err(|_| invalid("invalid host hook ledger"))?,
            );
        }
    }
    Ok(store)
}

// Table spans cover only headers. Remove those and the corresponding assignments,
// never a contiguous range that could swallow an interleaved unrelated section.
fn spans(
    raw: &str,
    node: &toml::Spanned<toml::de::DeValue<'_>>,
    out: &mut Vec<std::ops::Range<usize>>,
) {
    let span = node.span();
    if let Some(table) = node
        .get_ref()
        .as_table()
        .filter(|_| !raw[span.clone()].starts_with('{'))
    {
        if raw[span.clone()].starts_with('[') {
            out.push(span);
        }
        for child in table.values() {
            spans(raw, child, out)
        }
    } else {
        let start = raw[..span.start].rfind('\n').map_or(0, |i| i + 1);
        out.push(start..span.end);
    }
}
fn patch(raw: &str, table: toml::Table) -> WtResult<String> {
    let err = || invalid("cannot safely edit host settings");
    let parsed = toml::de::DeTable::parse(raw).map_err(|_| err())?;
    let mut doc: toml::Table = toml::from_str(raw).map_err(|_| err())?;
    *register(&mut doc)? = table.clone();
    let mut text = raw.to_owned();
    let mut parent = parsed.get_ref();
    let mut edits = vec![];
    let mut inline = false;
    for key in ["agents", "repo", KEY] {
        let Some((_, node)) = parent.iter().find(|(k, _)| &**k.get_ref() == key) else {
            break;
        };
        if key == KEY {
            if raw[node.span()].starts_with('{') {
                text.replace_range(node.span(), &toml::Value::Table(table.clone()).to_string());
                inline = true;
            } else {
                spans(raw, node, &mut edits);
            }
        }
        parent = node.get_ref().as_table().ok_or_else(err)?;
    }
    if !inline {
        edits.sort_by_key(|r| r.start);
        for span in edits.into_iter().rev() {
            let mut range = span;
            if text[range.end..].starts_with('\n') {
                range.end += 1;
            }
            text.replace_range(range, "");
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str("[agents.repo.hook_trust_approvals]\n");
        for (repo, kinds) in table {
            text.push_str(&format!("{} = {}\n", toml::Value::String(repo), kinds));
        }
    }
    if toml::from_str::<toml::Table>(&text).map_err(|_| err())? != doc {
        return Err(err());
    }
    Ok(text)
}

impl ApprovalsStore {
    pub(crate) fn allows(&self, repo: &str, kind: &str, text: &str) -> bool {
        self.is_approved(repo, text)
            || self
                .scoped
                .get(&digest(repo.as_bytes()))
                .or_else(|| self.scoped.get(repo))
                .and_then(|k| k.get(kind).or_else(|| k.get(&kind.replace('-', "_"))))
                .is_some_and(|g| g.allows(&digest(text.as_bytes())))
    }
    pub(crate) fn revoke_scoped(&mut self, repo: &str, commands: &[String]) -> WtResult<()> {
        let hashes: Vec<_> = commands.iter().map(|c| digest(c.as_bytes())).collect();
        for key in [repo.to_owned(), digest(repo.as_bytes())] {
            if let Some(kinds) = self.scoped.get_mut(&key) {
                kinds.retain(|_, g| {
                    !commands.is_empty()
                        && match g {
                            Grants::One(a) => !hashes.contains(&a.content_hash),
                            Grants::Many(v) => {
                                v.retain(|a| !hashes.contains(&a.content_hash));
                                !v.is_empty()
                            }
                            Grants::ByHash(m) => {
                                m.retain(|h, _| !hashes.contains(h));
                                !m.is_empty()
                            }
                        }
                });
                if kinds.is_empty() {
                    self.scoped.remove(&key);
                }
            }
        }
        Ok(())
    }
    fn encode(&self, old: &str) -> WtResult<toml::Table> {
        let mut previous: toml::Table =
            toml::from_str(old).map_err(|_| invalid("invalid settings"))?;
        let previous = register(&mut previous)?;
        let err = || invalid("cannot encode approvals");
        let mut table = toml::Table::try_from(&self.scoped).map_err(|_| err())?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| err())?
            .as_secs();
        for (key, list) in &self.projects {
            let repo = key.split_once('\0').map_or(key.as_str(), |(_, r)| r);
            validate(repo)?;
            let records = table
                .entry(repo)
                .or_insert_with(|| toml::Value::Table(Default::default()))
                .as_table_mut()
                .ok_or_else(err)?
                .entry(EXACT)
                .or_insert_with(|| toml::Value::Array(vec![]))
                .as_array_mut()
                .ok_or_else(err)?;
            for text in list {
                if approval_domain(repo, text) != *key {
                    return Err(invalid("invalid approval domain"));
                }
                records.push(
                    toml::Value::try_from(Exact {
                        content_hash: digest(text.as_bytes()),
                        approved_at: previous
                            .get(repo)
                            .and_then(|v| v.get(EXACT))
                            .and_then(toml::Value::as_array)
                            .and_then(|list| {
                                list.iter().find(|r| {
                                    r.get("text").and_then(toml::Value::as_str) == Some(text)
                                })
                            })
                            .and_then(|r| r.get("approved_at")?.as_integer())
                            .map_or(now, |t| t as u64),
                        text: text.clone(),
                        domain: domain(text),
                    })
                    .map_err(|_| err())?,
                );
            }
        }
        Ok(table)
    }
    fn paths(env: &crate::WtEnv) -> WtResult<(std::path::PathBuf, Option<std::path::PathBuf>)> {
        Ok((
            env.approvals_path()
                .ok_or_else(|| invalid("no host settings path"))?,
            env.vwt_config_dir().map(|p| p.join("approvals.toml")),
        ))
    }
    // Execution (including --yes) is read-only. Management imports before changing
    // grants so interrupted cleanup can never resurrect a subsequent revocation.
    pub(crate) fn for_env(env: &crate::WtEnv) -> WtResult<Self> {
        if env.approvals_path().is_none() {
            return Ok(Self::default());
        }
        let (path, legacy) = Self::paths(env)?;
        let mut s = host(&storage::read(&path, MAX)?.unwrap_or_default())?;
        if let Some(p) = legacy {
            s.import(storage::read(&p, MAX)?.as_deref())?;
        }
        Ok(s)
    }
    fn import(&mut self, old: Option<&str>) -> WtResult<()> {
        for (key, list) in decode(old)?.projects {
            let entries = self.projects.entry(key).or_default();
            for cmd in list {
                if !entries.contains(&cmd) {
                    entries.push(cmd)
                }
            }
        }
        Ok(())
    }
    pub(crate) fn manage(env: &crate::WtEnv) -> WtResult<Self> {
        let (p, l) = Self::paths(env)?;
        Self::migrate(&p, l.as_deref())?;
        Self::read_host(&p)
    }
    fn migrate(path: &Path, legacy: Option<&Path>) -> WtResult<()> {
        let Some(old) = legacy else { return Ok(()) };
        if storage::read(old, MAX)?.is_none() {
            return Ok(());
        }
        let _guard = storage::lock(old)?;
        let Some(data) = storage::read(old, MAX)? else {
            return Ok(());
        };
        Self::change(path, |s| s.import(Some(&data)))?;
        if storage::read(old, MAX)?.as_deref() != Some(&data) {
            return Err(invalid("legacy approvals changed"));
        }
        std::fs::remove_file(old).map_err(|e| crate::error::WtError::io(old, e))
    }
    fn read_host(path: &Path) -> WtResult<Self> {
        host(&storage::read(path, MAX)?.unwrap_or_default())
    }
    fn target(path: &Path) -> std::path::PathBuf {
        if path.file_name().is_some_and(|f| f == "approvals.toml") {
            path.with_file_name("settings.toml")
        } else {
            path.to_owned()
        }
    }
    pub fn load(path: &Path) -> WtResult<Self> {
        let p = Self::target(path);
        Self::migrate(&p, Some(&p.with_file_name("approvals.toml")))?;
        Self::read_host(&p)
    }
    fn change(path: &Path, change: impl FnOnce(&mut Self) -> WtResult<()>) -> WtResult<Self> {
        let _guard = storage::lock(path)?;
        let raw = storage::read(path, MAX)?;
        let old = raw.as_deref().unwrap_or_default();
        let mut store = host(old)?;
        change(&mut store)?;
        let data = patch(old, store.encode(old)?)?;
        host(&data)?;
        storage::atomic(path, &data, true, raw.as_deref(), MAX)?;
        Ok(store)
    }
    pub(crate) fn update_host(
        env: &crate::WtEnv,
        change: impl FnOnce(&mut Self) -> WtResult<()>,
    ) -> WtResult<Self> {
        let (path, legacy) = Self::paths(env)?;
        Self::migrate(&path, legacy.as_deref())?;
        Self::change(&path, change)
    }
    pub fn update(path: &Path, change: impl FnOnce(&mut Self) -> WtResult<()>) -> WtResult<Self> {
        let p = Self::target(path);
        Self::migrate(&p, Some(&p.with_file_name("approvals.toml")))?;
        Self::change(&p, change)
    }
    fn save_legacy_locked(&self, path: &Path, old: Option<&str>) -> WtResult<()> {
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
    pub fn save(&self, path: &Path) -> WtResult<()> {
        // An explicit legacy export has no WtEnv from which to resolve host
        // settings. Keep it at the path the runtime imports, with schema-2
        // digest and execution-domain checks. Never drop scoped host grants.
        if path.file_name().is_some_and(|f| f == "approvals.toml") {
            if !self.scoped.is_empty() {
                return Err(invalid("cannot export scoped grants to a legacy ledger"));
            }
            let _guard = storage::lock(path)?;
            let old = storage::read(path, MAX)?;
            decode(old.as_deref())?;
            return self.save_legacy_locked(path, old.as_deref());
        }
        Self::update(path, |s| {
            *s = self.clone();
            Ok(())
        })
        .map(drop)
    }
}
