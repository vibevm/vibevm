//! Local pending pointers never select a published generation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");
use super::*;
use crate::{
    decision::{DetachedProof, EffectManifest},
    model::ControlLevel,
    publication,
};

const PENDING: &str = "pending.json";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pending {
    pub original: MutationRequest,
    pub storage: StorageKind,
    pub destination: String,
    stage: String,
    identity: String,
    pub generation: u64,
    manifest: EffectManifest,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Approval {
    original: MutationRequest,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    require_owner: bool,
    previous: String,
    token: String,
    decision: Option<String>,
    manifest: EffectManifest,
    receipt: Receipt,
}
fn destination(dest: &str, base: &Pinned, parent: &Pinned, missing: &[&str]) -> Result<String> {
    Ok(format!(
        "{}:{}:{}:{}",
        dest,
        identity(base)?,
        identity(parent)?,
        missing.join("/")
    ))
}
pub(super) fn source_digest(s: Option<&Selected>) -> Result<String> {
    Ok(s.map(|s| {
        canonical(&(
            sha256(&canonical(&s.commit)?),
            s.bundle
                .iter()
                .map(|(k, v)| (k, sha256(v)))
                .collect::<BTreeMap<_, _>>(),
        ))
        .map(|b| sha256(&b))
    })
    .transpose()?
    .unwrap_or_else(|| "absent".into()))
}
impl Approval {
    pub(super) fn check_source(&self, s: Option<&Selected>) -> Result<()> {
        if source_digest(s)? != self.previous {
            return Err(StaleApproval.into());
        }
        Ok(())
    }
    pub(super) fn check_target(
        &self,
        dest: &str,
        project: &Project,
        parent: &Pinned,
        missing: &[&str],
    ) -> Result<()> {
        if self.manifest.destination
            != destination(dest, &safe(project.root_dir())?, parent, missing)?
        {
            return Err(StaleApproval.into());
        }
        Ok(())
    }
    pub(super) fn replay(&self, hash: &str) -> bool {
        self.decision.as_deref() == Some(hash)
    }
    pub(super) fn verify(&self, store: &Store, bundle: &Bundle, commit: &Commit) -> Result<()> {
        let manifest = &self.manifest;
        let digest = manifest.digest()?;
        let mut b = bundle.clone();
        let dir = format!("effects/{digest}");
        check(
            b.remove(&format!("{dir}/effect_manifest.json")) == Some(manifest.canonical_bytes()?)
                && b.remove(&format!("{dir}/receipt.json")) == Some(canonical(&self.receipt)?),
        )?;
        check(
            b.remove(COMMIT) == Some(canonical(commit)?)
                && manifest.selection.as_ref() == Some(&sha256(&canonical(commit)?)),
        )?;
        check(commit.last_request_sha256 == sha256(&self.original.canonical_bytes()?))?;
        check(
            manifest.tests.len() == b.len()
                && manifest
                    .tests
                    .iter()
                    .all(|a| b.get(&a.path).is_some_and(|v| sha256(v) == a.sha256)),
        )?;
        let w = workflow(&b, &manifest.session_id)?;
        b.insert(COMMIT.into(), canonical(commit)?);
        if publication::manifest(
            store.project,
            &self.original,
            &w,
            manifest.destination.clone(),
            &self.previous,
            &b,
            commit.generation,
        )? != *manifest
        {
            return Err(StaleApproval.into());
        }
        let verified = store.receipt(
            manifest,
            if self.require_owner {
                ControlLevel::Strict
            } else {
                w.control_level
            },
            self.receipt.proof.clone(),
        )?;
        check(verified == self.receipt)
    }
}
impl Pending {
    fn token(&self) -> Result<String> {
        Ok(sha256(&canonical(&(
            self.manifest.digest()?,
            &self.identity,
        ))?))
    }
    pub(super) fn view(&self, store: &Store, mut v: Value) -> Result<Value> {
        let (p, path) =
            store.placement(self.storage, &self.destination, &self.original.session_id)?;
        v["outcome"] = "awaiting-owner".into();
        v["session_id"] = self.original.session_id.clone().into();
        v["step_id"] = self.manifest.step_id.clone().into();
        v["generation"] = (self.generation - 1).into();
        v["issued_generation"] = self.generation.into();
        v["pending_token"] = self.token()?.into();
        v["effect_manifest_sha256"] = self.manifest.digest()?.into();
        v["decision_sheet"] = self.manifest.decision_sheet()?.into();
        v["local_destination"] = p.root_path().join(path).display().to_string().into();
        Ok(v)
    }
    pub(super) fn automatic(&self, local: &Store, dir: &str) -> Result<bool> {
        let mode = match self.original.op {
            Operation::Start { control_level, .. } => control_level,
            _ => {
                let s = local
                    .selected(&self.original.session_id, dir)?
                    .ok_or(InvalidState)?;
                if s.imported_generation() {
                    return Ok(false);
                }
                s.workflow.control_level
            }
        };
        Ok(mode == ControlLevel::Yolo)
    }
    pub(super) fn original_hash(&self) -> Result<String> {
        Ok(sha256(&self.original.canonical_bytes()?))
    }
}
impl Store<'_> {
    fn receipt(
        &self,
        m: &EffectManifest,
        mode: ControlLevel,
        proof: Option<DetachedProof>,
    ) -> Result<Receipt> {
        #[cfg(test)]
        if self.test_pins.is_some() {
            return publication::receipt(m, mode, proof, self.test_pins);
        }
        let pins = proof.as_ref().map(|_| TrustStore::load()).transpose()?;
        publication::receipt(m, mode, proof, pins.as_ref())
    }
    pub(super) fn pending(&self, local: &str, n: u64) -> Result<Option<Pending>> {
        let p = safe(
            self.project
                .read_file_bounded(&format!("{local}/{PENDING}"), 4 * CAP),
        )?
        .map(|b| decode::<Pending>(&b))
        .transpose()?;
        Ok(p.filter(|p| n.checked_add(1) == Some(p.generation)))
    }
    fn preview_manifest(
        &self,
        req: &MutationRequest,
        kind: StorageKind,
        dest: &str,
        b: &Bundle,
        s: Option<&Selected>,
        generation: u64,
    ) -> Result<EffectManifest> {
        let (target, path) = self.placement(kind, dest, &req.session_id)?;
        let w = wire::workflow_payload(b, &req.session_id)?;
        let base = safe(target.root_dir())?;
        let checked = preflight(
            self.project,
            &base,
            &path,
            kind,
            self.grant.map(|(_, g)| g),
            b.clone(),
        )?;
        if !checked.is_publishable() {
            return Err(StaleApproval.into());
        }
        let destination = checked.install(|parent, missing, _| {
            if matches!(req.op, Operation::Move { .. }) {
                if missing.is_empty() {
                    return Err(UnsafePath.into());
                }
                return destination(dest, &base, &parent, missing);
            }
            if s.is_none() && missing.is_empty() {
                return Err(StaleApproval.into());
            }
            if let Some(s) = s
                && (!missing.is_empty() || identity(&parent)? != s.locator.root_identity)
            {
                return Err(StaleApproval.into());
            }
            destination(dest, &base, &parent, missing)
        })?;
        let previous = source_digest(s)?;
        publication::manifest(self.project, req, &w, destination, &previous, b, generation)
    }
    pub(super) fn stage_preview(
        &self,
        req: &MutationRequest,
        kind: StorageKind,
        dest: &str,
        b: &Bundle,
        s: Option<&Selected>,
        local: &str,
    ) -> Result<Pending> {
        let commit: Commit = decode(b.get(COMMIT).ok_or(InvalidState)?)?;
        let w = wire::workflow_payload(b, &req.session_id)?;
        // Only fields derived from the approved frontier can enter the commit response.
        let result = commit.last_response.as_object().ok_or(InvalidState)?;
        let view = parse(serde_json::to_value(&w))?;
        check(result.iter().all(|(k, v)| {
            k == "generation"
                || (k == "history_erased"
                    && *v == false
                    && matches!(req.op, Operation::Move { .. }))
                || (matches!(k.as_str(), "session_id" | "step_id" | "prompt" | "outcome")
                    && view.get(k) == Some(v))
        }))?;
        check(!b.contains_key("effect_manifest.json") && !b.contains_key("receipt.json"))?;
        if let Some(s) = s {
            check(
                s.bundle
                    .iter()
                    .filter(|(k, _)| k.starts_with("effects/"))
                    .all(|(k, v)| b.get(k) == Some(v)),
            )?;
        }
        let stage = stage_name()?;
        let ctl = safe(
            self.project
                .dir(&local.split('/').collect::<Vec<_>>(), true),
        )?;
        self.private_candidate(local, &stage, b)?;
        let mut pending = Pending {
            original: req.clone(),
            storage: kind,
            destination: dest.into(),
            stage,
            identity: String::new(),
            generation: commit.generation,
            manifest: self.preview_manifest(req, kind, dest, b, s, commit.generation)?,
        };
        let root = safe(ctl.create_child_exclusive(&pending.stage))?;
        sync(&ctl)?;
        for (k, v) in b {
            write(self.project, &root, k, v, None)?;
        }
        pending.identity = identity(&root)?;
        let bytes = canonical(&pending)?;
        check(bytes.len() <= 4 * CAP)?;
        write(self.project, &ctl, PENDING, &bytes, None)?;
        Ok(pending)
    }
    fn private_candidate(&self, local: &str, name: &str, b: &Bundle) -> Result<()> {
        safe(vibe_safefs::ensure_safe_component(name))?;
        let mut paths = vec![format!("{local}/{name}/")];
        paths.extend(b.keys().map(|k| format!("{local}/{name}/{k}")));
        self.private_paths(&paths.iter().map(String::as_str).collect::<Vec<_>>())
    }
    fn candidate(&self, p: &Pending, local: &str, s: Option<&Selected>) -> Result<Bundle> {
        safe(vibe_safefs::ensure_safe_component(&p.stage))?;
        let root = safe(
            self.project.dir(
                &format!("{local}/{}", p.stage)
                    .split('/')
                    .collect::<Vec<_>>(),
                false,
            ),
        )?;
        check(identity(&root)? == p.identity)?;
        let b = load_tree(self.project, &root)?;
        self.private_candidate(local, &p.stage, &b)?;
        if self.preview_manifest(&p.original, p.storage, &p.destination, &b, s, p.generation)?
            != p.manifest
        {
            return Err(StaleApproval.into());
        }
        Ok(b)
    }
    pub(super) fn consume(
        &self,
        p: &Pending,
        req: &MutationRequest,
        proof: Option<&[u8]>,
        local: &str,
        s: Option<&Selected>,
    ) -> Result<(Bundle, Approval)> {
        let mut b = self.candidate(p, local, s)?;
        let m = &p.manifest;
        let (decision, proof) = match &req.op {
            Operation::Decide {
                pending_token,
                expected_manifest_sha256,
                proof_sha256,
                ..
            } => {
                if req.expected_predecessor.as_ref() != Some(&m.step_id)
                    || req.issued_generation != Some(p.generation)
                    || pending_token.as_ref() != Some(&p.token()?)
                    || *expected_manifest_sha256 != m.digest()?
                {
                    return Err(StaleApproval.into());
                }
                let bytes = proof.ok_or(ApprovalRequired)?;
                if sha256(bytes) != *proof_sha256 {
                    return Err(ApprovalRequired.into());
                }
                (
                    Some(sha256(&req.canonical_bytes()?)),
                    Some(serde_json::from_slice(bytes).map_err(|_| ApprovalRequired)?),
                )
            }
            _ => (None, None),
        };
        let commit: Commit = decode(b.get(COMMIT).ok_or(InvalidState)?)?;
        check(
            commit.generation == p.generation && commit.last_request_sha256 == p.original_hash()?,
        )?;
        let mode = wire::workflow_payload(&b, &p.original.session_id)?.control_level;
        let require_owner = s.is_some_and(Selected::imported_generation);
        let receipt = self.receipt(
            m,
            if require_owner {
                ControlLevel::Strict
            } else {
                mode
            },
            proof,
        )?;
        publication::seal(&mut b, m, &receipt)?;
        let a = Approval {
            require_owner,
            original: p.original.clone(),
            previous: source_digest(s)?,
            manifest: m.clone(),
            token: p.token()?,
            decision,
            receipt,
        };
        a.verify(self, &b, &commit)?;
        Ok((b, a))
    }
}

impl Store<'_> {
    /// Consume an existing publication preview; never evaluate another frontier step.
    pub fn decide_pending(
        &self,
        req: &MutationRequest,
        observed: u64,
        proof: &[u8],
    ) -> Result<Value> {
        check(matches!(
            req.op,
            Operation::Decide {
                pending_token: Some(_),
                ..
            }
        ))?;
        self.transition(req, observed, None, Some(proof), false, |_| {
            Err(StalePredecessor.into())
        })
    }
    /// Explicitly rebuild an original operation whose proposed inputs have changed.
    pub fn refresh_pending(
        &self,
        req: &MutationRequest,
        observed: u64,
        next: impl FnOnce(Option<&Bundle>) -> Result<(Bundle, Value)>,
    ) -> Result<Value> {
        self.transition(req, observed, None, None, true, next)
    }
}
