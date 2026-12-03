//! Selected-change observations. None of these predicates issues a step or grants approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

use std::{fmt::Display, path::Path};
use vibe_core::manifest::change::{CHANGES_DIR, CLOSURE_FILE};
use vibe_dialect::process::gates::GateStatus;
use vibe_requirements::{
    change::{
        Freshness, Named, OperationOutcome, WritablePreview, read_dialect_changes, resolve,
        review::{ChangeReviewReport, review_change},
    },
    process::{ArtifactState, ProcessStatus, process_status},
};
use vibe_safefs::Project;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::{SelectedWorkspace, Workspace};

pub mod area;
mod observe;
mod recipe;
#[cfg(test)]
mod tests;
use crate::{
    error::{WorkflowErrorCode::*, WorkflowRefusal},
    model::*,
    portable::Bundle,
    prompt::StepPrompt,
    state::{MutationRequest, NextAction, Operation, Store, Workflow, canonical, sha256},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
type Transition<T> = Result<T, WorkflowRefusal>;
const CURSOR: &str = "evidence/frontier.json";
#[derive(Serialize, Deserialize)]
struct Cursor {
    runs: Vec<Value>,
    manifest: String,
    snapshot: area::SourceSnapshot,
    change: Option<String>,
    approval: Option<String>,
    evidence: Value,
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Transition<T> {
    serde_json::from_slice(bytes).map_err(|_| InvalidState.into())
}
fn text(b: &Bundle, key: &str) -> Transition<String> {
    String::from_utf8(b.get(key).ok_or(InvalidState)?.clone()).map_err(|_| InvalidState.into())
}
fn save(mut b: Bundle, w: &Workflow, c: &Cursor) -> Transition<(Bundle, Value)> {
    b.insert(CURSOR.into(), canonical(c)?);
    b.insert(
        "workflow.toml".into(),
        toml::to_string(w).map_err(|_| InvalidState)?.into_bytes(),
    );
    let candidate = json!({"schema":1,"candidates":[{"id":"consumer-manifest","source_path":"vibe.toml","candidate_sha256": c.manifest,"evidence_refs":[{"path":CURSOR,"subject_revision":w.base_revision}]}]});
    let mut candidate = candidate;
    if w.track == WorkflowTrack::Deslop {
        candidate["candidates"][0]["evidence_refs"] = json!(
            b.keys()
                .filter(|k| k.starts_with("evidence/"))
                .map(|k| json!({"path":k,"subject_revision":w.base_revision}))
                .collect::<Vec<_>>()
        );
    }
    b.insert(
        "candidates.toml".into(),
        toml::to_string(&candidate)
            .map_err(|_| InvalidState)?
            .into_bytes(),
    );
    Ok((
        b,
        json!({"session_id":w.session_id,"step_id":w.step_id,"outcome":w.outcome,"prompt":w.prompt}),
    ))
}
fn issue(w: &mut Workflow, step: &str, body: String, area: Vec<String>, expected: &str) {
    if w.step_id != step {
        w.predecessor_step_id = (!w.step_id.is_empty()).then(|| w.step_id.clone());
        w.step_id = step.into();
        w.repair_history.clear();
    }
    w.outcome = StepOutcome::IssuePrompt;
    w.prompt = Some(StepPrompt {
        session_id: w.session_id.clone(),
        step_id: w.step_id.clone(),
        predecessor_step_id: w.predecessor_step_id.clone(),
        title: step.into(),
        body,
        read_files: vec!["vibe.toml".into()],
        write_area: area,
        expected_evidence: vec![expected.into()],
        gate_class: GateClass::Routine,
    });
}
/// Create or replay the generic bridge's first read-only instruction.
/// ```
/// let _ = vibe_workflow::frontier::start;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub fn start(store: &Store, req: &MutationRequest) -> Transition<Value> {
    let Operation::Start {
        track,
        control_level,
        ..
    } = req.op
    else {
        return Err(InvalidState.into());
    };
    if !matches!(
        track,
        WorkflowTrack::Bridge | WorkflowTrack::Deslop | WorkflowTrack::Upgrade
    ) {
        return Err(UnsupportedTrack.into());
    }
    store.transact(req, 0, None, |_| {
        let p = store.consumer();
        let (destination, path) = store.frontier_placement(req)?;
        let initial = recipe::gate(p, req, destination, "inspect").observe()?;
        let base_revision = initial.manifest().base_revision.clone();
        let mut w = Workflow {
            schema: 1,
            session_id: req.session_id.clone(),
            track,
            control_level,
            step_id: String::new(),
            predecessor_step_id: None,
            base_revision,
            outcome: StepOutcome::IssuePrompt,
            prompt: None,
            repair_history: vec![],
            max_retries: 3,
        };
        if track == WorkflowTrack::Deslop {
            issue(&mut w, "deslop-semantic", "Stage signed cohort material in this session's materials directory. Do not edit the consumer.".into(), vec![], crate::tracks::deslop::ACK);
        } else if track == WorkflowTrack::Upgrade {
            recipe::file_hash(p, "vibe.lock")?;
            issue(&mut w, "upgrade-select", "Select an installed coordinate, exact target, project-local registry and optional authored manifest migrations. Planning is read-only.".into(), vec![], r#"{"coordinate":"group/name","target":"version","registry":"vibevm/vibepacks"}"#);
        } else {
            issue(
                &mut w,
                "inspect",
                "Inspect vibe.toml and select an existing open native change, or null if none exists."
                    .into(),
                vec![],
                r#"{"change_id":null} or {"change_id":"<native-id>"}"#,
            );
            recipe::offer_inventory(p, &mut w)?;
        }
        let c = Cursor {
            runs: vec![],
            snapshot: area::SourceSnapshot::capture(p, &req.session_id, path.as_deref())?,
            change: None,
            approval: None,
            evidence: Value::Null,
            manifest: recipe::file_hash(p, "vibe.toml")?,
        };
        save(Bundle::new(), &w, &c)
    })
}
/// Read the outstanding frontier without mutation, or acknowledge exactly one issuance.
/// `observed` is the adapter's last store generation, distinct from the issued token;
/// `today` is the local review date. Evidence is hashed before decoding.
/// ```
/// let _ = vibe_workflow::frontier::next;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub fn next(
    store: &Store,
    req: &MutationRequest,
    observed: u64,
    evidence: Option<&[u8]>,
    today: &str,
) -> Transition<Value> {
    next_with_upgrade(store, req, observed, evidence, today, None)
}
/// A local adapter is required for upgrade observations. Portable ACKs carry no grants.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
pub fn next_with_upgrade(
    store: &Store,
    req: &MutationRequest,
    observed: u64,
    evidence: Option<&[u8]>,
    today: &str,
    local: Option<&dyn crate::tracks::upgrade::LocalUpgrade>,
) -> Transition<Value> {
    let Operation::Next {
        action,
        evidence_sha256,
        selections,
    } = &req.op
    else {
        return Err(InvalidState.into());
    };
    req.canonical_bytes()?;
    if matches!(action, NextAction::Issue) {
        return store.status(&req.session_id);
    }
    if evidence.map(sha256) != *evidence_sha256 || !selections.is_empty() {
        return Err(InvalidState.into());
    }
    let response = store.transact(req, observed, None, |b| {
        let b=b.ok_or(SessionNotFound)?;
        let mut w: Workflow=toml::from_str(&text(b, "workflow.toml")?).map_err(|_|InvalidState)?;
        if w.track != WorkflowTrack::Upgrade {return advance(store,req,b,evidence,today,None)}
        let mut c:Cursor=decode(b.get(CURSOR).ok_or(InvalidState)?)?;
        if c.change.is_some() {return advance(store,req,b,evidence,today,None)}
        let p=store.consumer();
        let (_,path)=store.frontier_placement(req)?;
        let snapshot=area::SourceSnapshot::capture(p,&req.session_id,path.as_deref())?;
        c.snapshot.check_write_area(&snapshot,&w.prompt.as_ref().ok_or(StalePredecessor)?.write_area)?;
        let input=decode(evidence.ok_or(PrerequisiteMissing)?)?;
        let mut next_bundle=b.clone();
        match crate::tracks::upgrade::advance(local.ok_or(PrerequisiteMissing)?,p,&w.step_id,&mut c.evidence,&input)? {
            Some((name,body,area)) => issue(&mut w,&name,body,area,"Review with {review: SHA256 of plan JSON}, or return the verified effect evidence."),
            None if w.step_id=="semantic-review" => {
                let selected=&c.evidence["input"]["semantic_fold"];
                c.change=recipe::select(p,&req.session_id,"inspect",&json!({"change_id":selected}))?;
                let (dest,_) = store.frontier_placement(req)?;
                w.base_revision=recipe::gate(p,req,dest,"owner").observe()?.manifest().base_revision.clone();
                recipe::evaluate(store,req,&mut next_bundle,&mut w,&mut c,&input,today,None)?;
            }
            None => {w.outcome=StepOutcome::Completed;w.prompt=None;}
        }
        c.snapshot=snapshot;
        c.manifest=recipe::file_hash(p,"vibe.toml")?;
        save(next_bundle,&w,&c)
    })?;
    Ok(recipe::render(response))
}
/// Verify a detached owner proof and commit the resulting frontier, or consume a publication preview.
/// ```
/// let _ = vibe_workflow::frontier::submit_decision;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub fn submit_decision(
    store: &Store,
    req: &MutationRequest,
    observed: u64,
    proof: &[u8],
    today: &str,
) -> Transition<Value> {
    let Operation::Decide {
        pending_token,
        proof_sha256,
        ..
    } = &req.op
    else {
        return Err(InvalidState.into());
    };
    if *proof_sha256 != sha256(proof) {
        return Err(ApprovalRequired.into());
    }
    if pending_token.is_some() {
        store.decide_pending(req, observed, proof)
    } else {
        store
            .owner_transition(req, observed, proof, today)
            .map(recipe::render)
    }
}
pub(crate) fn advance(
    store: &Store,
    req: &MutationRequest,
    b: &Bundle,
    evidence: Option<&[u8]>,
    today: &str,
    proof: Option<&[u8]>,
) -> Transition<(Bundle, Value)> {
    let mut w: Workflow = toml::from_str(&text(b, "workflow.toml")?).map_err(|_| InvalidState)?;
    if w.track == WorkflowTrack::Deslop {
        let c: Cursor = decode(b.get(CURSOR).ok_or(InvalidState)?)?;
        let (dest, path) = store.frontier_placement(req)?;
        let p = store.consumer();
        c.snapshot.check_write_area(
            &area::SourceSnapshot::capture(p, &w.session_id, path.as_deref())?,
            &[],
        )?;
        let base = recipe::gate(p, req, dest, "inspect").observe()?;
        if proof.is_some()
            || w.base_revision != base.manifest().base_revision
            || w.step_id != "deslop-semantic"
        {
            return Err(StalePredecessor.into());
        }
        let mut b = b.clone();
        let missing = crate::tracks::deslop::inspect(
            p,
            dest,
            path.as_deref(),
            &w,
            evidence.ok_or(InvalidState)?,
            &mut b,
        )?;
        if missing.is_empty() {
            issue(
                &mut w,
                "classify-cohort",
                "Classify the accounted cohort. Do not apply any edits.".into(),
                vec![],
                "classification",
            );
        } else {
            w.outcome = StepOutcome::RepairNeeded;
            w.prompt.as_mut().ok_or(InvalidState)?.body = format!(
                "Supply disposition or revise proposal: {}",
                missing.join(", ")
            );
        }
        let (b, mut view) = save(b, &w, &c)?;
        view["missing_input"] = json!(missing);
        return Ok((b, view));
    }
    if !matches!(w.track, WorkflowTrack::Bridge | WorkflowTrack::Upgrade) {
        return Err(UnsupportedTrack.into());
    }
    if proof.is_some() && w.outcome != StepOutcome::AwaitingOwner {
        return Err(ApprovalRequired.into());
    }
    let mut c: Cursor = decode(b.get(CURSOR).ok_or(InvalidState)?)?;
    if w.track == WorkflowTrack::Upgrade && c.change.is_none() {
        return Err(ApprovalRequired.into());
    }
    let p = store.consumer();
    let (dest, path) = store.frontier_placement(req)?;
    let snapshot = area::SourceSnapshot::capture(p, &req.session_id, path.as_deref())?;
    let prompt = w.prompt.as_ref().ok_or(StalePredecessor)?;
    let material = recipe::gate(p, req, dest, "inspect").observe()?;
    w.base_revision = material.manifest().base_revision.clone();
    let checked = c.snapshot.check_write_area(&snapshot, &prompt.write_area);
    if c.approval.is_none() {
        checked.clone()?
    }
    let mut b = b.clone();
    let input: Value = evidence.map(decode).transpose()?.unwrap_or(Value::Null);
    if w.track == WorkflowTrack::Bridge
        && !recipe::enrollment(store, req, &mut b, &mut w, &mut c, &input, proof)?
        && matches!(w.step_id.as_str(), "inspect" | "create-change")
    {
        let id = recipe::select(p, &req.session_id, &w.step_id, &input)?;
        if id.is_none() {
            let name = recipe::name(&req.session_id);
            let dir = recipe::dir(&name);
            issue(
                &mut w,
                "create-change",
                format!("Create the native change {name} in {dir}/ only."),
                vec![dir],
                &json!({"change_id":name}).to_string(),
            );
        }
        c.change = id;
    }
    if c.change.is_some() {
        recipe::evaluate(store, req, &mut b, &mut w, &mut c, &input, today, proof)?
    }
    checked?;
    c.snapshot = snapshot;
    if w.track != WorkflowTrack::Upgrade {
        c.evidence = input;
    }
    c.manifest = recipe::file_hash(p, "vibe.toml")?;
    save(b, &w, &c)
}
pub use observe::{RunWitness, TestSelection};

