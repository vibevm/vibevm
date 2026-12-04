//! Destructive-change evidence. A valid reader comparison is not release approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE");
mod cohort;
pub mod fold;
mod material;
#[cfg(test)]
mod predicate_tests;
mod predicates;
pub mod readers;
pub mod release;
pub mod skeptic;
pub mod witness;
use crate::{
    error::WorkflowErrorCode::{self, InvalidState},
    gates::Destination,
    portable::Bundle,
    state::{Workflow, sha256},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use vibe_requirements::change::{
    FoldOutcome, apply_fold, plan_fold, read_change_model, read_documents, replay::GitTree,
};
use vibe_safefs::Project;
#[allow(clippy::too_many_arguments)]
fn cold_review(
    p: &Project,
    m: &crate::decision::EffectManifest,
    e: &material::DeslopEffect,
    c: &release::Captures,
    packet: &[u8],
    r: &skeptic::Review,
    trust: &crate::trust::TrustStore,
    blobs: &Bundle,
) -> R<()> {
    use skeptic::*;
    let body: Value = safe(serde_json::from_slice(packet))?;
    let get = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(WorkflowErrorCode::SkepticRequired)
    };
    let candidate = safe(p.identity_token())?;
    let candidate_bytes = c.candidate.as_slice();
    material::path(&r.surviving_guard)?;
    let guard =
        safe(p.read_source_bytes(&r.surviving_guard))?.ok_or(WorkflowErrorCode::SkepticRequired)?;
    let text = safe(std::str::from_utf8(&guard))?;
    let image = |h: Option<&String>| {
        h.map(|s| safe(std::str::from_utf8(blobs.get(s).ok_or(InvalidState)?)))
            .transpose()
    };
    let mut files = BTreeMap::new();
    for row in &e.fold.files {
        let after = image(row.after.as_ref())?;
        files.insert(
            row.path.as_str(),
            Images {
                before: image(row.before.as_ref())?,
                folded: after,
                after,
                protected: true,
            },
        );
    }
    for row in &e.cleanup {
        let before = image(row.before.as_ref())?;
        files.insert(
            row.path.as_str(),
            Images {
                before,
                folded: before,
                after: image(row.after.as_ref())?,
                protected: true,
            },
        );
    }
    files.entry(&r.surviving_guard).or_insert(Images {
        before: Some(text),
        folded: Some(text),
        after: Some(text),
        protected: true,
    });
    let [probe] = body["probes"].as_array().ok_or(InvalidState)?.as_slice() else {
        return Err(WorkflowErrorCode::SkepticRequired);
    };
    let fields = [
        "name",
        "command",
        "finding",
        "input",
        "guard",
        "guard_sha256",
        "intended",
        "counterexample",
        "final_result",
    ]
    .map(|key| get(probe, key))
    .into_iter()
    .collect::<R<Vec<_>>>()?;
    let probe = Probe {
        name: &fields[0],
        command: &fields[1],
        finding: &fields[2],
        input: &fields[3],
        guard: &fields[4],
        guard_sha256: &fields[5],
        intended: &fields[6],
        counterexample: &fields[7],
        final_result: &fields[8],
        verifier_signature: &c.observation,
    };
    let fold = safe(String::from_utf8(fold::raw_diff(&e.fold.files, blobs)?))?;
    let cleanup = safe(String::from_utf8(fold::raw_diff(&e.cleanup, blobs)?))?;
    let area = e.write_area.iter().map(String::as_str).collect::<Vec<_>>();
    let strings = |key: &str| safe(serde_json::from_value::<Vec<String>>(body[key].clone()));
    let callers = strings("callers")?;
    let edges = strings("local_edges")?;
    let h = HeldEffect {
        project: &candidate,
        base: &m.base_revision,
        step: release::APPLY,
        candidate: candidate_bytes,
        intent: &m.gate_reason,
        members: e
            .members
            .iter()
            .map(|x| (x.id.as_str(), x.disposition))
            .collect(),
        write_area: &area,
        fold_diff: &fold,
        cleanup_diff: &cleanup,
        files,
        callers: &callers.iter().map(String::as_str).collect::<Vec<_>>(),
        local_edges: &edges.iter().map(String::as_str).collect::<Vec<_>>(),
        unknown_consumers: &["unknown"],
        probes: std::slice::from_ref(&probe),
        author: Author {
            principal: &c.author,
            session: &c.author_session,
            public_key_hex: &c.author_key,
            owner_signature: &c.author_capture,
        },
    };
    require(
        c.reviewer == r.principal
            && c.reviewer_session == r.session
            && m.tests
                .iter()
                .any(|t| t.path == r.surviving_guard && t.sha256 == fields[5]),
    )?;
    require_clearance(trust, &h, Some((packet, r)))
}
pub(crate) const ACK: &str =
    r#"{"schema":1,"kind":"deslop-candidate","material":"materials/candidate.json"}"#;
