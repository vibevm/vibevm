//! Managed release uses the current local issuance, never an imported gate receipt.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
use super::*;
use crate::{
    decision::{ArtifactDigest, DeslopDiffs, EffectAction, EffectManifest, FileEffect, Receipt},
    error::WorkflowErrorCode::*,
    gates::ObservedEffect,
    model::{ApprovalProvenance::*, ControlLevel, GateClass},
    state::{MutationRequest, Store, canonical},
};
use serde::Deserialize;
use vibe_requirements::change::{
    CloseOutcome, HeldChange, OperationOutcome, close_change, review::review_change,
};
pub const APPLY: &str = "deslop-apply";
const PREFIX: &str = "evidence/deslop/";
fn artifact(path: &str, bytes: &[u8]) -> ArtifactDigest {
    ArtifactDigest {
        path: path.into(),
        sha256: sha256(bytes),
    }
}
fn retained<'a>(b: &'a Bundle, name: &str) -> R<&'a [u8]> {
    b.get(&format!("{PREFIX}{name}"))
        .map(Vec::as_slice)
        .ok_or(InvalidState)
}
fn rows(input: &[material::Row]) -> Vec<FileEffect> {
    input
        .iter()
        .map(|r| FileEffect {
            path: r.path.clone(),
            before: r.before.clone(),
            after: r.after.clone(),
        })
        .collect()
}
fn hash(p: &Project, path: &str) -> R<Option<String>> {
    Ok(safe(p.read_source_bytes(path))?.as_deref().map(sha256))
}

