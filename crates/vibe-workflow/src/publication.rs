//! The publication envelope has exactly three derived members. Other effects are payload.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");
use crate::{
    decision::{ArtifactDigest, DetachedProof, EffectAction, EffectManifest, Receipt},
    error::{WorkflowErrorCode::*, WorkflowRefusal},
    gates::{Destination, Evidence, Recipe, RecipeStep},
    model::{ApprovalProvenance, ControlLevel, GateClass},
    portable::Bundle,
    state::{MutationRequest, Operation, Workflow, canonical, sha256},
    trust::TrustStore,
};
use specmark::spec;
use vibe_safefs::Project;
type Result<T> = std::result::Result<T, WorkflowRefusal>;

/// Bind the canonical response as well as every payload byte, without a self-reference.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
pub(crate) fn manifest(
    project: &Project,
    req: &MutationRequest,
    workflow: &Workflow,
    destination: String,
    previous: &str,
    bundle: &Bundle,
    generation: u64,
) -> Result<EffectManifest> {
    let op = match req.op {
        Operation::Start { .. } => "start",
        Operation::Next { .. } => "next",
        Operation::Decide { .. } => "decide",
        Operation::Move { .. } => "move",
        _ => return Err(InvalidState.into()),
    };
    let observed = Recipe {
        consumer: project,
        staging: project,
        evidence_root: project,
        destination: Destination::Shared,
        operation: RecipeStep::Builtin(EffectAction::Publish),
        session_id: req.session_id.clone(),
        step_id: workflow.step_id.clone(),
        candidates: vec![],
        fold: vec![],
        cleanup: vec![],
        tests: vec![],
        evidence: Evidence::default(),
    }
    .observe()?;
    let mut m = observed.manifest().clone();
    if m.base_revision != workflow.base_revision {
        return Err(StaleApproval.into());
    }
    let request = sha256(&req.canonical_bytes()?);
    m.destination = destination;
    m.gate_reason = format!(
        "publication-v1 {op} {request} {} {generation} {previous}",
        generation.checked_sub(1).ok_or(InvalidState)?
    );
    m.selection = Some(sha256(bundle.get("commit.json").ok_or(InvalidState)?));
    m.tests = bundle
        .iter()
        .filter(|(p, _)| *p != "commit.json")
        .map(|(p, b)| ArtifactDigest {
            path: p.clone(),
            sha256: sha256(b),
        })
        .collect();
    Ok(m)
}

pub(crate) fn receipt(
    m: &EffectManifest,
    mode: ControlLevel,
    proof: Option<DetachedProof>,
    pins: Option<&TrustStore>,
) -> Result<Receipt> {
    let (actor, provenance) = match (mode, &proof) {
        (ControlLevel::Yolo, None) => ("system", ApprovalProvenance::AutoYolo),
        (ControlLevel::Strict | ControlLevel::YoloArchGuard, Some(p)) => {
            pins.ok_or(ApprovalRequired)?.verify(
                m,
                &m.base_revision,
                mode,
                GateClass::Architectural,
                ApprovalProvenance::HumanConfirmed,
                p,
            )?;
            ("human", ApprovalProvenance::HumanConfirmed)
        }
        _ => return Err(ApprovalRequired.into()),
    };
    Ok(Receipt {
        schema: 1,
        effect_manifest_sha256: m.digest()?,
        approval_mode: mode,
        gate_class: GateClass::Architectural,
        provenance,
        actor: actor.into(),
        proof,
    })
}

pub(crate) fn seal(b: &mut Bundle, m: &EffectManifest, r: &Receipt) -> Result<()> {
    let dir = format!("effects/{}", m.digest()?);
    for (name, bytes) in [
        ("effect_manifest.json", m.canonical_bytes()?),
        ("receipt.json", canonical(r)?),
    ] {
        if b.insert(format!("{dir}/{name}"), bytes).is_some() {
            return Err(InvalidState.into());
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
pub(crate) mod tests;
