//! Frontier access to the selected placement and the proof-bearing decision lane.
use super::*;
use crate::decision::{EffectManifest, confirm};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

pub(super) fn decision_delivery(req: &MutationRequest, proof: Option<&[u8]>) -> bool {
    proof.is_some()
        && matches!(
            req.op,
            Operation::Decide {
                pending_token: None,
                ..
            }
        )
}
impl Store<'_> {
    pub(crate) fn consumer(&self) -> &Project {
        self.project
    }
    pub(crate) fn frontier_placement(
        &self,
        req: &MutationRequest,
    ) -> Result<(Destination<'_>, Option<String>)> {
        let (kind, dest) = if let Operation::Start {
            storage,
            destination_id,
            ..
        } = &req.op
        {
            (*storage, destination_id.clone())
        } else {
            let loc = self
                .selected(&req.session_id, &self.local(&req.session_id)?)?
                .ok_or(SessionNotFound)?
                .locator;
            (loc.storage, loc.destination_id)
        };
        let (base, suffix) = self.placement(kind, &dest, &req.session_id)?;
        let path = base.root_path().join(suffix);
        let rel = path
            .strip_prefix(self.project.root_path())
            .ok()
            .map(vibe_core::machine_json_path);
        Ok((
            match kind {
                StorageKind::Private => Destination::Private,
                StorageKind::Shared => Destination::Shared,
                StorageKind::Custom => Destination::Custom(base),
            },
            rel,
        ))
    }
    pub(crate) fn owner_transition(
        &self,
        req: &MutationRequest,
        n: u64,
        proof: &[u8],
        today: &str,
    ) -> Result<Value> {
        self.transition(req, n, None, Some(proof), false, |b| {
            crate::frontier::advance(
                self,
                req,
                b.ok_or(SessionNotFound)?,
                None,
                today,
                Some(proof),
            )
        })
    }
    pub(crate) fn signoff(
        &self,
        actual: &crate::gates::ObservedEffect,
        level: crate::model::ControlLevel,
        req: &MutationRequest,
        proof: &[u8],
    ) -> Result<Receipt> {
        let Operation::Decide {
            actor,
            expected_manifest_sha256: digest,
            proof_sha256,
            pending_token: None,
        } = &req.op
        else {
            return Err(ApprovalRequired.into());
        };
        if sha256(proof) != *proof_sha256 {
            return Err(ApprovalRequired.into());
        }
        #[cfg(test)]
        if let Some(pins) = self.test_pins {
            return Ok(confirm_pinned(actual, level, digest, actor, proof, pins)?);
        }
        Ok(confirm(actual, level, digest, actor, proof)?)
    }
    pub(crate) fn read_bundle_member(
        &self,
        session_id: &str,
        member: &str,
    ) -> Result<Option<Vec<u8>>> {
        let local = self.local(session_id)?;
        let Some(selected) = self.selected(session_id, &local)? else {
            return Err(SessionNotFound.into());
        };
        Ok(selected.bundle.get(member).cloned())
    }
    pub(crate) fn is_latest_request(&self, req: &MutationRequest) -> Result<bool> {
        let local = self.local(&req.session_id)?;
        let Some(selected) = self.selected(&req.session_id, &local)? else {
            return Ok(false);
        };
        let hash = sha256(&req.canonical_bytes()?);
        Ok(!selected.imported_generation() && selected.commit.last_request_sha256 == hash)
    }
    pub(crate) fn current_generation_and_step(&self, session_id: &str) -> Result<(u64, String)> {
        let local = self.local(session_id)?;
        let Some(selected) = self.selected(session_id, &local)? else {
            return Err(SessionNotFound.into());
        };
        Ok((selected.commit.generation, selected.workflow.step_id))
    }
}
pub(super) fn sheet(s: &Selected, v: &mut Value) -> Result<()> {
    if s.workflow.outcome == StepOutcome::AwaitingOwner
        && let Some(bytes) = s.bundle.get("evidence/frontier.json")
    {
        let data: Value = parse(serde_json::from_slice(bytes))?;
        if let Some(id) = data["approval"].as_str() {
            let m: EffectManifest = decode(
                s.bundle
                    .get(&format!("effects/{id}/effect_manifest.json"))
                    .ok_or(InvalidState)?,
            )?;
            v["decision_sheet"] = m.decision_sheet()?.into();
            v["effect_manifest_sha256"] = id.into();
        }
    }
    Ok(())
}