/// Absence of a prerequisite is different from evidence that fails its predicate.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub enum Blocked {
    #[error(
        "missing prerequisite: {0} (spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER); supply the missing input"
    )]
    Missing(String),
    #[error(
        "evidence failed: {0} (spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER); repair the selected evidence"
    )]
    Failed(String),
}
fn missing(detail: impl Display) -> Blocked {
    Blocked::Missing(detail.to_string())
}
fn failed(detail: impl Display) -> Blocked {
    Blocked::Failed(detail.to_string())
}

/// Reports from the selected consumer, retained in declaration order.
pub struct Observation {
    selected: SelectedWorkspace,
    process: ProcessStatus,
    review: ChangeReviewReport,
}

/// Before selection, do not discover a project or synthesize a process. For a named
/// change, resolve the open declaration before querying its actual selected process.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub fn observe(
    project: &Path,
    change: Option<&str>,
    actual_target: &str,
    today: &str,
) -> Result<Option<Observation>, Blocked> {
    let Some(id) = change else { return Ok(None) };
    let root = std::path::absolute(project).map_err(missing)?;
    let project = Project::open(&root).map_err(missing)?;
    observe_held(&project, id, actual_target, today).map(Some)
}

/// Observe the named change without deriving filesystem authority from its path.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
pub fn observe_held(
    project: &Project,
    id: &str,
    actual_target: &str,
    today: &str,
) -> Result<Observation, Blocked> {
    if !project.original_ancestry_matches() {
        return Err(missing(UnsafePath));
    }
    let selected = Workspace::discover_selected(project.root_path()).map_err(missing)?;
    let available = read_dialect_changes(&selected).map_err(missing)?;
    if let Named::Native(name) = resolve(&available, id).map_err(missing)? {
        if !available.native.iter().any(|n| n == name) {
            return Err(missing(id));
        }
        let closure = vibe_core::layout::current_specs_root()
            .join(CHANGES_DIR)
            .join(name)
            .join(CLOSURE_FILE);
        if project
            .read_source_bytes(&vibe_core::machine_json_path(&closure))
            .map_err(missing)?
            .is_some()
        {
            return Err(missing(format!("closed change {id}")));
        }
    }
    let process = process_status(&selected.selected_root, id, true).map_err(missing)?;
    let review = review_change(
        &selected,
        id,
        Some(actual_target),
        true,
        today,
        &HostTraceCoverage,
    )
    .map_err(missing)?;
    if !project.original_ancestry_matches() {
        return Err(missing(UnsafePath));
    }
    Ok(Observation {
        selected,
        process,
        review,
    })
}

