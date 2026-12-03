//! A delivery contains proof bytes, never a caller-selected verifier.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");
use super::*;
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
pub(super) fn request(
    session: String,
    step: String,
    issued: u64,
    actor: Option<String>,
    digest: Option<String>,
    view: &Value,
    bytes: &[u8],
) -> Result<MutationRequest> {
    let digest = digest
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
        .ok_or(ApprovalRequired)?;
    if actor.as_deref() != Some("human") {
        return Err(ApprovalRequired.into());
    }
    Ok(super::request(
        session,
        Some(step),
        Some(issued),
        Operation::Decide {
            actor: "human".into(),
            expected_manifest_sha256: digest,
            proof_sha256: sha256(bytes),
            pending_token: view["pending_token"].as_str().map(str::to_owned),
        },
    ))
}
