//! Portable decision documents. Reading a receipt never grants authority.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");
use crate::{
    error::WorkflowErrorCode as Error,
    model::*,
    portable::Bundle,
    state::{canonical, sha256},
};
use serde::{Deserialize, Serialize};
use specmark::spec;
use std::collections::BTreeMap;
use vibe_safefs::{identity_key, path_identity_key, split_relative};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EffectAction {
    Diagnose,
    NoncontractUpdate,
    Promote,
    Retire,
    Merge,
    Demote,
    BoundarySelection,
    DestructiveDelete,
    ResolveDivergence,
    ProductFreeze,
    Enroll,
    Publish,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEffect {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactDigest {
    pub path: String,
    pub sha256: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeslopDiffs {
    pub fold: ArtifactDigest,
    pub cleanup: ArtifactDigest,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectManifest {
    pub schema: u32,
    pub action: EffectAction,
    pub selection: Option<String>,
    pub gate_reason: String,
    pub project: String,
    pub destination: String,
    pub session_id: String,
    pub step_id: String,
    pub base_revision: String,
    pub candidate_sha256: Vec<String>,
    pub fold: Vec<FileEffect>,
    pub cleanup: Vec<FileEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deslop_diffs: Option<DeslopDiffs>,
    pub tests: Vec<ArtifactDigest>,
    pub witnesses: Vec<ArtifactDigest>,
    pub skeptic: Vec<ArtifactDigest>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachedProof {
    pub signer_id: String,
    pub signature_hex: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub schema: u32,
    pub effect_manifest_sha256: String,
    pub approval_mode: ControlLevel,
    pub gate_class: GateClass,
    pub provenance: ApprovalProvenance,
    pub actor: String,
    pub proof: Option<DetachedProof>,
}
/// A portable claim cannot grant a write capability, even when authentic.
#[derive(Debug, Eq, PartialEq)]
pub enum ImportStatus {
    AwaitingOwner,
    Verified(ApprovalProvenance),
}

/// Confirm the rebuilt effect, using only keys loaded by the local trust store.
/// The actor names the delivery channel, not the authenticated signer.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
pub fn confirm(
    actual: &crate::gates::ObservedEffect,
    level: ControlLevel,
    submitted: &str,
    actor: &str,
    proof: &[u8],
) -> Result<Receipt, Error> {
    confirm_pinned(
        actual,
        level,
        submitted,
        actor,
        proof,
        &crate::trust::TrustStore::load()?,
    )
}

pub(crate) fn confirm_pinned(
    actual: &crate::gates::ObservedEffect,
    level: ControlLevel,
    submitted: &str,
    actor: &str,
    proof: &[u8],
    pins: &crate::trust::TrustStore,
) -> Result<Receipt, Error> {
    let m = actual.manifest();
    if m.digest()? != submitted {
        return Err(Error::StaleApproval);
    }
    if actor.trim().is_empty() || actual.plan(level) != crate::gates::GatePlan::AwaitingOwner {
        return Err(Error::ApprovalRequired);
    }
    let proof: DetachedProof =
        serde_json::from_slice(proof).map_err(|_| Error::ApprovalRequired)?;
    let provenance = ApprovalProvenance::HumanConfirmed;
    pins.verify(
        m,
        &m.base_revision,
        level,
        actual.class(),
        provenance,
        &proof,
    )?;
    Ok(Receipt {
        schema: 1,
        effect_manifest_sha256: submitted.into(),
        approval_mode: level,
        gate_class: actual.class(),
        provenance,
        actor: "human".into(),
        proof: Some(proof),
    })
}

/// Rebuild from the local recipe and effective level. Human receipts carry their own proof;
/// for automatic receipts an independent import attestation travels separately.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
pub fn validate_import(
    recipe: &crate::gates::Recipe<'_>,
    level: ControlLevel,
    manifest: &[u8],
    receipt: &[u8],
    attestation: Option<&DetachedProof>,
) -> ImportStatus {
    validate_pinned(
        recipe,
        level,
        manifest,
        receipt,
        attestation,
        crate::trust::TrustStore::load().ok().as_ref(),
    )
}

fn validate_pinned(
    recipe: &crate::gates::Recipe<'_>,
    level: ControlLevel,
    manifest: &[u8],
    receipt: &[u8],
    attestation: Option<&DetachedProof>,
    pins: Option<&crate::trust::TrustStore>,
) -> ImportStatus {
    use crate::gates::GatePlan;
    let verify = || {
        let actual = recipe.observe().ok()?;
        let m = actual.manifest();
        let r: Receipt = serde_json::from_slice(receipt).ok()?;
        if m.canonical_bytes().ok()? != manifest
            || r.schema != 1
            || r.effect_manifest_sha256 != sha256(manifest)
            || r.approval_mode != level
            || r.gate_class != actual.class()
        {
            return None;
        }
        let proof = match actual.plan(level) {
            GatePlan::AwaitingOwner
                if r.provenance == ApprovalProvenance::HumanConfirmed && r.actor == "human" =>
            {
                r.proof.as_ref()?
            }
            GatePlan::Automatic(p)
                if p == r.provenance && r.actor == "system" && r.proof.is_none() =>
            {
                attestation?
            }
            _ => return None,
        };
        pins?
            .verify(
                m,
                &m.base_revision,
                level,
                actual.class(),
                r.provenance,
                proof,
            )
            .ok()?;
        Some(r.provenance)
    };
    verify().map_or(ImportStatus::AwaitingOwner, ImportStatus::Verified)
}

#[cfg(all(test, unix))]
mod tests;

pub(crate) fn is_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
pub(crate) fn valid_path(path: &str) -> Result<(), Error> {
    split_relative(path).map_err(|_| Error::UnsafePath)?;
    if path.split('/').any(|p| identity_key(p) == ".git") {
        return Err(Error::UnsafePath);
    }
    Ok(())
}
// Check directory prefixes too: e.g. Foo/a and foo/b cannot be portably materialized.
fn unique_paths<'a>(paths: impl Iterator<Item = &'a str>) -> Result<(), Error> {
    let mut names = BTreeMap::new();
    for path in paths {
        valid_path(path)?;
        for end in path.match_indices('/').map(|(i, _)| i).chain([path.len()]) {
            let prefix = &path[..end];
            let leaf = end == path.len();
            if let Some(old) = names.insert(path_identity_key(prefix), (prefix, leaf))
                && (leaf || old != (prefix, false))
            {
                return Err(Error::UnsafePath);
            }
        }
    }
    Ok(())
}
impl EffectManifest {
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut m = self.clone();
        if m.schema != 1
            || [
                &m.project,
                &m.destination,
                &m.session_id,
                &m.step_id,
                &m.base_revision,
                &m.gate_reason,
            ]
            .iter()
            .any(|s| s.is_empty() || s.contains(char::is_control))
        {
            return Err(Error::InvalidState);
        }
        m.candidate_sha256.sort_unstable();
        if m.candidate_sha256.windows(2).any(|p| p[0] == p[1])
            || !m.candidate_sha256.iter().all(|d| is_hash(d))
        {
            return Err(Error::InvalidState);
        }
        for rows in [&mut m.fold, &mut m.cleanup] {
            rows.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        }
        for rows in [&mut m.tests, &mut m.witnesses, &mut m.skeptic] {
            rows.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        }
        let files = m.fold.iter().chain(&m.cleanup);
        if (m.step_id == "deslop-apply") != m.deslop_diffs.is_some() {
            return Err(Error::InvalidState);
        }
        let artifacts = m
            .tests
            .iter()
            .chain(&m.witnesses)
            .chain(&m.skeptic)
            .chain(m.deslop_diffs.iter().flat_map(|d| [&d.fold, &d.cleanup]));
        if files
            .clone()
            .any(|f| f.before == f.after || f.before.iter().chain(&f.after).any(|s| !is_hash(s)))
            || artifacts.clone().any(|a| !is_hash(&a.sha256))
        {
            return Err(Error::InvalidState);
        }
        unique_paths(
            files
                .map(|f| f.path.as_str())
                .chain(artifacts.map(|a| a.path.as_str())),
        )?;
        canonical(&m).map_err(|e| e.code)
    }
    pub fn digest(&self) -> Result<String, Error> {
        Ok(sha256(&self.canonical_bytes()?))
    }
    /// A read-only view over the exact bytes being considered, not an input to their hash.
    pub fn decision_sheet(&self) -> Result<String, Error> {
        let bytes = self.canonical_bytes()?;
        Ok(format!(
            "# DECISION-SHEET.md\n\neffect_manifest_sha256: {}\n\n{}\n",
            sha256(&bytes),
            std::str::from_utf8(&bytes).map_err(|_| Error::InvalidState)?
        ))
    }
}
/// Admit only the canonical payload under its own hash. Receipts are detached *claims*;
/// the referenced manifest must travel in the same generation. This does not authenticate them.
pub(crate) fn effect_member(bundle: &Bundle, path: &str) -> bool {
    let mut parts = path.split('/');
    let (Some("effects"), Some(id), Some(name), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    if !is_hash(id) {
        return false;
    }
    let Some(bytes) = bundle.get(path) else {
        return false;
    };
    match name {
        "effect_manifest.json" => {
            sha256(bytes) == id
                && serde_json::from_slice::<EffectManifest>(bytes)
                    .ok()
                    .and_then(|m| m.canonical_bytes().ok())
                    .as_ref()
                    == Some(bytes)
        }
        "receipt.json" => {
            bundle.contains_key(&format!("effects/{id}/effect_manifest.json"))
                && serde_json::from_slice::<Receipt>(bytes)
                    .is_ok_and(|r| r.schema == 1 && r.effect_manifest_sha256 == id)
        }
        _ => false,
    }
}