impl Observation {
    pub fn process(&self) -> &ProcessStatus {
        &self.process
    }
    pub fn review(&self) -> &ChangeReviewReport {
        &self.review
    }

    /// Check artifact dependencies, then the required positive observations in their
    /// authored order. A review-recorded observation establishes presence only.
    pub fn prerequisites(&self, required_gates: &[&str]) -> Result<(), Blocked> {
        for artifact in &self.process.artifacts {
            if artifact.state != ArtifactState::Done {
                return Err(missing(artifact.missing.first().unwrap_or(&artifact.id)));
            }
        }
        let gates = self.process.gates.as_deref().unwrap_or_default();
        for gate in gates
            .iter()
            .filter(|g| required_gates.contains(&g.id.as_ref()))
        {
            match gate.status {
                GateStatus::Satisfied => (),
                GateStatus::NotApplicable => return Err(missing(&gate.id)),
                GateStatus::Unsatisfied => return Err(failed(&gate.id)),
            }
        }
        if let Some(id) = required_gates
            .iter()
            .find(|id| !gates.iter().any(|g| g.id == **id))
        {
            return Err(missing(id));
        }
        Ok(())
    }

    /// Fold eligibility is not owner approval. An empty plan is not a fresh operation.
    pub fn fold_ready(&self, subject: &str) -> Result<(), Blocked> {
        let report = &self.review;
        let oid = report
            .target_oid
            .as_deref()
            .ok_or_else(|| missing("target revision"))?;
        if oid != subject {
            return Err(failed("subject revision"));
        }
        if report.operations.is_empty() {
            return Err(missing("review operations"));
        }
        if !report.open_questions.is_empty() {
            return Err(failed("unresolved question"));
        }
        if report.aggregate_freshness != Freshness::Fresh
            || report.writable_preview != WritablePreview::CheckedOk
            || report.operations.iter().any(|op| {
                op.freshness != Freshness::Fresh || op.outcome == OperationOutcome::Refused
            })
        {
            return Err(failed("stale or refused operation"));
        }
        Ok(())
    }
}