type R<T> = Result<T, WorkflowErrorCode>;
fn require(b: bool) -> R<()> {
    b.then_some(()).ok_or(InvalidState)
}
fn safe<T, E>(v: Result<T, E>) -> R<T> {
    v.map_err(|_| InvalidState)
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Stage {
    fn new() -> R<Self> {
        let mut r = [0; 16];
        safe(ring::rand::SecureRandom::fill(
            &ring::rand::SystemRandom::new(),
            &mut r,
        ))?;
        let path = std::env::temp_dir().join(format!("vibe-cohort-{}", sha256(&r)));
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        safe(b.create(&path))?;
        Ok(Self(path))
    }
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE"
)]
pub(crate) fn inspect(
    p: &Project,
    d: Destination<'_>,
    path: Option<&str>,
    w: &Workflow,
    ack: &[u8],
    bundle: &mut Bundle,
) -> R<Vec<String>> {
    require(
        safe(serde_json::from_slice::<Value>(ack))? == safe(serde_json::from_str::<Value>(ACK))?,
    )?;
    let (store, root) = match d {
        Destination::Custom(s) => (s, w.session_id.as_str()),
        _ => (p, path.ok_or(InvalidState)?),
    };
    let (e, blobs) = material::load(p, store, root, w, bundle)?;
    let files = &e.fold.files;
    let outside: Vec<_> = files
        .iter()
        .chain(&e.cleanup)
        .filter(|r| {
            !e.write_area
                .iter()
                .any(|a| Path::new(&r.path).starts_with(a))
        })
        .map(|r| r.path.clone())
        .collect();
    if !outside.is_empty() {
        return Ok(outside);
    }
    let stage = Stage::new()?;
    let image = safe(Project::open(&stage.0))?;
    let prefix = safe(
        crate::portable::git(p.root_path())
            .args(["rev-parse", "--show-prefix"])
            .output(),
    )?;
    require(prefix.status.success())?;
    let prefix = safe(std::str::from_utf8(&prefix.stdout))?.trim_end_matches(['\n', '\r', '/']);
    let tree = safe(GitTree::freeze(p.root_path(), &w.base_revision))?;
    super::bridge::fold::compare(p, &w.base_revision, &[], path, &w.session_id)
        .map_err(|e| e.code)?;
    let mut sources = BTreeSet::new();
    for (repo_path, _) in safe(tree.entries_under(prefix))? {
        let name = if prefix.is_empty() {
            repo_path
        } else {
            repo_path
                .strip_prefix(prefix)
                .and_then(|s| s.strip_prefix('/'))
                .ok_or(InvalidState)?
        };
        material::path(name)?;
        let bytes = safe(tree.bytes(repo_path))?.ok_or(InvalidState)?;
        require(safe(p.read_source_bytes(name))?.as_ref() == Some(&bytes))?;
        safe(image.write_atomic(name, &bytes))?;
        sources.insert(name.to_owned());
    }
    let selected = safe(vibe_workspace::Workspace::discover_selected(&stage.0))?;
    let model = safe(read_change_model(&selected, &e.fold.change))?;
    let docs = safe(read_documents(&selected, &model))?;
    let capture = |sources: &BTreeSet<String>| {
        let mut index = cohort::inventory(&image, &docs, model.manifest.coordinate(), sources)?;
        // An unpublished, unaddressed document has no section row to account for its loss.
        for file in sources {
            let Some(doc) = cohort::document(file) else {
                continue;
            };
            let prefix = format!("spec://{}/{doc}#", model.manifest.coordinate());
            if !index.keys().any(|id| id.starts_with(&prefix)) {
                let bytes = safe(image.read_source_bytes(file))?.ok_or(InvalidState)?;
                let draft = json!({"kind":"unaddressed","live":true,"body":sha256(&bytes)});
                index.insert(file.clone(), draft);
            }
        }
        Ok::<_, WorkflowErrorCode>(index)
    };
    let before = capture(&sources)?;
    let plan = plan_fold(&model, &docs, false);
    require(!files.is_empty())?;
    for r in files {
        require(
            safe(image.read_source_bytes(&r.path))?
                .as_ref()
                .map(|b| sha256(b))
                == r.before,
        )?;
    }
    let selections = e
        .members
        .iter()
        .map(|m| (m.id.clone(), (m.disposition, m.successor.clone())))
        .collect();
    fold::check_pinned(&model, &docs, &plan, &selections, fold::FoldPhase::Intake)?;
    let applied = safe(apply_fold(&selected, &model, &docs, plan))?;
    require(
        applied.outcome == FoldOutcome::Applied
            && applied.files.into_iter().collect::<BTreeSet<_>>()
                == files.iter().map(|r| r.path.clone()).collect(),
    )?;
    for r in files {
        require(
            safe(image.read_source_bytes(&r.path))?
                .as_ref()
                .map(|b| sha256(b))
                == r.after,
        )?;
    }
    let folded = capture(&sources)?;
    for r in &e.cleanup {
        require(
            (r.path.ends_with(".rs") || cohort::document(&r.path).is_some())
                && safe(image.read_source_bytes(&r.path))?
                    .as_ref()
                    .map(|b| sha256(b))
                    == r.before,
        )?;
        if let Some(h) = &r.after {
            safe(image.write_atomic(&r.path, blobs.get(h).ok_or(InvalidState)?))?;
            sources.insert(r.path.clone());
        } else {
            require(safe(image.remove_file(&r.path))?)?;
            sources.remove(&r.path);
        }
    }
    let after = capture(&sources)?;
    let mut missing = cohort::missing(&e, &before, &folded, &after);
    let retired = |id: &str| {
        before.get(id).is_some_and(|v| v["live"] == true)
            && after.get(id).is_none_or(|v| v["live"] != true)
    };
    for (symbol, row) in &after {
        if let Some(edges) = row["edges"].as_array()
            && edges.iter().filter_map(|e| e[1].as_str()).any(retired)
        {
            missing.push(symbol.clone());
        }
    }
    missing.sort();
    missing.dedup();
    for (name, rows) in [("fold", files), ("cleanup", &e.cleanup)] {
        let diff = fold::raw_diff(rows, &blobs)?;
        bundle.insert(format!("evidence/deslop/{name}.diff"), diff);
    }
    let indices = [&before, &folded, &after];
    let inventory = safe(serde_json::to_vec(&indices))?;
    let inventory_hash = sha256(&inventory);
    let raw = bundle
        .get("evidence/deslop/candidate.json")
        .ok_or(InvalidState)?;
    let signed: Value = safe(serde_json::from_slice(raw))?;
    let binding = json!({"project":safe(p.identity_token())?,"base":w.base_revision,"step":w.step_id,"cohort":inventory_hash,"fold":signed["fold"],"cleanup":signed["cleanup"]});
    let trust = crate::trust::TrustStore::load()?;
    let mut decisions = BTreeMap::new();
    for member in &e.members {
        let decision = predicates::classify(member, indices, &blobs, &binding, &trust);
        if decision["eligible"] == true {
            missing.retain(|id| id != &member.id);
        }
        decisions.insert(&member.id, decision);
    }
    if !missing.is_empty() || decisions.values().any(|d| d["eligible"] != true) {
        for d in decisions.values_mut() {
            d["eligible"] = false.into();
        }
    }
    let record = safe(serde_json::to_vec(&decisions))?;
    bundle.insert("evidence/deslop/classification.json".into(), record);
    bundle.insert("evidence/deslop/inventory.json".into(), inventory);
    Ok(missing)
}
