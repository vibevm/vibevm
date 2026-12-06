//! Selected-change observations. None of these predicates issues a step or grants approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

use vibe_core::manifest::change::CLOSURE_FILE;
use vibe_dialect::process::gates::GateStatus;
use vibe_requirements::{
    change::{Freshness, OperationOutcome, read_dialect_changes, review::review_change},
    process::ArtifactState,
};
use vibe_safefs::Project;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::Workspace;

pub mod area;
mod observe;
pub(crate) mod recipe;
use crate::tracks::import_dialect::promotion;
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
    let (id, source, digest) = if matches!(w.track, WorkflowTrack::Import | WorkflowTrack::Adopt) {
        let row = &c.evidence["row"];
        (
            "selected-mapping",
            row["source_path"].as_str().ok_or(InvalidState)?,
            row["source_sha256"].as_str().ok_or(InvalidState)?,
        )
    } else {
        ("consumer-manifest", "vibe.toml", c.manifest.as_str())
    };
    let mut candidate = json!({"schema":1,"candidates":[{"id":id,"source_path":source,"candidate_sha256": digest,"evidence_refs":[{"path":CURSOR,"subject_revision":w.base_revision}]}]});
    if matches!(w.track, WorkflowTrack::Adopt | WorkflowTrack::Deslop) {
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
pub(crate) fn issue(w: &mut Workflow, step: &str, body: String, area: Vec<String>, expected: &str) {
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
    start_selected(store, req, None)
}
/// Start import only after authenticating the supplied checkout-bound request.
pub fn start_selected(
    store: &Store,
    req: &MutationRequest,
    file: Option<&str>,
) -> Transition<Value> {
    let Operation::Start {
        track,
        control_level,
        ..
    } = req.op
    else {
        return Err(InvalidState.into());
    };
    let import = match track {
        WorkflowTrack::Import | WorkflowTrack::Adopt => Some(promotion::Import::select(
            store.consumer(),
            track,
            file.ok_or(MissingSelection)?,
        )?),
        WorkflowTrack::Bridge | WorkflowTrack::Deslop | WorkflowTrack::Upgrade
            if file.is_none() =>
        {
            None
        }
        _ => return Err(UnsupportedTrack.into()),
    };
    if import.is_some()
        && !matches!(
            req.op,
            Operation::Start {
                storage: StorageKind::Private,
                ..
            }
        )
    {
        return Err(UnsafePath.into());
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
            if let Some(choice) = &import {
                choice.begin(p, &mut w)?;
            } else {
                recipe::offer_inventory(p, &mut w)?;
            }
        }
        let c = Cursor {
            runs: vec![],
            snapshot: area::SourceSnapshot::capture(p, &req.session_id, path.as_deref())?,
            change: None,
            approval: None,
            evidence: serde_json::to_value(&import).map_err(|_| InvalidState)?,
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
        ..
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
        let b = b.ok_or(SessionNotFound)?;
        let mut w: Workflow = toml::from_str(&text(b, "workflow.toml")?).map_err(|_| InvalidState)?;
        if w.track != WorkflowTrack::Upgrade {return crate::exec::record_frontier_step(b, req, observed, advance(store, req, b, evidence, today, None)?);}
        let mut c: Cursor = decode(b.get(CURSOR).ok_or(InvalidState)?)?;
        if c.change.is_some() {return crate::exec::record_frontier_step(b, req, observed, advance(store, req, b, evidence, today, None)?);}
        let p = store.consumer();
        let (_, path) = store.frontier_placement(req)?;
        let snapshot = area::SourceSnapshot::capture(p, &req.session_id, path.as_deref())?;
        c.snapshot.check_write_area(&snapshot, &w.prompt.as_ref().ok_or(StalePredecessor)?.write_area)?;
        let input = decode(evidence.ok_or(PrerequisiteMissing)?)?;
        let mut next_bundle = b.clone();
        match crate::tracks::upgrade::advance(local.ok_or(PrerequisiteMissing)?, p, &w.step_id, &mut c.evidence, &input)? {
            Some((name, body, area)) => issue(&mut w, &name, body, area, "Review with {review: SHA256 of plan JSON}, or return the verified effect evidence."),
            None if w.step_id == "semantic-review" => {
                let selected = &c.evidence["input"]["semantic_fold"];
                c.change = recipe::select(p, &req.session_id, "inspect", &json!({"change_id":selected}))?;
                let (dest, _) = store.frontier_placement(req)?;
                w.base_revision = recipe::gate(p, req, dest, "owner").observe()?.manifest().base_revision.clone();
                recipe::evaluate(store, req, &mut next_bundle, &mut w, &mut c, &input, today, None)?;
            }
            None => {w.outcome = StepOutcome::Completed; w.prompt = None;}
        }
        c.snapshot = snapshot;
        c.manifest = recipe::file_hash(p, "vibe.toml")?;
        crate::exec::record_frontier_step(b, req, observed, save(next_bundle, &w, &c)?)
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
pub(crate) fn deslop_transition(
    store: &Store,
    req: &MutationRequest,
    b: &Bundle,
    w: &mut Workflow,
    today: &str,
    proof: Option<&[u8]>,
    managed: bool,
) -> Transition<(Bundle, Value)> {
    let mut c: Cursor = decode(b.get(CURSOR).ok_or(InvalidState)?)?;
    let mut b = b.clone();
    let (dest, path) = store.frontier_placement(req)?;
    let p = store.consumer();
    let snapshot = || area::SourceSnapshot::capture(p, &req.session_id, path.as_deref());
    let mut area = w
        .prompt
        .as_ref()
        .ok_or(StalePredecessor)?
        .write_area
        .clone();
    if let Some(h) = &c.approval {
        let m: crate::decision::EffectManifest = decode(
            b.get(&format!("effects/{h}/effect_manifest.json"))
                .ok_or(InvalidState)?,
        )?;
        area.extend(m.tests.iter().map(|t| t.path.clone()));
        // A changed delta or payload is stale authority, not a permitted external write.
        let current = snapshot()?;
        if c.snapshot.check_write_area(&current, &area).is_err() {
            area.push(recipe::dir(m.selection.as_deref().ok_or(InvalidState)?));
            c.snapshot.check_write_area(&current, &area)?;
            return Err(StaleApproval.into());
        }
    }
    c.snapshot.check_write_area(&snapshot()?, &area)?;
    let base = recipe::gate(p, req, dest, "inspect")
        .observe()?
        .manifest()
        .clone();
    crate::tracks::deslop::release::advance(
        store,
        req,
        w,
        &mut b,
        &mut c.approval,
        base,
        today,
        proof,
        managed,
    )?;
    let after = snapshot()?;
    c.snapshot.check_write_area(&after, &area)?;
    c.snapshot = after;
    save(b, w, &c)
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
        if w.step_id != "deslop-semantic" {
            return deslop_transition(store, req, b, &mut w, today, proof, false);
        }
        let c: Cursor = decode(b.get(CURSOR).ok_or(InvalidState)?)?;
        let (dest, path) = store.frontier_placement(req)?;
        let p = store.consumer();
        c.snapshot.check_write_area(
            &area::SourceSnapshot::capture(p, &w.session_id, path.as_deref())?,
            &[],
        )?;
        let base = recipe::gate(p, req, dest, "inspect").observe()?;
        if proof.is_some() || w.base_revision != base.manifest().base_revision {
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
    if !matches!(
        w.track,
        WorkflowTrack::Bridge
            | WorkflowTrack::Upgrade
            | WorkflowTrack::Import
            | WorkflowTrack::Adopt
    ) {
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
    if matches!(w.track, WorkflowTrack::Import | WorkflowTrack::Adopt) {
        let choice: promotion::Import =
            serde_json::from_value(c.evidence.clone()).map_err(|_| InvalidState)?;
        let mut b = b.clone();
        let allowed = prompt.write_area.clone();
        let stage = w.track == WorkflowTrack::Adopt && w.step_id == "create-import";
        if stage {
            c.snapshot.check_write_area(&snapshot, &allowed)?;
        }
        choice.advance(
            p,
            req,
            &mut w,
            &mut c.approval,
            &mut b,
            evidence,
            proof,
            today,
        )?;
        c.snapshot.check_write_area(&snapshot, &allowed)?;
        c.snapshot = if stage {
            let after = area::SourceSnapshot::capture(p, &req.session_id, path.as_deref())?;
            snapshot.check_write_area(&after, &allowed)?;
            after
        } else {
            snapshot
        };
        return save(b, &w, &c);
    }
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
/// Reserved native IDs encode the exact local session; missing local state cannot make one unmanaged.
pub fn is_managed_import(id: &str) -> bool {
    id.strip_prefix(promotion::PREFIX)
        .or_else(|| id.strip_prefix("adopt-wf-"))
        .is_some_and(crate::decision::is_hash)
}
/// Rebuild the managed import effect on precisely the model about to be folded.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE"
)]
pub fn verify_managed_apply(
    project: &Project,
    id: &str,
    model: &vibe_requirements::change::ChangeModel,
    docs: &vibe_requirements::change::DocumentSet,
    evaluation: &vibe_requirements::change::FoldEvaluation,
    plan: bool,
    unpinned: bool,
) -> Transition<()> {
    if !is_managed_import(id) {
        return Ok(());
    }
    let (track, session) = id.split_once('-').ok_or(InvalidState)?;
    let store = Store::new(project);
    let view = store.status(session)?;
    let expected = if plan { "plan-import" } else { "apply-import" };
    if unpinned
        || !view["imported_commit_sha256"].is_null()
        || view["track"] != track
        || view["step_id"] != expected
        || !view["pending_token"].is_null()
    {
        return Err(ApprovalRequired.into());
    }
    let n = view["generation"].as_u64().ok_or(InvalidState)?;
    let dir = format!(".vibe/workflows/{session}/generations/{n}");
    let local = format!(".vibe/workflow-local/{session}");
    let intent: Value = decode(&promotion::read(project, &format!("{local}/intent.json"))?)?;
    let loc: Value = decode(&promotion::read(project, &format!("{local}/locator.json"))?)?;
    let commit: Value = decode(&promotion::read(
        project,
        &format!(".vibe/workflows/{session}/commit.json"),
    )?)?;
    if loc["storage"] != "private"
        || !loc["import"].is_null()
        || intent["locator"] != loc
        || intent["commit"] != commit
        || commit["generation"] != n
        || commit["last_response"]["step_id"] != expected
    {
        return Err(ApprovalRequired.into());
    }
    let member = |name: &str| -> Transition<Vec<u8>> {
        let bytes = promotion::read(project, &format!("{dir}/{name}"))?;
        if intent["files"][name] != sha256(&bytes) {
            return Err(StaleApproval.into());
        }
        Ok(bytes)
    };
    let c: Cursor = decode(&member(CURSOR)?)?;
    let choice: promotion::Import = serde_json::from_value(c.evidence).map_err(|_| InvalidState)?;
    let w: Workflow =
        toml::from_str(std::str::from_utf8(&member("workflow.toml")?).map_err(|_| InvalidState)?)
            .map_err(|_| InvalidState)?;
    if w.step_id != expected
        || w.session_id != session
        || json!(w.track) != track
        || w.base_revision != choice.base
    {
        return Err(StaleApproval.into());
    }
    if w.track == WorkflowTrack::Adopt {
        c.snapshot.check_write_area(
            &area::SourceSnapshot::capture(
                project,
                session,
                Some(&format!(".vibe/workflows/{session}")),
            )?,
            &[],
        )?;
        let runs = member("evidence/adopt-build.json")?;
        crate::tracks::adopt::verify_build(&choice, project, &decode(&runs)?)?;
    }
    let effect = choice
        .effect(project, &w, model, docs, evaluation)
        .map_err(|_| StaleApproval)?;
    let digest = effect.digest()?;
    if c.approval.as_ref() != Some(&digest)
        || effect.canonical_bytes()? != member(&format!("effects/{digest}/effect_manifest.json"))?
    {
        return Err(StaleApproval.into());
    }
    let receipt: crate::decision::Receipt =
        decode(&member(&format!("effects/{digest}/receipt.json"))?)?;
    let proof = receipt.proof.as_ref().map(canonical).transpose()?;
    if recipe::receipt(&w, &effect, proof.as_deref())? != receipt || store.status(session)? != view
    {
        return Err(ApprovalRequired.into());
    }
    Ok(())
}
pub use observe::{Blocked, Observation, RunWitness, TestSelection, observe, observe_held};
