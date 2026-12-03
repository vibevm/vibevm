//! Verification only: a valid signature does not select a policy or advance a step.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");
use crate::{
    decision::{DetachedProof, EffectManifest},
    error::WorkflowErrorCode as Error,
    model::{ApprovalProvenance, ControlLevel, GateClass},
    state::canonical,
};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::Serialize;
use specmark::spec;
use std::collections::BTreeMap;

/// The exact bytes an independent signer approves. Use the rebuilt manifest,
/// observed HEAD and resolved gate; for an import retain its original provenance.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
pub fn decision_bytes(
    manifest: &EffectManifest,
    current_head: &str,
    approval_mode: ControlLevel,
    gate_class: GateClass,
    provenance: ApprovalProvenance,
) -> Result<Vec<u8>, Error> {
    #[derive(Serialize)]
    struct Envelope<'a> {
        protocol: &'static str,
        project: &'a str,
        session_id: &'a str,
        step_id: &'a str,
        base_revision: &'a str,
        effect_manifest_sha256: String,
        approval_mode: ControlLevel,
        gate_class: GateClass,
        provenance: ApprovalProvenance,
    }
    if manifest.base_revision != current_head {
        return Err(Error::StaleApproval);
    }
    canonical(&Envelope {
        protocol: "vibe-workflow-decision-v1",
        project: &manifest.project,
        session_id: &manifest.session_id,
        step_id: &manifest.step_id,
        base_revision: current_head,
        effect_manifest_sha256: manifest.digest()?,
        approval_mode,
        gate_class,
        provenance,
    })
    .map_err(|e| e.code)
}

pub(crate) fn decode<const N: usize>(text: &str) -> Result<[u8; N], Error> {
    if text.len() != 2 * N || !text.is_ascii() {
        return Err(Error::ApprovalRequired);
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let pair = &text[2 * i..2 * i + 2];
        if !pair.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::ApprovalRequired);
        }
        *byte = u8::from_str_radix(pair, 16).map_err(|_| Error::ApprovalRequired)?;
    }
    Ok(bytes)
}

/// Public verification keys from the fixed signer file in the launcher-selected home.
pub struct TrustStore(BTreeMap<String, [u8; 32]>);

impl TrustStore {
    /// Read `~/.vibe/trust/workflow-signers.toml` through held directory handles.
    /// A trusted launcher must select the home and prevent the requester from replacing
    /// the store or its ancestors. Keep the private signing key outside the agent environment.
    /// Unix 0700/0600 checks exclude other users, not an unrestricted same-UID shell;
    /// protect against the latter using an independent OS sandbox or account boundary.
    /// Non-Unix systems refuse until equivalent ACL checks are available.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
    pub fn load() -> Result<Self, Error> {
        let home = vibe_core::settings::home_dir()
            .filter(|p| p.is_absolute())
            .ok_or(Error::ApprovalRequired)?;
        let home = vibe_safefs::Project::open(&home)
            .and_then(|p| p.root_dir())
            .map_err(|_| Error::ApprovalRequired)?;
        Self::read_store(&home)
    }

    fn parse(text: &str) -> Result<Self, Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Store {
            schema: u32,
            signers: Vec<Signer>,
        }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Signer {
            id: String,
            public_key_hex: String,
        }
        let store: Store = toml::from_str(text).map_err(|_| Error::ApprovalRequired)?;
        let mut keys = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        if store.schema != 1 || store.signers.is_empty() {
            return Err(Error::ApprovalRequired);
        }
        for row in store.signers {
            let key = decode(&row.public_key_hex)?;
            if row.id.trim().is_empty()
                || row.id.contains(char::is_control)
                || !seen.insert(key)
                || keys.insert(row.id, key).is_some()
            {
                return Err(Error::ApprovalRequired);
            }
        }
        Ok(Self(keys))
    }

    /// Authenticate a detached proof. The digest is computed here, never taken from a receipt.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
    pub fn verify(
        &self,
        manifest: &EffectManifest,
        current_head: &str,
        mode: ControlLevel,
        class: GateClass,
        provenance: ApprovalProvenance,
        proof: &DetachedProof,
    ) -> Result<(), Error> {
        let bytes = decision_bytes(manifest, current_head, mode, class, provenance)?;
        self.verify_frame(&bytes, &proof.signer_id, &proof.signature_hex)
    }

    pub(crate) fn matches_key(&self, id: &str, key: &[u8; 32]) -> bool {
        self.0.get(id) == Some(key)
    }

    #[cfg(test)]
    pub(crate) fn test_anchor(id: &str, key: [u8; 32]) -> Self {
        Self([(id.into(), key)].into())
    }

    pub(crate) fn verify_frame(
        &self,
        bytes: &[u8],
        signer: &str,
        signature: &str,
    ) -> Result<(), Error> {
        let key = self.0.get(signer).ok_or(Error::ApprovalRequired)?;
        UnparsedPublicKey::new(&ED25519, key)
            .verify(bytes, &decode::<64>(signature)?)
            .map_err(|_| Error::ApprovalRequired)
    }

    #[cfg(test)]
    pub(crate) fn from_test_home(home: &vibe_safefs::Pinned) -> Result<Self, Error> {
        Self::read_store(home)
    }

    fn read_store(home: &vibe_safefs::Pinned) -> Result<Self, Error> {
        let deny = |_| Error::ApprovalRequired;
        home.verify_user_owned_parent().map_err(deny)?;
        let vibe = home
            .open_child_checked(".vibe")
            .map_err(deny)?
            .ok_or(Error::ApprovalRequired)?;
        vibe.verify_user_owned_parent().map_err(deny)?;
        let trust = vibe
            .open_child_checked("trust")
            .map_err(deny)?
            .ok_or(Error::ApprovalRequired)?;
        trust.verify_user_private().map_err(deny)?;
        let bytes = trust
            .read_private_metadata("workflow-signers.toml", 64 * 1024)
            .map_err(deny)?
            .ok_or(Error::ApprovalRequired)?;
        Self::parse(std::str::from_utf8(&bytes).map_err(|_| Error::ApprovalRequired)?)
    }
}

#[cfg(test)]
pub(crate) mod tests;