/// The independent local verifier signs the exact runs and sealed reader materials, not a
/// proposed policy decision. Role-specific frames cannot be substituted for an owner gate.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Captures {
    #[serde(skip)]
    pub(super) candidate: Vec<u8>,
    tests: Vec<String>,
    witnesses: BTreeMap<String, String>,
    review: String,
    packet: String,
    pub(super) author: String,
    pub(super) author_key: String,
    pub(super) author_capture: String,
    pub(super) observation: String,
    pub(super) author_session: String,
    pub(super) reviewer: String,
    pub(super) reviewer_session: String,
    reader: [String; 10],
    signature: String,
}
struct Held {
    actual: ObservedEffect,
    candidate: material::DeslopEffect,
    blobs: Bundle,
}
fn captures(
    p: &Project,
    session: &Project,
    root: &str,
    m: &mut EffectManifest,
    e: &material::DeslopEffect,
    blobs: &Bundle,
    b: &mut Bundle,
) -> R<()> {
    let mut budget = 4 << 20;
    let mut read = |name: &str| {
        material::path(name)?;
        let bytes = safe(session.read_file_bounded(&format!("{root}/release/{name}"), budget))?
            .ok_or(BehavioralWitnessMissing)?;
        budget -= bytes.len();
        Ok::<_, WorkflowErrorCode>(bytes)
    };
    let raw = read("capture.json")?;
    let mut c: Captures = safe(serde_json::from_slice(&raw))?;
    c.candidate = retained(b, "candidate.json")?.to_vec();
    require(
        !c.tests.is_empty()
            && c.witnesses.keys().cloned().collect::<BTreeSet<_>>()
                == e.members.iter().map(|x| x.id.clone()).collect(),
    )?;
    for test in &c.tests {
        material::path(test)?;
        let bytes = safe(p.read_source_bytes(test))?.ok_or(BehavioralWitnessMissing)?;
        m.tests.push(artifact(test, &bytes));
    }
    let mut evidence = |role: &str, name: &str| {
        vibe_safefs::ensure_safe_component(name).map_err(|_| UnsafePath)?;
        let bytes = read(name)?;
        let path = format!("{PREFIX}release/{role}");
        let a = artifact(&path, &bytes);
        b.insert(path, bytes.clone());
        Ok::<_, WorkflowErrorCode>((a, bytes))
    };
    for (i, (obligation, file)) in c.witnesses.iter().enumerate() {
        let (a, bytes) = evidence(&format!("witness-{i}"), file)?;
        let record: Value = safe(serde_json::from_slice(&bytes))?;
        let test = &record["selected"];
        if record["candidate_sha256"] != m.candidate_sha256[0]
            || record["obligation"] != *obligation
            || !m
                .tests
                .iter()
                .any(|a| test["test_file"] == a.path && test["test_sha256"] == a.sha256)
            || [
                ("intended", 0),
                ("counterexample", 101),
                ("after_cleanup", 0),
            ]
            .iter()
            .any(|(phase, exit)| {
                record[phase]["count"] != 1
                    || record[phase]["build"]["exit"] != 0
                    || record[phase]["probe"]["exit"] != *exit
            })
        {
            return Err(BehavioralWitnessMissing);
        }
        m.witnesses.push(a);
    }
    let (a, packet) = evidence("skeptic-packet", &c.packet).map_err(|_| SkepticRequired)?;
    m.skeptic.push(a);
    let (a, review) = evidence("skeptic-response", &c.review).map_err(|_| SkepticRequired)?;
    m.skeptic.push(a);
    let r: skeptic::Review = serde_json::from_slice(&review).map_err(|_| SkepticRequired)?;
    let trust = crate::trust::TrustStore::load()?;
    super::cold_review(p, m, e, &c, &packet, &r, &trust, blobs)?;
    let mut parts = Vec::new();
    for (name, file) in [
        "ledger",
        "scope",
        "questions",
        "key",
        "before-corpus",
        "before-envelope",
        "before-answers",
        "after-corpus",
        "after-envelope",
        "after-answers",
    ]
    .into_iter()
    .zip(&c.reader)
    {
        let (a, bytes) = evidence(name, file)?;
        m.skeptic.push(a);
        parts.push(bytes);
    }
    let mut declaration: Value = safe(serde_json::from_slice(&raw))?;
    declaration
        .as_object_mut()
        .ok_or(InvalidState)?
        .remove("signature");
    // Only the pinned local issuer may attest that D-3 actually executed these exact runs,
    // D-2 authenticated this independent response, and D-7 sealed the selected corpora.
    let frame = canonical(&json!([
        "vibe-deslop-verified-captures/1",
        safe(p.identity_token())?,
        m.digest()?,
        declaration
    ]))
    .map_err(|e| e.code)?;
    trust.verify_frame(&frame, "owner", &c.signature)?;
    let grade_result = readers::replay_readers(
        &m.skeptic[2].sha256,
        &parts[0],
        &readers::Frozen {
            scope: &parts[1],
            questions: &parts[2],
            key: &parts[3],
        },
        readers::Reading {
            corpus: &parts[4],
            envelope: &parts[5],
            answers: &parts[6],
        },
        readers::Reading {
            corpus: &parts[7],
            envelope: &parts[8],
            answers: &parts[9],
        },
    )?;
    grade_result.require_no_loss()?;
    let grade = |g: &readers::Grade| json!({"input_bytes":g.input_bytes,"corpus_bytes":g.corpus_bytes,"correct":g.correct});
    let summary = json!({"before":grade(&grade_result.before),"after":grade(&grade_result.after),"lost":grade_result.lost});
    for (name, bytes) in [
        ("capture", raw),
        ("reader-result", canonical(&summary).map_err(|e| e.code)?),
    ] {
        let path = format!("{PREFIX}release/{name}");
        m.skeptic.push(artifact(&path, &bytes));
        b.insert(path, bytes);
    }
    Ok(())
}
fn observe(
    p: &Project,
    dest: Destination<'_>,
    path: Option<&str>,
    w: &mut Workflow,
    b: &mut Bundle,
    mut m: EffectManifest,
) -> R<Held> {
    let (session, root) = match dest {
        Destination::Custom(s) => (s, w.session_id.as_str()),
        _ => (p, path.ok_or(InvalidState)?),
    };
    let saved = std::mem::replace(&mut w.step_id, "deslop-semantic".into());
    let mut loaded = Bundle::new();
    let result = material::load(p, session, root, w, &mut loaded);
    w.step_id = saved;
    let (e, blobs) = result?;
    let raw = retained(b, "candidate.json")?;
    require(raw == retained(&loaded, "candidate.json")?)?;
    let classified: BTreeMap<String, Value> =
        safe(serde_json::from_slice(retained(b, "classification.json")?))?;
    if !e.members.iter().all(|member| {
        classified
            .get(&member.id)
            .is_some_and(|v| v["eligible"] == true)
    }) {
        return Err(BehavioralWitnessMissing);
    }
    let signed: Value = safe(serde_json::from_slice(raw))?;
    let diff = |role: &str, rows: &[material::Row]| {
        let name = format!("{role}.diff");
        let bytes = fold::raw_diff(rows, &blobs)?;
        require(retained(b, &name)? == bytes)?;
        let staged = safe(session.read_file_bounded(&format!("{root}/release/{name}"), 4 << 20))?
            .ok_or(PrerequisiteMissing)?;
        require(staged == bytes)?;
        Ok::<_, WorkflowErrorCode>(artifact(&format!("{PREFIX}{name}"), &bytes))
    };
    m.deslop_diffs = Some(DeslopDiffs {
        fold: diff("fold", &e.fold.files)?,
        cleanup: diff("cleanup", &e.cleanup)?,
    });
    m.action = EffectAction::DestructiveDelete;
    m.gate_reason = signed["domain"].as_str().ok_or(InvalidState)?.into();
    m.step_id = APPLY.into();
    m.selection = Some(e.fold.change.clone());
    m.candidate_sha256 = vec![sha256(raw)];
    m.fold = rows(&e.fold.files);
    m.cleanup = rows(&e.cleanup);
    captures(p, session, root, &mut m, &e, &blobs, b)?;
    Ok(Held {
        actual: ObservedEffect::deslop(m)?,
        candidate: e,
        blobs,
    })
}
fn native(p: &Project, h: &Held, today: &str, execute: bool) -> R<()> {
    let m = h.actual.manifest();
    let id = &h.candidate.fold.change;
    let ws = safe(vibe_workspace::Workspace::discover_selected(p.root_path()))?;
    require(ws.selected_root == p.root_path() && p.original_ancestry_matches())?;
    let held = safe(HeldChange::open(&ws, id))?;
    let read = safe(held.read_model())?;
    let model = read.model();
    let docs = safe(read_documents(&ws, model))?;
    let plan = plan_fold(model, &docs, false);
    let review = safe(review_change(
        &ws,
        id,
        Some(&m.base_revision),
        true,
        today,
        &vibe_trace::providers::HostTraceCoverage,
    ))?;
    require(
        review.target_oid.as_ref() == Some(&m.base_revision)
            && review
                .operations
                .iter()
                .all(|op| op.outcome == OperationOutcome::Apply),
    )?;
    let published = m
        .fold
        .iter()
        .map(|f| Ok(hash(p, &f.path)? == f.after))
        .collect::<R<Vec<_>>>()?;
    if !execute || !published.iter().all(|v| *v) {
        let selection = h
            .candidate
            .members
            .iter()
            .map(|x| (x.id.clone(), (x.disposition, x.successor.clone())))
            .collect();
        fold::check_pinned(model, &docs, &plan, &selection, fold::FoldPhase::Staging)?;
        for f in &m.fold {
            require(hash(p, &f.path)? == f.before)?;
        }
        let actual = plan
            .documents
            .iter()
            .map(|(key, d)| {
                let src = docs.get(key).ok_or(InvalidState)?;
                let bytes = match src.form {
                    vibe_requirements::change::DocumentForm::Xml => vibe_specdoc::to_xml(d),
                    _ => vibe_specdoc::to_markdown(d),
                };
                Ok((src.path.clone(), sha256(bytes.as_bytes())))
            })
            .collect::<R<BTreeMap<_, _>>>()?;
        require(
            actual.len() == m.fold.len()
                && m.fold
                    .iter()
                    .all(|f| actual.get(&f.path) == f.after.as_ref()),
        )?;
        for f in &m.cleanup {
            require(hash(p, &f.path)? == f.before)?;
        }
        safe(read.recheck())?;
        if !execute {
            return Ok(());
        }
        require(safe(apply_fold(&ws, model, &docs, plan))?.outcome == FoldOutcome::Applied)?;
    } else {
        require(
            plan.plan
                .operations
                .iter()
                .all(|op| op.outcome == OperationOutcome::AlreadyApplied),
        )?;
    }
    for f in &m.fold {
        require(hash(p, &f.path)? == f.after)?;
    }
    for f in &m.cleanup {
        let now = hash(p, &f.path)?;
        if now == f.after {
            continue;
        }
        require(now == f.before)?;
        if let Some(hsh) = &f.after {
            safe(p.write_atomic(&f.path, h.blobs.get(hsh).ok_or(InvalidState)?))?;
        } else {
            require(safe(p.remove_file(&f.path))?)?;
        }
    }
    require(safe(close_change(&ws, id))?.outcome == CloseOutcome::Closed)?;
    for f in m.fold.iter().chain(&m.cleanup) {
        require(hash(p, &f.path)? == f.after)?;
    }
    Ok(())
}
fn release_deslop(local: &Workflow, effect: &ObservedEffect, receipt: &Receipt) -> R<()> {
    let m = effect.manifest();
    if local.step_id != APPLY
        || local.base_revision != m.base_revision
        || receipt.effect_manifest_sha256 != m.digest()?
    {
        return Err(StaleApproval);
    }
    require(
        receipt.schema == 1
            && receipt.approval_mode == local.control_level
            && receipt.gate_class == GateClass::Architectural,
    )?;
    match (
        local.control_level,
        receipt.provenance,
        receipt.actor.as_str(),
        &receipt.proof,
    ) {
        (ControlLevel::Yolo, AutoYolo, "system", None) => Ok(()),
        (ControlLevel::Strict | ControlLevel::YoloArchGuard, HumanConfirmed, "human", Some(p))
            if p.signer_id == "owner" =>
        {
            crate::trust::TrustStore::load()?.verify(
                m,
                &local.base_revision,
                local.control_level,
                receipt.gate_class,
                HumanConfirmed,
                p,
            )
        }
        _ => Err(ApprovalRequired),
    }
}
#[allow(clippy::too_many_arguments)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD",
    r = 1
)]
pub(crate) fn advance(
    store: &Store,
    req: &MutationRequest,
    w: &mut Workflow,
    b: &mut Bundle,
    approval: &mut Option<String>,
    base: EffectManifest,
    today: &str,
    proof: Option<&[u8]>,
    managed: bool,
) -> R<()> {
    require(store.status(&w.session_id).map_err(|e| e.code)?["imported_commit_sha256"].is_null())?;
    let (dest, path) = store.frontier_placement(req).map_err(|e| e.code)?;
    let p = store.consumer();
    let initial = approval.is_none();
    if base.base_revision != w.base_revision {
        return Err(StaleApproval);
    }
    let h = observe(p, dest, path.as_deref(), w, b, base)
        .map_err(|e| if initial { e } else { StaleApproval })?;
    let m = h.actual.manifest();
    let digest = m.digest()?;
    if approval.as_ref().is_some_and(|a| *a != digest) {
        return Err(StaleApproval);
    }
    let prefix = format!("effects/{digest}");
    let receipt_path = format!("{prefix}/receipt.json");
    if managed {
        let r = safe(serde_json::from_slice(
            b.get(&receipt_path).ok_or(ApprovalRequired)?,
        ))?;
        release_deslop(w, &h.actual, &r)?;
        if let Err(code) = native(p, &h, today, true) {
            let mut published = Vec::new();
            for row in m.fold.iter().chain(&m.cleanup) {
                if hash(p, &row.path)? == row.after {
                    published.push(&row.path);
                }
            }
            if published.is_empty() {
                return Err(StaleApproval);
            }
            w.prompt.as_mut().ok_or(InvalidState)?.body = format!(
                "Partial effects observed: {}. Reconcile remaining preimages, then ACK this generation again ({code}).",
                safe(serde_json::to_string(&published))?
            );
            return Ok(());
        }
        w.outcome = crate::model::StepOutcome::Completed;
        w.prompt = None;
        return Ok(());
    }

    native(p, &h, today, false).map_err(|e| if initial { e } else { StaleApproval })?;

    if initial {
        require(w.step_id == "classify-cohort" && proof.is_none())?;
        b.insert(
            format!("{prefix}/effect_manifest.json"),
            m.canonical_bytes()?,
        );
        *approval = Some(digest.clone());
    }
    if w.control_level != ControlLevel::Yolo && proof.is_none() {
        crate::frontier::issue(w, APPLY, m.decision_sheet()?, vec![], &digest);
        w.outcome = crate::model::StepOutcome::AwaitingOwner;
    } else {
        let receipt = if let Some(proof) = proof {
            let r = store
                .signoff(&h.actual, w.control_level, req, proof)
                .map_err(|e| e.code)?;
            require(r.proof.as_ref().is_some_and(|p| p.signer_id == "owner"))?;
            r
        } else {
            Receipt {
                schema: 1,
                effect_manifest_sha256: digest.clone(),
                approval_mode: w.control_level,
                gate_class: GateClass::Architectural,
                provenance: AutoYolo,
                actor: "system".into(),
                proof: None,
            }
        };
        b.insert(receipt_path, canonical(&receipt).map_err(|e| e.code)?);
        let area = m
            .fold
            .iter()
            .chain(&m.cleanup)
            .map(|f| f.path.clone())
            .chain([format!(
                "vibevm/vibespecs/changes/{}/closure.toml",
                h.candidate.fold.change
            )])
            .collect();
        crate::frontier::issue(
            w,
            APPLY,
            "ACK this step with its issued generation to apply the verified fold and cleanup."
                .into(),
            area,
            &digest,
        );
    }
    w.prompt.as_mut().ok_or(InvalidState)?.gate_class = GateClass::Architectural;
    Ok(())
}

