//! Read-only characterization of one project-relative cohort. An index is not evidence.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY");
use crate::diagnose::{DomainRow, join};
use crate::error::WorkflowErrorCode as Error;
use crate::state::sha256;
use progress_core::model::{ArtifactRequirements, Audience};
use progress_core::{evidence::NoEvidence, parse::parse_document, terminal::resolve_terminal};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specmark::spec;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use vibe_safefs::{ChildKind, Pinned, Project};
type Result<T> = std::result::Result<T, Error>;
const INDEX: &str = "observations/input.json";
const SIDECAR: &str = "observations/sidecar.json";
const RUN: &str = "observations/run.json";
fn unsafe_path<E>(_: E) -> Error {
    Error::UnsafePath
}
fn invalid<E>(_: E) -> Error {
    Error::InvalidState
}
fn digest<T: Serialize>(v: &T) -> Result<String> {
    Ok(sha256(&serde_json::to_vec(v).map_err(invalid)?))
}

#[derive(Debug, Serialize)]
pub struct ObservationSidecar {
    pub schema: u32,
    pub cohort: String,
    pub subject_revision: Option<String>,
    pub claims: Vec<Value>,
    pub inventory: BTreeMap<String, Option<String>>,
    pub outcome: &'static str,
    pub preview_sha256: String,
}
#[derive(Deserialize, Serialize)]
struct Row {
    claim: String,
    source_locator: String,
    input: String,
    documented_output: Option<String>,
    observed_output: Option<String>,
    evidence_refs: Option<Vec<String>>,
    // A missing field must not deserialize as an explicitly unversioned observation.
    #[serde(deserialize_with = "Option::deserialize")]
    subject_revision: Option<String>,
    #[serde(default)]
    implementation_absent: bool,
    suspected_bug: Option<String>,
    proposed: Option<Value>,
}
#[derive(Deserialize)]
struct Index {
    schema: u32,
    rows: Vec<Row>,
}
pub(crate) fn cohort_marker(path: &str) -> Option<&str> {
    let (parent, name) = path.rsplit_once('/')?;
    let (base, dir) = parent.rsplit_once('/').unwrap_or(("", parent));
    (dir == "observations" && matches!(name, "input.json" | "sidecar.json")).then_some(base)
}
pub(crate) fn attach(p: &Project, base: &str, files: &BTreeSet<String>, row: &mut DomainRow) {
    let present = |s| files.contains(&join(base, s));
    if present(INDEX) || present(SIDECAR) {
        match held(p, base) {
            Ok(v) => {
                let setup = match p.read_source_bytes("vibe.toml") {
                    Ok(None) => "Separately authorize enrollment from the VibeSDD flow.",
                    Ok(Some(_)) => {
                        "Review any needed in-place VibeSDD enrollment and process selection; never reinitialize."
                    }
                    Err(_) => "Inspect the unreadable manifest; do not replace it.",
                };
                row.missing.push(format!("Promotion prerequisites: {setup} If the canonical target is absent, separately authorize create-only `vibe spec new` and commit the target."));
                row.adopt_preview = Some(v);
            }
            Err(e) => row.missing.push(format!("adopt preview: {e}")),
        }
    }
}
struct Cohort<'a> {
    p: &'a Project,
    dir: Pinned,
    base: &'a str,
    revision: Option<String>,
    unversioned: bool,
}
impl Cohort<'_> {
    fn read(&self, local: &str) -> Result<Option<Vec<u8>>> {
        let read = self.p.read_source_bytes_in(&self.dir, local);
        read.map_err(unsafe_path)
    }
    fn local<'a>(&self, path: &'a str) -> Result<&'a str> {
        vibe_safefs::split_relative(path).map_err(unsafe_path)?;
        if self.base.is_empty() {
            return Ok(path);
        }
        path.strip_prefix(self.base)
            .and_then(|p| p.strip_prefix('/'))
            .ok_or(Error::UnsafePath)
    }
    fn revision_matches(&self, r: &Value) -> bool {
        (self.unversioned && r.is_null()) || self.revision.as_deref().is_some_and(|s| r == s)
    }
    fn inventory(&self) -> Result<BTreeMap<String, Option<String>>> {
        let mut m = BTreeMap::new();
        let registry = join(self.base, "discipline/registry");
        for file in ["tests-baseline.json", "intent.json", "debt.json"] {
            m.insert(join(&registry, file), None);
        }
        let golden = join(self.base, "discipline/golden/");
        m.insert(golden.clone(), None);
        for stack in crate::accelerator::inspect(self.dir.path()) {
            for f in stack.facilities {
                if stack.brownfield_protocol.is_some()
                    && f.name == "brownfield"
                    && let (Some(path), Some(hash)) = (f.source, f.source_sha256)
                    && self.read(&path)?.is_some_and(|b| sha256(&b) == hash)
                {
                    m.insert(join(self.base, &path), Some(hash));
                }
            }
        }
        if m.keys().any(|k| k != &golden && k.starts_with(&golden)) {
            m.remove(&golden);
        }
        Ok(m)
    }
    fn characterize(&self, mut row: Row) -> Result<Value> {
        let locator = &row.source_locator;
        let (path, line) = locator.rsplit_once(":L").ok_or(Error::InvalidState)?;
        let line = line.parse::<usize>().map_err(invalid)?;
        let n = line.checked_sub(1).ok_or(Error::InvalidState)?;
        let doc = self.read(self.local(path)?)?;
        let doc_hash = doc.as_deref().map(sha256);
        let selected = doc
            .as_deref()
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(|s| s.lines().nth(n));
        let expected = row
            .documented_output
            .as_ref()
            .map(|o| format!("{}: {o}", row.input));
        let documented = selected.is_some() && selected == expected.as_deref();
        let mut refs = BTreeMap::new();
        let paths = row.evidence_refs.get_or_insert_default();
        paths.sort();
        paths.dedup();
        for p in paths {
            refs.insert(p.clone(), self.read(self.local(p)?)?);
        }
        let absence_path = join(self.base, "observations/absence.json");
        let inventory = refs
            .get(&absence_path)
            .and_then(Option::as_deref)
            .and_then(|b| serde_json::from_slice::<Value>(b).ok());
        let absence = if row.implementation_absent
            && let Some(a) = inventory
            && a["schema"] == 1
            && a["source_locator"] == row.source_locator
            && a["input"] == row.input
            && a.get("subject_revision")
                .is_some_and(|v| self.revision_matches(v))
            && let Some(file) = a["implementation_path"].as_str()
            && self.read(self.local(file)?)?.is_none()
        {
            Some(json!({"inventory":absence_path,"implementation_path":file}))
        } else {
            None
        };
        let mut label = "unknown";
        let mut witness = Value::Null;
        let record = self.read(RUN)?;
        let record_hash = record.as_deref().map(sha256);
        let run = record
            .as_deref()
            .and_then(|b| serde_json::from_slice::<Value>(b).ok());
        let current = self.revision_matches(&json!(row.subject_revision));
        if current
            && let Some(run) = run
            && run["schema"] == 1
            && run["exit_code"] == 0
            && run["input"] == row.input
            && run
                .get("subject_revision")
                .is_some_and(|v| self.revision_matches(v))
            && let Some(stdout) = run["stdout_path"].as_str()
            && let Some(Some(bytes)) = refs.get(stdout)
            && let hash = sha256(bytes)
            && run["stdout_sha256"] == hash
            && refs.values().all(Option::is_some)
            && run.get("document_sha256") == Some(&json!(doc_hash))
            && let Ok(raw) = std::str::from_utf8(bytes)
        {
            let actual = raw.strip_suffix('\n').unwrap_or(raw);
            if !actual.contains(['\n', '\r']) && row.observed_output.as_deref() == Some(actual) {
                witness = json!({"input":row.input,"stdout":raw,"actual_output":actual,"stdout_path":stdout,"stdout_sha256":hash,"subject_revision":self.revision,"run_record":join(self.base,RUN)});
                if let Some(script) = run["implementation_path"].as_str() {
                    let local = self.local(script)?;
                    if !local.ends_with(".py") {
                        return Err(Error::InvalidState);
                    }
                    witness["implementation_path"] = json!(script);
                }
                label = match &row.documented_output {
                    Some(o) if documented && o == actual => "CONVERGENCE",
                    Some(_) if documented => "DIVERGENCE",
                    None if doc.is_none() => "UNDOCUMENTED_CODE",
                    _ => "unknown",
                };
            }
        }
        let absent = absence.is_some() && record.is_none() && row.observed_output.is_none();
        if current && documented && absent {
            label = "GHOST_DOC";
        }
        let proposal = proposal(label, row.proposed.as_ref());
        let evidence_sha256 = digest(&(&row, &refs, &doc_hash, &record_hash, &absence))?;
        let claim = json!({"claim":row.claim,"source_locator":row.source_locator,"origin_space":"brownfield","observation":row,"observed_behavior":witness.get("actual_output"),"evidence_refs":row.evidence_refs,"evidence_sha256":evidence_sha256,"document_witness":{"line":selected,"document_sha256":doc_hash},"run_witness":witness,"absence_witness":absence,"reflexion":label,"proposed":proposal});
        Ok(claim)
    }
}
// Even explicit proposed attributes are only alternatives. A tombstone is never inferred.
fn proposal(label: &str, requested: Option<&Value>) -> Option<Value> {
    let default = json!({"status":"spec/done","requires":"implementation,verification"});
    let p = requested.unwrap_or(&default);
    let status = p["status"].as_str()?;
    if !matches!(status, "spec/done" | "doc/done" | "spec/void") {
        return None;
    }
    let doc = parse_document("observation", &format!("@{status}\n"));
    let marker = doc.markers.first()?;
    if status == "spec/void"
        && matches!(label, "DIVERGENCE" | "GHOST_DOC")
        && p.get("requires").is_none()
    {
        return Some(json!({"status":status}));
    }
    if !matches!(label, "CONVERGENCE" | "UNDOCUMENTED_CODE") {
        return None;
    }
    let csv = p["requires"].as_str()?;
    let req = ArtifactRequirements::parse_csv(csv).ok()?;
    if req.to_csv() != csv
        || !(status == "spec/done" || (csv == "documentation" && status == "doc/done"))
    {
        return None;
    }
    let audience = match csv {
        "decision" | "specification" | "documentation" => {
            Some(Audience::parse(p["audience"].as_str()?)?)
        }
        "plan" | "research" | "disposition" | "implementation,verification" => None,
        _ => return None,
    };
    let terminal = resolve_terminal("observation", marker, Some(&req), &NoEvidence).outcome;
    Some(
        json!({"status":status,"requires":csv,"audience":audience.map(|a|a.as_str()),"terminal":terminal}),
    )
}
/// Characterize one cohort without starting a workflow or changing its files.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY")]
pub fn preview_adopt(root: &Path, cohort: &Path) -> Result<ObservationSidecar> {
    let p = Project::open(root).map_err(unsafe_path)?;
    let relative = cohort.strip_prefix(root).unwrap_or(cohort);
    let cohort = relative.to_str().ok_or(Error::UnsafePath)?;
    held(&p, if cohort == "." { "" } else { cohort })
}
fn held(p: &Project, base: &str) -> Result<ObservationSidecar> {
    if !base.is_empty() {
        vibe_safefs::split_relative(base).map_err(unsafe_path)?;
    }
    let parts = base.split_terminator('/').collect::<Vec<_>>();
    let dir = p.dir(&parts, false).map_err(unsafe_path)?;
    let root = p.root_dir().map_err(unsafe_path)?;
    let git = root.child_kind(".git").map_err(unsafe_path)?;
    let unversioned = git.is_none();
    if matches!(git, Some(ChildKind::Link | ChildKind::Special)) {
        return Err(Error::UnsafePath);
    }
    let revision = if unversioned {
        None
    } else {
        let out = crate::portable::git(p.root_path())
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .args(["--git-dir=.git", "rev-parse", "--verify", "HEAD^{commit}"])
            .output()
            .ok();
        out.filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim_end().to_owned())
            .filter(|s| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let c = Cohort {
        p,
        dir,
        base,
        revision,
        unversioned,
    };
    let mut rows = BTreeMap::new();
    let cohort = if base.is_empty() { "." } else { base };
    // Re-read witnesses for portable rows too. Serialized labels and proposals have no authority.
    let mut inputs = Vec::new();
    if let Some(bytes) = c.read(SIDECAR)? {
        let old: Value = serde_json::from_slice(&bytes).map_err(invalid)?;
        if old["schema"] != 1 || old["cohort"] != cohort {
            return Err(Error::InvalidState);
        }
        for r in old["claims"].as_array().ok_or(Error::InvalidState)? {
            inputs.push(serde_json::from_value(r["observation"].clone()).map_err(invalid)?);
        }
    }
    if let Some(bytes) = c.read(INDEX)? {
        let index: Index = serde_json::from_slice(&bytes).map_err(invalid)?;
        if index.schema != 1 {
            return Err(Error::InvalidState);
        }
        inputs.extend(index.rows);
    }
    for r in inputs {
        let key = (r.source_locator.clone(), r.claim.clone());
        let claim = c.characterize(r)?;
        let hash = claim["evidence_sha256"].to_string();
        rows.insert((key, hash), claim);
    }
    let mut result = ObservationSidecar {
        schema: 1,
        cohort: cohort.into(),
        claims: rows.into_values().collect(),
        inventory: c.inventory()?,
        subject_revision: c.revision,
        outcome: "no norm yet",
        preview_sha256: String::new(),
    };
    result.preview_sha256 = digest(&result)?;
    Ok(result)
}

use super::{
    import_dialect::promotion::Import,
    selection::{OwnerSelection, Selected},
};
use crate::{
    diagnose::Diagnosis,
    error::WorkflowErrorCode::{InvalidState, MissingSelection},
};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-R-BROWNFIELD-RECOVERY")]
pub(crate) fn selected_behavior(
    sidecar: &ObservationSidecar,
    owner_selection: Option<&OwnerSelection>,
) -> Result<String> {
    let s = owner_selection.ok_or(MissingSelection)?;
    if s.preview_sha256 != sidecar.preview_sha256
        || s.subject_revision != sidecar.subject_revision
        || s.answer.trim().is_empty()
        || s.rationale.trim().is_empty()
    {
        return Err(MissingSelection);
    }
    let mut claims = sidecar
        .claims
        .iter()
        .filter(|row| row["source_locator"] == s.locator && row["origin_space"] == s.origin_space);
    let row = claims.next().ok_or(MissingSelection)?;
    if claims.next().is_some()
        || !matches!(
            row["reflexion"].as_str(),
            Some("DIVERGENCE" | "CONVERGENCE" | "GHOST_DOC" | "UNDOCUMENTED_CODE")
        )
        || !(row["observed_behavior"] == s.answer
            || row["observation"]["documented_output"] == s.answer
            || (row["proposed"]["status"] == "spec/void" && s.answer == "retire"))
    {
        return Err(MissingSelection);
    }
    Ok(s.answer.clone())
}
pub(super) fn selected_row(choice: &Selected, report: &Diagnosis) -> Result<Value> {
    let preview = report
        .domains
        .iter()
        .filter_map(|r| r.adopt_preview.as_ref())
        .find(|r| r.cohort == choice.domain)
        .ok_or(MissingSelection)?;
    let answer = selected_behavior(preview, Some(&choice.selection))?;
    let claim = preview
        .claims
        .iter()
        .find(|r| r["source_locator"] == choice.selection.locator)
        .ok_or(MissingSelection)?;
    let mut row = claim["proposed"].clone();
    if row.is_null()
        && claim["reflexion"] == "DIVERGENCE"
        && claim["observation"]["proposed"].is_null()
    {
        row = json!({"status":"spec/done","requires":"implementation,verification"});
    }
    if !row.is_object() || (row["status"] == "spec/void") != (answer == "retire") {
        return Err(InvalidState);
    }
    let (_, key) = choice.target.split_once('#').ok_or(MissingSelection)?;
    if key.is_empty()
        || !key.starts_with(|c: char| c.is_ascii_alphabetic())
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(MissingSelection);
    }
    let (source, _) = choice
        .selection
        .locator
        .rsplit_once(":L")
        .ok_or(MissingSelection)?;
    row["source_path"] = json!(source);
    row["source_sha256"] = claim["evidence_sha256"].clone();
    row["title"] = claim["claim"].clone();
    row["target"] = json!(choice.target);
    row["paragraphs"] = json!([format!(
        "{}: {}. {}",
        claim["observation"]["input"].as_str().ok_or(InvalidState)?,
        answer,
        choice.selection.rationale
    )]);
    row["answer"] = json!(answer);
    row["cohort"] = json!(choice.domain);
    row["sidecar"] = json!({"schema":1,"cohort":choice.domain,"subject_revision":preview.subject_revision,"claims":[claim],"outcome":preview.outcome});
    Ok(row)
}

#[path = "adopt_work.rs"]
mod work_record;
pub(crate) use work_record::work;
#[path = "adopt_build.rs"]
mod build_record;
pub(crate) use build_record::{build, verify_build};
