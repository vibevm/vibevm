//! The locator selects a store; only its commit selects a generation.
mod io;
mod publish;
#[path = "../relocation.rs"]
mod relocation;
mod wire;
use crate::{
    control::ProjectPolicy,
    decision::{Receipt, confirm_pinned},
    error::WorkflowErrorCode::*,
    gates::{Destination, GatePlan, Recipe},
    model::{GateClass, StepOutcome, StorageKind},
    portable::{Bundle, preflight},
    trust::TrustStore,
};
use io::Installation;
use io::{authorize, decode, identity, load_tree, resume_root, safe, stage_name, sync, write};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specmark::spec;
use std::collections::BTreeMap;
use vibe_safefs::{Pinned, Project};
pub(crate) use wire::canonical;
pub use wire::{MutationRequest, NextAction, Operation, Workflow, session_id, sha256};
use wire::{Result, check, parse, workflow};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
const CAP: usize = 1 << 20;
const FILE_CAP: usize = 16 << 20;
const LOC: &str = "locator.json";
const INTENT: &str = "intent.json";
const COMMIT: &str = "commit.json";
/// Minted only by the publication verifier, never from wire data.
pub struct VerifiedPublication<'a> {
    recipe: &'a Recipe<'a>,
    receipt: Receipt,
    request: String,
    inventory: BTreeMap<String, [u8; 32]>,
    parent: String,
    suffix: String,
    root: String,
    source: BTreeMap<String, String>,
}
impl VerifiedPublication<'_> {
    fn recheck(&self) -> Result<()> {
        let actual = self
            .recipe
            .fresh(&self.receipt.effect_manifest_sha256)
            .map_err(|_| StaleApproval)?;
        if actual.class() != self.receipt.gate_class {
            return Err(StaleApproval.into());
        }
        Ok(())
    }
    /// Record the verified decision without replacing the outstanding frontier.
    pub fn recording(&self, current: Option<&Bundle>) -> Result<(Bundle, Value)> {
        let b = current.ok_or(StaleApproval)?;
        if b.len() != self.source.len()
            || !b
                .iter()
                .all(|(k, v)| self.source.get(k) == Some(&sha256(v)))
        {
            return Err(StaleApproval.into());
        }
        let mut b = b.clone();
        let digest = &self.receipt.effect_manifest_sha256;
        b.insert(
            format!("effects/{digest}/receipt.json"),
            canonical(&self.receipt)?,
        );
        Ok((b, serde_json::json!({"decision":digest})))
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Locator {
    schema: u32,
    storage: StorageKind,
    destination_id: String,
    root_identity: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Commit {
    schema: u32,
    generation: u64,
    last_request_sha256: String,
    last_response: Value,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    old: Option<String>,
    bootstrap_stage: Option<String>,
    locator: Locator,
    commit: Commit,
    stage: String,
    identity: String,
    files: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    publication: Option<publish::Approval>,
}
struct Selected {
    locator: Locator,
    commit: Commit,
    bundle: Bundle,
    workflow: Workflow,
}

/// A consumer and (for custom storage) an independently granted destination.
pub struct Store<'a> {
    project: &'a Project,
    grant: Option<(&'a str, &'a Project)>,
    checkpoint: fn(&str),
    #[cfg(test)]
    pub(crate) test_pins: Option<&'a TrustStore>,
}
impl<'a> Store<'a> {
    pub fn new(project: &'a Project) -> Self {
        Self {
            project,
            grant: None,
            checkpoint: |_| {},
            #[cfg(test)]
            test_pins: None,
        }
    }
    pub fn with_grant(mut self, id: &'a str, grant: &'a Project) -> Self {
        self.grant = Some((id, grant));
        self
    }
    /// Verify a local decision for an already selected generation. A fresh observation,
    /// not a serialized receipt, chooses the human or automatic branch.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
    pub fn verify_publication<'r>(
        &self,
        recipe: &'r Recipe<'r>,
        req: &MutationRequest,
        submitted: &str,
        proof: Option<&[u8]>,
    ) -> Result<VerifiedPublication<'r>> {
        let pins = proof.map(|_| TrustStore::load()).transpose()?;
        self.issue(recipe, req, submitted, proof, pins.as_ref())
    }
    pub(crate) fn issue<'r>(
        &self,
        recipe: &'r Recipe<'r>,
        req: &MutationRequest,
        submitted: &str,
        proof: Option<&[u8]>,
        pins: Option<&TrustStore>,
    ) -> Result<VerifiedPublication<'r>> {
        let request = sha256(&req.canonical_bytes()?);
        let id = &req.session_id;
        let s = self
            .selected(id, &self.local(id)?)?
            .ok_or(SessionNotFound)?;
        if s.bundle.values().any(|b| {
            serde_json::from_slice::<crate::decision::EffectManifest>(b)
                .is_ok_and(|m| m.gate_reason.starts_with("publication-v1 "))
        }) {
            return Err(ApprovalRequired.into());
        }
        let (project, suffix) = self.placement(s.locator.storage, &s.locator.destination_id, id)?;
        let same_target = match (s.locator.storage, recipe.destination) {
            (StorageKind::Private, Destination::Private)
            | (StorageKind::Shared, Destination::Shared) => true,
            (StorageKind::Custom, Destination::Custom(p)) => {
                safe(p.root_identity())? == safe(project.root_identity())?
            }
            _ => false,
        };
        let actual = recipe.fresh(submitted).map_err(|e| match e {
            PrerequisiteMissing | InvalidState => StaleApproval,
            other => other,
        })?;
        let m = actual.manifest();
        let w = &s.workflow;
        let dir = format!("effects/{submitted}");
        let mut candidates = wire::selected_candidates(&s.bundle)?;
        let mut observed: Vec<_> = recipe
            .candidates
            .iter()
            .cloned()
            .zip(m.candidate_sha256.iter().cloned())
            .collect();
        candidates.sort_unstable();
        observed.sort_unstable();
        if observed != candidates
            || !same_target
            || safe(recipe.consumer.root_identity())? != safe(self.project.root_identity())?
            || &m.session_id != id
            || m.step_id != w.step_id
            || m.base_revision != w.base_revision
            || req.expected_predecessor.as_ref() != Some(&w.step_id)
            || req.issued_generation != Some(s.commit.generation)
            || s.bundle.get(&format!("{dir}/effect_manifest.json")) != Some(&m.canonical_bytes()?)
        {
            return Err(StaleApproval.into());
        }
        if s.bundle.contains_key(&format!("{dir}/receipt.json")) {
            return Err(ApprovalRequired.into());
        }
        let level = w.control_level;
        let receipt = match (actual.plan(level), &req.op) {
            (
                GatePlan::AwaitingOwner,
                Operation::Decide {
                    actor,
                    expected_manifest_sha256,
                    proof_sha256,
                    pending_token: None,
                },
            ) if w.outcome == StepOutcome::AwaitingOwner => {
                if expected_manifest_sha256 != submitted {
                    return Err(StaleApproval.into());
                }
                let bytes = proof.ok_or(ApprovalRequired)?;
                if &sha256(bytes) != proof_sha256 {
                    return Err(ApprovalRequired.into());
                }
                confirm_pinned(
                    &actual,
                    level,
                    submitted,
                    actor,
                    bytes,
                    pins.ok_or(ApprovalRequired)?,
                )?
            }
            (GatePlan::Automatic(provenance), Operation::Next { .. })
                if proof.is_none() && w.outcome != StepOutcome::AwaitingOwner =>
            {
                Receipt {
                    schema: 1,
                    effect_manifest_sha256: submitted.into(),
                    approval_mode: level,
                    gate_class: actual.class(),
                    provenance,
                    actor: "system".into(),
                    proof: None,
                }
            }
            _ => return Err(ApprovalRequired.into()),
        };
        let base = safe(project.root_dir())?;
        let mut token = VerifiedPublication {
            recipe,
            receipt,
            request,
            inventory: BTreeMap::new(),
            parent: identity(&base)?,
            suffix: suffix.clone(),
            root: s.locator.root_identity,
            source: s
                .bundle
                .iter()
                .map(|(k, v)| (k.clone(), sha256(v)))
                .collect(),
        };
        let (mut bundle, mut response) = token.recording(Some(&s.bundle))?;
        let generation = s.commit.generation.checked_add(1).ok_or(InvalidState)?;
        response["generation"] = generation.into();
        bundle.insert(
            COMMIT.into(),
            canonical(&Commit {
                schema: 1,
                generation,
                last_request_sha256: token.request.clone(),
                last_response: response,
            })?,
        );
        let checked = preflight(
            self.project,
            &base,
            &suffix,
            s.locator.storage,
            self.grant.map(|(_, g)| g),
            bundle,
        )?;
        if checked.is_publishable() && actual.class() != GateClass::Architectural {
            return Err(ApprovalRequired.into());
        }
        token.inventory = checked.digests().clone();
        Ok(token)
    }
    /// Observe publication boundaries (also permits deterministic interruption tests).
    pub fn with_checkpoint(mut self, f: fn(&str)) -> Self {
        self.checkpoint = f;
        self
    }
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
    pub fn status(&self, session_id: &str) -> Result<Value> {
        ProjectPolicy::load(self.project)?;
        let local = self.local(session_id)?;
        let s = self.selected(session_id, &local)?;
        let n = s.as_ref().map_or(0, |s| s.commit.generation);
        let mut v = s
            .as_ref()
            .map(|s| parse(serde_json::to_value(&s.workflow)))
            .transpose()?
            .unwrap_or_default();
        if let Some(p) = self.pending(&local, n)? {
            return p.view(self, v);
        }
        s.ok_or(SessionNotFound)?;
        v["generation"] = n.into();
        Ok(v)
    }
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
    pub fn transact(
        &self,
        req: &MutationRequest,
        observed: u64,
        clearance: Option<&VerifiedPublication>,
        next: impl FnOnce(Option<&Bundle>) -> Result<(Bundle, Value)>,
    ) -> Result<Value> {
        self.transition(req, observed, clearance, None, false, next)
    }
    fn transition(
        &self,
        delivery: &MutationRequest,
        observed: u64,
        clearance: Option<&VerifiedPublication>,
        proof: Option<&[u8]>,
        refresh: bool,
        next: impl FnOnce(Option<&Bundle>) -> Result<(Bundle, Value)>,
    ) -> Result<Value> {
        let req = delivery;
        let hash = sha256(&req.canonical_bytes()?);
        let id = &req.session_id;
        let local = self.local(id)?;
        let before = self
            .selected(id, &local)?
            .map_or(0, |s| s.commit.generation);
        let guard = safe(self.project.try_lock(&format!("workflow-{id}.lock")))?;
        let s = self.selected(id, &local)?;
        if let Some(old) = &s
            && old.commit.last_request_sha256 == hash
        {
            return Ok(old.commit.last_response.clone());
        }
        let _guard = guard.ok_or(ConcurrentAdvance)?;
        let n = s.as_ref().map_or(0, |s| s.commit.generation);
        let journal = safe(
            self.project
                .read_file_bounded(&format!("{local}/{INTENT}"), 4 * CAP),
        )?
        .map(|b| decode::<Intent>(&b))
        .transpose()?;
        let journal = journal.filter(|i| i.commit.generation >= n);
        if let Some(result) = self.move_replay(&local, s.as_ref(), &hash)? {
            return Ok(result);
        }
        if let (Some(i), Some(s)) = (&journal, &s)
            && i.publication.as_ref().is_some_and(|p| p.replay(&hash))
            && canonical(&s.commit)? == canonical(&i.commit)?
            && s.locator == i.locator
        {
            return Ok(i.commit.last_response.clone());
        }
        let recovery = journal
            .as_ref()
            .filter(|i| i.commit.generation == n.saturating_add(1) && i.publication.is_some());
        let pending = self.pending(&local, n)?;
        let mut approved = None;
        let mut staged = None;
        let req = if let Some(p) = &pending {
            let recovering = recovery.is_some_and(|i| {
                i.commit.last_request_sha256 == hash
                    || i.publication.as_ref().is_some_and(|a| a.replay(&hash))
            });
            if recovering {
                &p.original
            } else if matches!(
                req.op,
                Operation::Decide {
                    pending_token: Some(_),
                    ..
                }
            ) {
                if observed != n && observed != p.generation {
                    return Err(ConcurrentAdvance.into());
                }
                let (b, a) = self.consume(p, req, proof, &local, s.as_ref())?;
                approved = Some(a);
                staged = Some(b);
                &p.original
            } else if p.original_hash()? == hash && !refresh && p.automatic(self, &local)? {
                let (b, a) = self.consume(p, req, None, &local, s.as_ref())?;
                approved = Some(a);
                staged = Some(b);
                &p.original
            } else if (p.original_hash()? == hash && !refresh)
                || matches!(
                    req.op,
                    Operation::Next {
                        action: NextAction::Issue,
                        ..
                    }
                ) && !refresh
            {
                return p.view(
                    self,
                    s.as_ref()
                        .map(|s| parse(serde_json::to_value(&s.workflow)))
                        .transpose()?
                        .unwrap_or_default(),
                );
            } else if refresh && p.original_hash()? == hash && recovery.is_none() {
                req
            } else {
                return Err(StalePredecessor.into());
            }
        } else if matches!(
            req.op,
            Operation::Decide {
                pending_token: Some(_),
                ..
            }
        ) || refresh
        {
            return Err(StalePredecessor.into());
        } else {
            req
        };
        let hash = sha256(&req.canonical_bytes()?);
        if before == n && n > 0 && matches!(req.op, Operation::Start { .. }) {
            return Err(InvalidState.into());
        }
        let pending_delivery = matches!(
            delivery.op,
            Operation::Decide {
                pending_token: Some(_),
                ..
            }
        ) && pending.as_ref().is_some_and(|p| p.generation == observed);
        if (observed != n && !pending_delivery) || before != n {
            return Err(ConcurrentAdvance.into());
        }
        let policy = ProjectPolicy::load(self.project)?;
        if let Operation::Move { .. } = req.op {
            check(!journal.is_some_and(|i| i.commit.generation > n))?;
            return self.relocate(req, s.ok_or(SessionNotFound)?, &local, approved, staged);
        }
        let (kind, dest) = match (&req.op, &s) {
            (
                Operation::Start {
                    storage,
                    destination_id,
                    control_level,
                    ..
                },
                None,
            ) => {
                policy.level(Some(*control_level), None)?;
                (*storage, destination_id.as_str())
            }
            (Operation::Start { .. }, Some(_)) => return Err(InvalidState.into()),
            (_, None) => return Err(SessionNotFound.into()),
            (_, Some(s)) => {
                if req.issued_generation != Some(n)
                    || req.expected_predecessor.as_ref() != Some(&s.workflow.step_id)
                {
                    return Err(StalePredecessor.into());
                }
                (s.locator.storage, s.locator.destination_id.as_str())
            }
        };
        check(!matches!(req.op, Operation::Adopt { .. }))?;
        let (project, path) = self.placement(kind, dest, id)?;
        if let Some(selected) = &s {
            if let Some(v) = clearance {
                if v.parent != identity(&safe(project.root_dir())?)?
                    || v.suffix != path
                    || v.root != selected.locator.root_identity
                {
                    return Err(StaleApproval.into());
                }
                v.recording(Some(&selected.bundle))?;
                v.recheck()?;
            } else if approved.is_none()
                && recovery.is_none()
                && (selected.workflow.outcome == StepOutcome::AwaitingOwner
                    || (kind == StorageKind::Shared && matches!(req.op, Operation::Decide { .. })))
            {
                return Err(ApprovalRequired.into());
            }
        }
        let old = s
            .as_ref()
            .map(|s| canonical(&s.commit).map(|b| sha256(&b)))
            .transpose()?;
        if let Some(i) = journal.as_ref().filter(|i| i.old == old) {
            check(
                i.commit.last_request_sha256 == hash
                    && i.commit.generation == n.checked_add(1).ok_or(InvalidState)?
                    && i.locator.storage == kind
                    && i.locator.destination_id == dest,
            )?;
            let root = resume_root(project, &path, i)?;
            let ctl = safe(
                self.project
                    .dir(&local.split('/').collect::<Vec<_>>(), false),
            )?;
            self.finish(project, &root, &ctl, i, clearance, id)?;
            return Ok(i.commit.last_response.clone());
        }
        if let Some(i) = journal {
            check(old == Some(sha256(&canonical(&i.commit)?)))?;
        }
        let (mut bundle, mut response) = if let Some(mut b) = staged {
            let c: Commit = decode(&b.remove(COMMIT).ok_or(InvalidState)?)?;
            (b, c.last_response)
        } else {
            next(s.as_ref().map(|s| &s.bundle))?
        };
        let w = workflow(&bundle, id)?;
        if let Operation::Start {
            track,
            control_level,
            ..
        } = req.op
        {
            check(track == w.track && control_level == w.control_level)?;
        } else if let Some(s) = &s {
            check(w.track == s.workflow.track && w.control_level == s.workflow.control_level)?;
        }
        let generation = n.checked_add(1).ok_or(InvalidState)?;
        check(response.is_object())?;
        response["generation"] = generation.into();
        let commit = Commit {
            schema: 1,
            generation,
            last_request_sha256: hash,
            last_response: response,
        };
        let bytes = canonical(&commit)?;
        check(bytes.len() <= CAP && bundle.values().all(|v| v.len() <= FILE_CAP))?;
        bundle.insert(COMMIT.into(), bytes);
        let base = safe(project.root_dir())?;
        let mut checked = preflight(
            self.project,
            &base,
            &path,
            kind,
            self.grant.map(|(_, g)| g),
            bundle,
        )?;
        if checked.is_publishable() && clearance.is_none() && approved.is_none() {
            let p = self.stage_preview(req, kind, dest, checked.bundle(), s.as_ref(), &local)?;
            if w.control_level != crate::model::ControlLevel::Yolo {
                return p.view(
                    self,
                    s.as_ref()
                        .map(|s| parse(serde_json::to_value(&s.workflow)))
                        .transpose()?
                        .unwrap_or_default(),
                );
            }
            let (b, a) = self.consume(&p, req, None, &local, s.as_ref())?;
            approved = Some(a);
            checked = preflight(
                self.project,
                &base,
                &path,
                kind,
                self.grant.map(|(_, g)| g),
                b,
            )?;
        }
        if let Some(a) = &approved {
            check(checked.is_publishable())?;
            a.verify(self, checked.bundle(), &commit)?;
        } else {
            authorize(
                &checked,
                clearance,
                &commit,
                s.as_ref().map(|s| s.locator.root_identity.as_str()),
            )?;
        }
        self.install(
            checked,
            Installation {
                project,
                path: &path,
                local: &local,
                old,
                selected: s.as_ref(),
                commit,
                kind,
                dest,
                id,
                approved,
                clearance,
            },
        )
    }
}
