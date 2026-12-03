//! The locator selects a store; only its commit selects a generation.
mod io;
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
use io::{
    authorize, child_id, decode, durable, identity, load_tree, resume_root, safe, stage_name,
    switch, sync, write,
};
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
}
impl<'a> Store<'a> {
    pub fn new(project: &'a Project) -> Self {
        Self {
            project,
            grant: None,
            checkpoint: |_| {},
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
        let s = self
            .selected(session_id, &self.local(session_id)?)?
            .ok_or(SessionNotFound)?;
        let mut v = parse(serde_json::to_value(s.workflow))?;
        v["generation"] = s.commit.generation.into();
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
        if before == n && n > 0 && matches!(req.op, Operation::Start { .. }) {
            return Err(InvalidState.into());
        }
        if observed != n || before != n {
            return Err(ConcurrentAdvance.into());
        }
        let policy = ProjectPolicy::load(self.project)?;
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
        // Move and explicit adoption need their own locator-switch protocols.
        check(!matches!(
            req.op,
            Operation::Move { .. } | Operation::Adopt { .. }
        ))?;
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
            } else if selected.workflow.outcome == StepOutcome::AwaitingOwner
                || kind == StorageKind::Shared
            {
                return Err(ApprovalRequired.into());
            }
        }
        let old = s
            .as_ref()
            .map(|s| canonical(&s.commit).map(|b| sha256(&b)))
            .transpose()?;
        let pending = safe(
            self.project
                .read_file_bounded(&format!("{local}/{INTENT}"), 4 * CAP),
        )?
        .map(|b| decode::<Intent>(&b))
        .transpose()?;
        if let Some(i) = pending.as_ref().filter(|i| i.old == old) {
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
        if let Some(i) = pending {
            check(old == Some(sha256(&canonical(&i.commit)?)))?;
        }
        let (mut bundle, mut response) = next(s.as_ref().map(|s| &s.bundle))?;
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
        let checked = preflight(
            self.project,
            &base,
            &path,
            kind,
            self.grant.map(|(_, g)| g),
            bundle,
        )?;
        authorize(
            &checked,
            clearance,
            &commit,
            s.as_ref().map(|s| s.locator.root_identity.as_str()),
        )?;
        checked.install(|mut root, missing, bundle| {
            if n == 0 && missing.is_empty() {
                return Err(UnsafePath.into());
            }
            let bootstrap_stage = (n == 0).then(stage_name).transpose()?;
            for (ix, p) in missing.iter().enumerate() {
                let child = if let Some(name) = &bootstrap_stage
                    && ix + 1 == missing.len()
                {
                    safe(root.create_child_exclusive(name))?
                } else {
                    safe(root.ensure_child(p))?
                };
                sync(&root)?;
                root = child;
            }
            let locator = Locator {
                schema: 1,
                storage: kind,
                destination_id: dest.into(),
                root_identity: identity(&root)?,
            };
            check(s.as_ref().is_none_or(|s| s.locator == locator))?;
            let gens = safe(root.ensure_child("generations"))?;
            sync(&root)?;
            let stage = stage_name()?;
            let staged = safe(gens.create_child_exclusive(&stage))?;
            sync(&gens)?;
            let mut files = BTreeMap::new();
            for (p, bytes) in bundle.iter().filter(|(p, _)| *p != COMMIT) {
                write(project, &staged, p, bytes, None)?;
                files.insert(p.clone(), sha256(bytes));
            }
            let i = Intent {
                old,
                bootstrap_stage,
                locator,
                commit,
                identity: child_id(&gens, &stage)?,
                stage,
                files,
            };
            let journal = canonical(&i)?;
            check(journal.len() <= 4 * CAP)?;
            write(
                self.project,
                &safe(self.project.root_dir())?,
                &format!("{local}/{INTENT}"),
                &journal,
                None,
            )?;
            let ctl = safe(
                self.project
                    .dir(&local.split('/').collect::<Vec<_>>(), false),
            )?;
            let root = resume_root(project, &path, &i)?;
            self.finish(project, &root, &ctl, &i, clearance, id)?;
            Ok(i.commit.last_response)
        })
    }
    fn finish(
        &self,
        p: &Project,
        root: &Pinned,
        ctl: &Pinned,
        i: &Intent,
        clearance: Option<&VerifiedPublication>,
        id: &str,
    ) -> Result<()> {
        check(identity(root)? == i.locator.root_identity)?;
        let gens = safe(root.open_child("generations"))?;
        let number = i.commit.generation.to_string();
        let installed = safe(gens.open_child_checked(&number))?.is_some();
        let source = if installed { &number } else { &i.stage };
        let state = safe(gens.inspect_child_state(source))?.ok_or(InvalidState)?;
        check(state.identity.as_str() == i.identity)?;
        let mut b = load_tree(p, &safe(gens.open_child(source))?)?;
        check(
            b.len() == i.files.len() && b.iter().all(|(k, v)| i.files.get(k) == Some(&sha256(v))),
        )?;
        workflow(&b, id)?;
        let bytes = canonical(&i.commit)?;
        check(bytes.len() <= CAP)?;
        b.insert(COMMIT.into(), bytes.clone());
        let checked = preflight(
            self.project,
            root,
            "",
            i.locator.storage,
            self.grant.map(|(_, g)| g),
            b,
        )?;
        authorize(
            &checked,
            clearance,
            &i.commit,
            Some(&i.locator.root_identity),
        )?;
        checked.install(|root, _, bundle| {
            let journal = canonical(i)?;
            let j = Some((self.project, ctl, journal.as_slice()));
            if !installed {
                #[cfg(target_os = "linux")]
                safe(gens.retire_directory_noreplace_to(&gens, source, &number, &state))?;
                #[cfg(not(target_os = "linux"))]
                durable(
                    safe(gens.rename_child_noreplace_to_durable(&gens, source, &number, &state))?,
                    j,
                )?;
            }
            durable(gens.sync_directory(), j)?;
            check(child_id(&gens, &number)? == i.identity)?;
            let actual = load_tree(p, &safe(gens.open_child(&number))?)?;
            check(
                actual.len() + 1 == bundle.len()
                    && actual.iter().all(|(k, v)| bundle.get(k) == Some(v)),
            )?;
            (self.checkpoint)("installed");
            let current = safe(p.read_file_bounded_in(&root, COMMIT, CAP))?;
            if current.as_deref() != Some(&bytes) {
                check(current.as_ref().map(|v| sha256(v)) == i.old)?;
                if let Some(v) = clearance {
                    v.recheck()?;
                }
                switch(p, &root, COMMIT, &bytes, j)?;
            }
            (self.checkpoint)("committed");
            let loc = canonical(&i.locator)?;
            let selected = safe(self.project.read_file_bounded_in(ctl, LOC, CAP))?;
            if selected.is_none() && i.old.is_none() {
                switch(self.project, ctl, LOC, &loc, j)?;
            } else {
                check(selected.as_ref() == Some(&loc))?;
            }
            (self.checkpoint)("selected");
            Ok(())
        })
    }
}
