//! An import is a local observation, not a replay of the exporting checkout's operation.
use super::*;
use crate::decision::{DetachedProof, EffectAction, EffectManifest};
use crate::gates::{Evidence, RecipeStep};
use crate::model::ApprovalProvenance;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Adoption {
    generation: u64,
    snapshot: String,
    provenance: Option<ApprovalProvenance>,
}
impl Selected {
    pub(super) fn imported_generation(&self) -> bool {
        self.locator
            .import
            .as_ref()
            .is_some_and(|a| a.generation == self.commit.generation)
    }
}
impl Store<'_> {
    pub(super) fn import_root(&self, id: &str) -> Result<Option<(&Project, Pinned, Locator)>> {
        let (kind, dest) = self
            .grant
            .map_or((StorageKind::Shared, "shared"), |(id, _)| {
                (StorageKind::Custom, id)
            });
        let (p, path) = self.placement(kind, dest, id)?;
        let Some(root) = safe(p.dir_if_present(&path.split('/').collect::<Vec<_>>()))? else {
            return Ok(None);
        };
        let loc = Locator {
            schema: 1,
            import: None,
            storage: kind,
            destination_id: dest.into(),
            root_identity: identity(&root)?,
        };
        Ok(Some((p, root, loc)))
    }
    fn discover(&self, id: &str, local: &str) -> Result<Selected> {
        for name in [INTENT, "move.json", "pending.json"] {
            if safe(
                self.project
                    .read_file_bounded(&format!("{local}/{name}"), 4 * CAP),
            )?
            .is_some()
            {
                return Err(SessionNotFound.into());
            }
        }
        let (p, root, loc) = self.import_root(id)?.ok_or(SessionNotFound)?;
        let s = self.read_snapshot(p, &root, id, loc)?;
        let mut b = s.bundle.clone();
        b.insert(COMMIT.into(), canonical(&s.commit)?);
        preflight(
            self.project,
            &root,
            "",
            s.locator.storage,
            self.grant.map(|(_, g)| g),
            b,
        )?;
        check(identity(&root)? == s.locator.root_identity)?;
        Ok(s)
    }
    pub(super) fn apply_adoption(&self, s: &mut Selected) -> Result<()> {
        if let Some(a) = &s.locator.import {
            check(s.commit.generation >= a.generation)?;
            if s.imported_generation() {
                check(a.snapshot == publish::source_digest(Some(s))?)?;
                if a.provenance.is_none()
                    || self.target(s).observe()?.manifest().base_revision
                        != s.workflow.base_revision
                {
                    s.workflow.outcome = StepOutcome::AwaitingOwner;
                }
            }
        }
        Ok(())
    }
    pub(super) fn import_view(&self, s: &Selected, v: &mut Value) -> Result<()> {
        if let Some(a) = &s.locator.import
            && s.imported_generation()
        {
            v["imported_commit_sha256"] = sha256(&canonical(&s.commit)?).into();
            v["import_provenance"] = parse(serde_json::to_value(a.provenance))?;
        }
        Ok(())
    }
    pub(super) fn import_status(&self, id: &str, local: &str) -> Result<Value> {
        let s = self.discover(id, local)?;
        let mut v = parse(serde_json::to_value(&s.workflow))?;
        if self.claim(&s, None, None).is_none() {
            v["outcome"] = "awaiting-owner".into();
        }
        v["generation"] = s.commit.generation.into();
        v["imported_commit_sha256"] = sha256(&canonical(&s.commit)?).into();
        v["adopted"] = false.into();
        Ok(v)
    }
    fn target(&self, s: &Selected) -> Recipe<'_> {
        Recipe {
            consumer: self.project,
            staging: self.project,
            evidence_root: self.project,
            destination: Destination::Shared,
            operation: RecipeStep::Builtin(EffectAction::Publish),
            session_id: s.workflow.session_id.clone(),
            step_id: s.workflow.step_id.clone(),
            candidates: vec![],
            fold: vec![],
            cleanup: vec![],
            tests: vec![],
            evidence: Evidence::default(),
        }
    }
    fn claim(
        &self,
        s: &Selected,
        recipe: Option<&Recipe>,
        attestation: Option<&DetachedProof>,
    ) -> Option<ApprovalProvenance> {
        let w = &s.workflow;
        let target = self.target(s);
        let r = recipe.unwrap_or(&target);
        if r.consumer.root_identity().ok()? != self.project.root_identity().ok()?
            || r.session_id != w.session_id
            || r.step_id != w.step_id
        {
            return None;
        }
        let actual = r.observe().ok()?;
        let mut expected = actual.manifest().clone();
        if expected.base_revision != w.base_revision {
            return None;
        }
        if recipe.is_none() {
            let digest = sha256(&canonical(&s.commit).ok()?);
            let mut candidates = s
                .bundle
                .iter()
                .filter(|(k, _)| k.ends_with("/effect_manifest.json"))
                .filter_map(|(_, v)| serde_json::from_slice::<EffectManifest>(v).ok())
                .filter(|m| {
                    m.selection.as_ref() == Some(&digest)
                        && m.gate_reason.starts_with("publication-v1 ")
                });
            let m = candidates.next()?;
            if candidates.next().is_some() {
                return None;
            }
            let dir = format!("effects/{}/", m.digest().ok()?);
            expected.tests = s
                .bundle
                .iter()
                .filter(|(k, _)| !k.starts_with(&dir))
                .map(|(path, b)| crate::decision::ArtifactDigest {
                    path: path.clone(),
                    sha256: sha256(b),
                })
                .collect();
            expected.selection = Some(digest);
            expected.destination = m.destination.clone(); // historical source binding, never a local grant
            expected.gate_reason = m.gate_reason.clone();
            if expected != m {
                return None;
            }
        }
        let dir = format!("effects/{}", expected.digest().ok()?);
        let receipt: Receipt = decode(s.bundle.get(&format!("{dir}/receipt.json"))?).ok()?;
        let proof = match actual.plan(w.control_level) {
            GatePlan::AwaitingOwner
                if receipt.actor == "human"
                    && receipt.provenance == ApprovalProvenance::HumanConfirmed =>
            {
                receipt.proof.as_ref()?
            }
            GatePlan::Automatic(p)
                if receipt.actor == "system"
                    && receipt.proof.is_none()
                    && receipt.provenance == p =>
            {
                attestation?
            }
            _ => return None,
        };
        if receipt.approval_mode != w.control_level || receipt.gate_class != actual.class() {
            return None;
        }
        let pins = TrustStore::load().ok();
        let pins = pins.as_ref();
        #[cfg(test)]
        let pins = self.test_pins.or(pins);
        pins?
            .verify(
                &expected,
                &w.base_revision,
                w.control_level,
                actual.class(),
                receipt.provenance,
                proof,
            )
            .ok()?;
        Some(receipt.provenance)
    }
    /// Adopt exactly the inspected generation. A local recipe and detached attestation may
    /// authenticate a historical claim; neither is clearance for a new effect.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE"
    )]
    pub fn adopt_import(
        &self,
        req: &MutationRequest,
        observed: u64,
        recipe: Option<&Recipe>,
        attestation: Option<&DetachedProof>,
    ) -> Result<Value> {
        req.canonical_bytes()?;
        let Operation::Adopt {
            imported_commit_sha256,
        } = &req.op
        else {
            return Err(InvalidState.into());
        };
        let id = &req.session_id;
        let local = self.local(id)?;
        let before = self.discover(id, &local)?;
        let snapshot = publish::source_digest(Some(&before))?;
        let _lock = safe(self.project.try_lock(&format!("workflow-{id}.lock")))?
            .ok_or(ConcurrentAdvance)?;
        let mut s = self.discover(id, &local)?;
        check(
            before.locator == s.locator
                && snapshot == publish::source_digest(Some(&s))?
                && sha256(&canonical(&s.commit)?) == *imported_commit_sha256
                && observed == s.commit.generation
                && req.issued_generation == Some(observed)
                && req.expected_predecessor.as_ref() == Some(&s.workflow.step_id),
        )?;
        let policy = ProjectPolicy::load(self.project)?;
        policy.level(Some(s.workflow.control_level), None)?;
        s.locator.import = Some(Adoption {
            generation: observed,
            snapshot,
            provenance: self.claim(&s, recipe, attestation),
        });
        let bytes = canonical(&s.locator)?;
        let ctl = safe(
            self.project
                .dir(&local.split('/').collect::<Vec<_>>(), true),
        )?;
        match safe(self.project.read_file_bounded_in(&ctl, LOC, CAP))? {
            Some(existing) => check(existing == bytes)?,
            None => {
                (self.checkpoint)("adopt-before-select");
                let again = self.discover(id, &local)?;
                check(
                    again.locator == before.locator
                        && publish::source_digest(Some(&again))?
                            == publish::source_digest(Some(&before))?
                        && self.claim(&again, recipe, attestation)
                            == s.locator.import.as_ref().and_then(|a| a.provenance),
                )?;
                io::switch(self.project, &ctl, LOC, &bytes, None)?;
                (self.checkpoint)("adopt-selected");
            }
        }
        self.status(id)
    }
}
