//! The generic bridge selects its evidence from the consumer, not the ACK.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
use super::*;
use crate::{
    decision::EffectAction,
    gates::{Destination, GatePlan, Recipe, RecipeStep},
};
use vibe_requirements::change::{read_change_model, read_documents};
pub(super) fn dir(id: &str) -> String {
    format!("vibevm/vibespecs/changes/{id}")
}
pub(super) fn name(session: &str) -> String {
    format!("chg-{}", &sha256(session.as_bytes())[..32])
}
pub(super) fn file_hash(p: &Project, path: &str) -> Transition<String> {
    p.read_source_bytes(path)
        .map_err(|_| UnsafePath)?
        .as_deref()
        .map(sha256)
        .ok_or(PrerequisiteMissing.into())
}
pub(super) fn gate<'a>(
    p: &'a Project,
    r: &MutationRequest,
    d: Destination<'a>,
    step: &str,
) -> Recipe<'a> {
    Recipe {
        consumer: p,
        staging: p,
        evidence_root: p,
        destination: d,
        operation: RecipeStep::Builtin(EffectAction::Diagnose),
        session_id: r.session_id.clone(),
        step_id: step.into(),
        candidates: vec!["vibe.toml".into()],
        fold: vec![],
        cleanup: vec![],
        tests: vec![],
        evidence: Default::default(),
    }
}
pub(super) fn select(
    p: &Project,
    session: &str,
    step: &str,
    input: &Value,
) -> Transition<Option<String>> {
    if input.as_object().map(|m| m.len()) != Some(1) {
        return Err(InvalidState.into());
    }
    let id = input.get("change_id").ok_or(InvalidState)?;
    let selected = Workspace::discover_selected(p.root_path()).map_err(|_| PrerequisiteMissing)?;
    let names = read_dialect_changes(&selected)
        .map_err(|_| PrerequisiteMissing)?
        .native;
    let mut open = Vec::new();
    for name in names {
        if p.read_source_bytes(&format!("{}/{CLOSURE_FILE}", dir(&name)))
            .map_err(|_| UnsafePath)?
            .is_none()
        {
            open.push(name)
        }
    }
    if id.is_null() && step == "inspect" && open.is_empty() {
        let expected = name(session);
        if p.dir_if_present(&["vibevm", "vibespecs", "changes", &expected])
            .map_err(|_| UnsafePath)?
            .is_some()
        {
            return Err(InvalidState.into());
        }
        return Ok(None);
    }
    let id = id.as_str().ok_or(InvalidState)?;
    if !open.iter().any(|n| n == id) || (step == "create-change" && id != name(session)) {
        return Err(PrerequisiteMissing.into());
    }
    Ok(Some(id.into()))
}
use crate::tracks::bridge;