use crate::{
    model::{StepOutcome, WorkflowTrack},
    state::{NextAction, Operation},
};
/// The managed adapter enters only on explicit ACK of the locally issued apply step.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub fn ack_deslop(
    store: &Store,
    req: &MutationRequest,
    n: u64,
    input: &[u8],
    today: &str,
) -> Result<Value, crate::error::WorkflowRefusal> {
    use crate::tracks::deslop::release::APPLY;
    if !matches!(&req.op,Operation::Next{action:NextAction::Ack,evidence_sha256:Some(h),selections,..} if *h==sha256(input) && selections.is_empty())
        || req.expected_predecessor.as_deref() != Some(APPLY)
        || req.issued_generation.is_none()
    {
        return Err(StalePredecessor.into());
    }
    store.transact(req, n, None, |b| {
        let b = b.ok_or(SessionNotFound)?;
        let mut w: Workflow = safe(toml::from_str(safe(std::str::from_utf8(
            b.get("workflow.toml").ok_or(InvalidState)?,
        ))?))?;
        if w.track != WorkflowTrack::Deslop
            || w.step_id != APPLY
            || w.outcome != StepOutcome::IssuePrompt
        {
            return Err(ApprovalRequired.into());
        }
        crate::frontier::deslop_transition(store, req, b, &mut w, today, None, true)
    })
}