pub(super) fn offer_inventory(p: &Project, w: &mut Workflow) -> Transition<()> {
    if let Some(inventory) = bridge::inventory(p, &w.base_revision)? {
        let prompt = w.prompt.as_mut().ok_or(InvalidState)?;
        prompt.body.push_str(" For architectural enrollment, rehearse the three process/flow edits and offline install in a separate checkout. In .vibe/bridge-rehearsal stage paths.json (ordered changed output paths) and <index>.json full-file hunks {before: sha256 or null, replacement: byte array or null}. Return the inventory as the distinct ACK.");
        prompt.expected_evidence.push(inventory.to_string());
    }
    Ok(())
}
#[allow(clippy::too_many_arguments)]
pub(super) fn enrollment(
    store: &Store,
    req: &MutationRequest,
    b: &mut Bundle,
    w: &mut Workflow,
    c: &mut Cursor,
    input: &Value,
    proof: Option<&[u8]>,
) -> Transition<bool> {
    let p = store.consumer();
    match w.step_id.as_str() {
        "inspect" if input.get("base_revision").is_some() => {
            let issued = w
                .prompt
                .as_ref()
                .and_then(|p| p.expected_evidence.get(1))
                .ok_or(InvalidState)?;
            if decode::<Value>(issued.as_bytes())? != *input
                || bridge::inventory(p, &w.base_revision)?.as_ref() != Some(input)
            {
                return Err(StaleApproval.into());
            }
        }
        "approve-enrollment" => (),
        "install-enrollment" => {
            let digest = c.approval.take().ok_or(InvalidState)?;
            let effect = decode(
                b.get(&format!("effects/{digest}/effect_manifest.json"))
                    .ok_or(InvalidState)?,
            )?;
            let actual = bridge::installed(p, &effect, &w.base_revision)?;
            if actual != *input {
                return Err(StaleApproval.into());
            }
            issue(w,"inspect","Inspect vibe.toml and select an existing open native change, or null if none exists.".into(), vec![],r#"{"change_id":null} or {"change_id":"<native-id>"}"#);
            return Ok(true);
        }
        _ => return Ok(false),
    }
    let recipe = gate(p, req, Destination::Private, "approve-enrollment");
    let observed = recipe.enrollment()?;
    let digest = observed.manifest().digest()?;
    if c.approval.as_ref().is_some_and(|id| id != &digest) {
        return Err(StaleApproval.into());
    }
    let (plan, members) = recipe.enrollment()?.record(w.control_level, &digest)?;
    b.extend(members);
    c.approval = Some(digest.clone());
    if plan == GatePlan::AwaitingOwner && proof.is_none() {
        issue(
            w,
            "approve-enrollment",
            observed.manifest().decision_sheet()?,
            vec![],
            &digest,
        );
        w.outcome = StepOutcome::AwaitingOwner;
    } else {
        let actual = recipe.enrollment()?;
        if actual.manifest().digest()? != digest {
            return Err(StaleApproval.into());
        }
        if let Some(bytes) = proof {
            b.insert(
                format!("effects/{digest}/receipt.json"),
                canonical(&store.signoff(&actual, w.control_level, req, bytes)?)?,
            );
        }
        let area = actual
            .manifest()
            .fold
            .iter()
            .map(|f| f.path.clone())
            .collect();
        issue(
            w,
            "install-enrollment",
            format!(
                "Apply the approved vibe.toml and vibe.lock hunks from .vibe/bridge-rehearsal, then run vibe --offline install with the rehearsal registry to select vibesdd (vibesdd@1.0.15, working-rules@1.0.14). Verify these exact effects:\n{}",
                actual.manifest().decision_sheet()?
            ),
            area,
            r#"{"manifest_sha256":"...","lock_sha256":"...","installed":[{"coordinate":"...","version":"...","content_hash":"..."}]}"#,
        );
    }
    w.prompt.as_mut().ok_or(InvalidState)?.gate_class = observed.class();
    Ok(true)
}
struct Failure {
    step: &'static str,
    predicate: String,
    missing: Vec<String>,
}
impl Failure {
    fn new(step: &'static str, predicate: &str, ids: Vec<String>) -> Self {
        Self {
            step,
            predicate: predicate.into(),
            missing: ids,
        }
    }
    fn issue(self, w: &mut Workflow, id: &str, generation: u64) -> Transition<()> {
        let same = w.step_id == self.step;
        let mut missing = self.missing;
        missing.sort();
        missing.dedup();
        let fingerprint = sha256(&canonical(
            &json!({"step_id":self.step,"predicate":self.predicate,"missing":missing}),
        )?);
        let message = format!("{}: supply {}", self.predicate, missing.join(", "));
        issue(
            w,
            self.step,
            message.clone(),
            vec![dir(id)],
            r#"{"observe":true}"#,
        );
        if same {
            let halt = w.repair_history.contains(&fingerprint)
                || w.repair_history.len() >= w.max_retries as usize;
            if !w.repair_history.contains(&fingerprint)
                && w.repair_history.len() <= w.max_retries as usize
            {
                w.repair_history.push(fingerprint.clone())
            }
            w.outcome = if halt {
                StepOutcome::HaltedRepeat
            } else {
                StepOutcome::RepairNeeded
            };
            let prompt = w.prompt.as_mut().ok_or(InvalidState)?;
            prompt.body = format!("{message}; failure_fingerprint={fingerprint}");
            if halt {
                prompt.body += &format!(
                    "; WF-REPEAT-HALT. Resume: vibe workflow next --session {} --ack {} --issued-generation {generation} --evidence evidence.json",
                    w.session_id, self.step
                )
            }
        }
        Ok(())
    }
}
fn prerequisite(o: &Observation, subject: &str) -> Option<Failure> {
    for a in &o.process.artifacts {
        if a.state != ArtifactState::Done {
            return Some(Failure::new(
                "artifacts",
                &a.id,
                if a.missing.is_empty() {
                    vec![a.id.to_string()]
                } else {
                    a.missing.iter().map(ToString::to_string).collect()
                },
            ));
        }
    }
    for g in o.process.gates.iter().flatten() {
        if g.status != GateStatus::Satisfied {
            return Some(Failure::new("gates", &g.id, vec![g.id.to_string()]));
        }
    }
    if let Err(e) = o.fold_ready(subject) {
        let mut ids: Vec<_> = o
            .review
            .open_questions
            .iter()
            .map(|q| q.id.clone())
            .chain(
                o.review
                    .operations
                    .iter()
                    .filter(|op| {
                        op.freshness != Freshness::Fresh || op.outcome == OperationOutcome::Refused
                    })
                    .map(|op| {
                        op.code
                            .as_ref()
                            .map_or_else(|| op.id.clone(), |code| format!("{}: {code}", op.id))
                    }),
            )
            .collect();
        if ids.is_empty() {
            ids.push(match e {
                Blocked::Missing(s) | Blocked::Failed(s) => s,
            })
        }
        return Some(Failure::new("review", "fresh typed review", ids));
    }
    None
}
fn trials(
    o: &Observation,
    w: &Workflow,
    run: bool,
    files: &mut Vec<String>,
) -> Result<Vec<Value>, Failure> {
    let rows = o.review.coverage.as_deref().unwrap_or_default();
    let mut records = vec![];
    let mut absent = vec![];
    for row in rows {
        let mut found = false;
        for e in row.edges.iter().filter(|e| e.verb == "verifies") {
            found = true;
            files.push(e.file.clone());
            let t = TestSelection {
                address: &row.address,
                crate_name: &e.crate_name,
                symbol: &e.symbol,
            };
            let witness = run.then(|| o.run_test(&w.base_revision, t).ok()).flatten();
            if let Some(witness) = witness
                && o.verify_test(&w.base_revision, t, Some(&witness), None)
                    .is_ok()
            {
                records.push(json!(witness.record()));
            } else {
                absent.push(format!("{}:{}", row.address, e.symbol));
            }
        }
        if !found {
            absent.push(row.address.clone())
        }
    }
    if rows.is_empty() {
        absent.push("selected verifies edge".into())
    }
    if absent.is_empty() {
        Ok(records)
    } else {
        Err(Failure::new("tests", "observed pass", absent))
    }
}
pub(super) fn render(mut v: Value) -> Value {
    if v["outcome"] == "awaiting-owner"
        && v["pending_token"].is_null()
        && let Some(prompt) = v["prompt"]["body"].as_str()
        && let Some(digest) = v["prompt"]["expected_evidence"][0].as_str()
    {
        let sheet = prompt.to_string();
        let digest = digest.to_string();
        v["decision_sheet"] = sheet.into();
        v["effect_manifest_sha256"] = digest.into()
    }
    v
}
#[allow(clippy::too_many_arguments)]
pub(super) fn evaluate(
    store: &Store,
    req: &MutationRequest,
    b: &mut Bundle,
    w: &mut Workflow,
    c: &mut Cursor,
    input: &Value,
    today: &str,
    proof: Option<&[u8]>,
) -> Transition<()> {
    let id = c.change.as_deref().ok_or(InvalidState)?;
    let p = store.consumer();
    let native = format!("native:{id}");
    if w.step_id == "verify-completion"
        && w.prompt.as_ref().is_some_and(|p| !p.write_area.is_empty())
    {
        if !p.original_ancestry_matches() {
            return Err(UnsafePath.into());
        }
        let digest = c.approval.as_ref().ok_or(InvalidState)?;
        let effect: crate::decision::EffectManifest = decode(
            b.get(&format!("effects/{digest}/effect_manifest.json"))
                .ok_or(InvalidState)?,
        )?;
        if effect.digest()? != *digest
            || effect.base_revision != w.base_revision
            || !b.contains_key(&format!("effects/{digest}/receipt.json"))
        {
            return Err(StaleApproval.into());
        }
        let (_, store_path) = store.frontier_placement(req)?;
        bridge::fold::compare(
            p,
            &effect.base_revision,
            &effect.fold,
            store_path.as_deref(),
            &req.session_id,
        )?;
        let selected =
            Workspace::discover_selected(p.root_path()).map_err(|_| PrerequisiteMissing)?;
        let review = review_change(
            &selected,
            &native,
            Some(&effect.base_revision),
            false,
            today,
            &HostTraceCoverage,
        )
        .map_err(|_| StaleApproval)?;
        let model = read_change_model(&selected, id).map_err(|_| StaleApproval)?;
        let fresh = bridge::fold::preview(&selected, &model, &effect.base_revision, &review)?;
        if fresh.rows != effect.fold || c.runs.is_empty() || input != &json!({"observe":true}) {
            return Err(StaleApproval.into());
        }
        w.predecessor_step_id = Some(w.step_id.clone());
        w.step_id = "complete".into();
        w.outcome = StepOutcome::Completed;
        w.prompt = None;
        w.repair_history.clear();
        return Ok(());
    }
    let o = observe_held(p, &native, &w.base_revision, today).map_err(|_| {
        if p.original_ancestry_matches() {
            PrerequisiteMissing
        } else {
            UnsafePath
        }
    })?;
    let model = read_change_model(&o.selected, id).map_err(|_| PrerequisiteMissing)?;
    let docs = read_documents(&o.selected, &model).map_err(|_| PrerequisiteMissing)?;
    let mut files = vec![format!("{}/change.toml", dir(id))];
    for op in &model.operations {
        for address in std::iter::once(&op.target).chain(op.parent.iter()) {
            let doc = address.split('/').skip(4).collect::<Vec<_>>().join("/");
            let key = doc.split('#').next().ok_or(InvalidState)?;
            files.push(docs.get(key).ok_or(PrerequisiteMissing)?.path.clone())
        }
    }
    for doc in model.manifest.documents() {
        let path = format!("{}/{}", dir(id), doc.path);
        file_hash(p, &path)?;
        files.push(path)
    }
    let generation = req
        .issued_generation
        .and_then(|n| n.checked_add(1))
        .ok_or(InvalidState)?;
    let repair = |f: Failure, w: &mut Workflow| {
        if c.approval.is_some() {
            Err(StaleApproval.into())
        } else {
            f.issue(w, id, generation)
        }
    };
    if let Some(f) = prerequisite(&o, &w.base_revision) {
        return repair(f, w);
    }
    let semantic = w.track == WorkflowTrack::Upgrade;
    let staged = if semantic || o.process.process == "vibesdd" {
        let preview = bridge::fold::preview(&o.selected, &model, &w.base_revision, &o.review)?;
        files.retain(|p| !preview.rows.iter().any(|f| f.path == *p));
        Some(preview.stage()?)
    } else {
        None
    };
    let run = input.get("observe") == Some(&Value::Bool(true)) || proof.is_some();
    let records = match trials(&o, w, run, &mut files) {
        Ok(v) => v,
        Err(f) => return repair(f, w),
    };
    files.push(format!("{}/delta.toml", dir(id)));
    files.extend(
        model
            .payload
            .iter()
            .map(|u| format!("{}/{}", dir(id), u.path)),
    );
    files.extend(
        o.process
            .artifacts
            .iter()
            .flat_map(|a| a.files.iter().map(|path| format!("{}/{path}", dir(id)))),
    );
    files.sort();
    files.dedup();
    let (dest, _) = store.frontier_placement(req)?;
    let mut r = gate(p, req, dest, "owner");
    r.tests = files;
    if semantic {
        r.candidates.push(format!("{}/change.toml", dir(id)));
    }
    if let Some((_, staging, hunks)) = &staged {
        r.staging = staging;
        r.fold = hunks.clone();
    }
    // Observe the material effect and the operation classification before offering approval.
    // Reject operations requiring selection or independent destructive evidence, even in yolo.
    for op in &model.operations {
        r.operation = RecipeStep::Native {
            change: id,
            operation: &op.id,
        };
        r.observe()?;
    }
    r.operation = RecipeStep::Builtin(EffectAction::ProductFreeze);
    let actual = r.observe()?;
    let digest = actual.manifest().digest()?;
    if let Some(expected) = &c.approval {
        r.fresh(expected)?;
    } else {
        c.approval = Some(digest.clone());
    }
    // Semantic promotion requires a signed architectural decision even for a yolo session.
    let level = if semantic {
        ControlLevel::Strict
    } else {
        w.control_level
    };
    let (plan, members) = r.record(level, &digest)?;
    b.extend(members);
    let receipt = format!("effects/{digest}/receipt.json");
    if let Some(bytes) = proof {
        let decision = store.signoff(&r.fresh(&digest)?, level, req, bytes)?;
        b.insert(receipt.clone(), canonical(&decision)?);
    }
    c.runs = records;
    if w.step_id == "verify-completion" {
        r.fresh(&digest)?;
        w.predecessor_step_id = Some(w.step_id.clone());
        w.step_id = "complete".into();
        w.outcome = StepOutcome::Completed;
        w.prompt = None;
        w.repair_history.clear();
    } else if plan == GatePlan::AwaitingOwner && !b.contains_key(&receipt) {
        issue(
            w,
            "owner",
            actual.manifest().decision_sheet()?,
            vec![],
            &digest,
        );
        w.outcome = StepOutcome::AwaitingOwner;

        w.prompt.as_mut().ok_or(InvalidState)?.gate_class = actual.class();
    } else {
        r.fresh(&digest)?;
        issue(
            w,
            "verify-completion",
            if staged.is_some() {
                format!(
                    "Apply the approved pinned fold with `vibe change apply {id}`; ACK after the actual source bytes match the reviewed diff."
                )
            } else {
                "Recheck the observed tests and approved bytes; completion does not accept a product.".into()
            },
            actual
                .manifest()
                .fold
                .iter()
                .map(|f| f.path.clone())
                .collect(),
            r#"{"observe":true}"#,
        );
    }
    Ok(())
}

use crate::decision::{EffectManifest, Receipt};
use crate::error::WorkflowErrorCode as Error;
use crate::trust::TrustStore;
pub(crate) fn receipt(
    w: &Workflow,
    m: &EffectManifest,
    proof: Option<&[u8]>,
) -> Result<Receipt, Error> {
    let (provenance, actor, proof) = if w.control_level == ControlLevel::Yolo {
        (ApprovalProvenance::AutoYolo, "system", None)
    } else {
        let proof =
            serde_json::from_slice(proof.ok_or(ApprovalRequired)?).map_err(|_| ApprovalRequired)?;
        let provenance = ApprovalProvenance::HumanConfirmed;
        TrustStore::load()?.verify(
            m,
            &w.base_revision,
            w.control_level,
            GateClass::Architectural,
            provenance,
            &proof,
        )?;
        (provenance, "human", Some(proof))
    };
    Ok(Receipt {
        schema: 1,
        effect_manifest_sha256: m.digest()?,
        approval_mode: w.control_level,
        gate_class: GateClass::Architectural,
        provenance,
        actor: actor.into(),
        proof,
    })
}
