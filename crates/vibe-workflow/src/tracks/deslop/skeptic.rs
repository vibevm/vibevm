//! Cold review of a held proposal, independent of workflow control level or effect approval.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-COLD-SKEPTIC");
use crate::{
    error::WorkflowErrorCode as Error,
    model::CandidateDisposition,
    state::{canonical, sha256},
    trust::TrustStore,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const REQUIRED: Error = Error::SkepticRequired;
const OWNER: &str = "owner"; // Reserved local signer id, not a role selected by a receipt.
const QUESTION: &str = "Find a lost invariant or distinguishing input; identify its surviving guard or what remains unsupported.";
const PROFILE: &str =
    "vibesdd@1.0.15:vibe-workflow-driver/references/antigravity-claude-antislop.md";
type Result<T> = std::result::Result<T, Error>;
fn require(condition: bool) -> Result<()> {
    condition.then_some(()).ok_or(REQUIRED)
}
// Raw protocol tag, then a u64 big-endian byte count and UTF-8 bytes for each field.
fn frame(domain: &str, fields: &[&str]) -> Vec<u8> {
    let mut out = domain.as_bytes().to_vec();
    for field in fields {
        out.extend_from_slice(&(field.len() as u64).to_be_bytes());
        out.extend_from_slice(field.as_bytes());
    }
    out
}

/// The three actual images (including unchanged guards) come from the bounded material loader.
#[derive(Serialize)]
pub struct Images<'a> {
    pub before: Option<&'a str>,
    pub folded: Option<&'a str>,
    pub after: Option<&'a str>,
    pub protected: bool,
}
/// Local capture of the creator, NOT identity fields copied from a proposed review.
pub struct Author<'a> {
    pub principal: &'a str,
    pub session: &'a str,
    pub public_key_hex: &'a str,
    pub owner_signature: &'a str,
}
/// The independent verifier attests this exact observation after checking the witness.
#[derive(Serialize, Clone)]
pub struct Probe<'a> {
    pub name: &'a str,
    pub command: &'a str,
    pub finding: &'a str,
    pub input: &'a str,
    pub guard: &'a str,
    pub guard_sha256: &'a str,
    pub intended: &'a str,
    pub counterexample: &'a str,
    pub final_result: &'a str,
    #[serde(skip)]
    pub verifier_signature: &'a str,
}
/// Borrow actual local bytes; a wire packet cannot be deserialized as a held effect.
pub struct HeldEffect<'a> {
    pub project: &'a str,
    pub base: &'a str,
    pub step: &'a str,
    pub candidate: &'a [u8],
    pub intent: &'a str,
    pub members: BTreeMap<&'a str, CandidateDisposition>,
    pub write_area: &'a [&'a str],
    pub fold_diff: &'a str,
    pub cleanup_diff: &'a str,
    pub files: BTreeMap<&'a str, Images<'a>>,
    pub callers: &'a [&'a str],
    pub local_edges: &'a [&'a str],
    pub unknown_consumers: &'a [&'a str],
    pub probes: &'a [Probe<'a>],
    pub author: Author<'a>,
}
impl HeldEffect<'_> {
    /// A disposition can demand review, but cannot suppress actual loss. Conservatively review
    /// replacements of existing material when preservation of its obligations is not known.
    pub fn requires_skeptic(&self) -> bool {
        use CandidateDisposition::{DemoteToDesign, MergeDuplicate, RetireZombie, TautologyDrop};
        self.files.is_empty()
            || self.members.is_empty()
            || self.members.values().any(|d| {
                matches!(
                    d,
                    MergeDuplicate | RetireZombie | DemoteToDesign | TautologyDrop
                )
            })
            || self.files.values().any(|f| {
                [(f.before, f.folded), (f.folded, f.after)]
                    .iter()
                    .any(|(old, new)| old != new && (old.is_some() || f.protected))
            })
    }
    /// Standalone canonical packet; both raw diffs are distinct from the full proposed images.
    pub fn packet(&self) -> Result<Vec<u8>> {
        require(
            !self.members.is_empty()
                && !self.files.is_empty()
                && !self.write_area.is_empty()
                && !self.candidate.is_empty(),
        )?;
        let packet = serde_json::json!({"project": self.project, "base": self.base, "step": self.step,
            "candidate_sha256": sha256(self.candidate), "intent": self.intent, "members": self.members,
            "write_area": self.write_area, "fold_diff": self.fold_diff, "cleanup_diff": self.cleanup_diff,
            "files": self.files, "callers": self.callers, "local_edges": self.local_edges,
            "unknown_consumers": self.unknown_consumers, "probes": self.probes, "question": QUESTION, "optional_profile": PROFILE});
        canonical(&packet).map_err(|_| REQUIRED)
    }
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Reviewer {
    Owner,
    FreshAgent {
        public_key_hex: String,
        certificate: String,
    },
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub reviewer: Reviewer,
    pub principal: String,
    pub session: String,
    pub finding: String,
    pub distinguishing_input: String,
    pub surviving_guard: String,
    pub disposition: String,
    pub signature: String,
}
impl Review {
    pub fn signing_bytes(&self, h: &HeldEffect<'_>, packet: &[u8]) -> Vec<u8> {
        let kind = match self.reviewer {
            Reviewer::Owner => "owner",
            Reviewer::FreshAgent { .. } => "fresh-agent",
        };
        frame(
            "vibe-skeptic-review/1",
            &[
                h.project,
                h.base,
                h.step,
                &sha256(h.candidate),
                &sha256(packet),
                kind,
                &self.principal,
                &self.session,
                &self.finding,
                &self.distinguishing_input,
                &self.surviving_guard,
                &self.disposition,
            ],
        )
    }
}
fn certificate(h: &HeldEffect<'_>, r: &Review, packet: &[u8], key: &str) -> Vec<u8> {
    frame(
        "vibe-reader-session/1",
        &[
            h.project,
            "fresh-agent",
            &r.principal,
            &r.session,
            key,
            h.base,
            &sha256(h.candidate),
            &sha256(packet),
        ],
    )
}
fn author_capture(h: &HeldEffect<'_>) -> Vec<u8> {
    let a = &h.author;
    frame(
        "vibe-author-capture/1",
        &[
            h.project,
            h.base,
            &sha256(h.candidate),
            a.principal,
            a.session,
            a.public_key_hex,
        ],
    )
}
fn observation(h: &HeldEffect<'_>, p: &Probe<'_>) -> Result<Vec<u8>> {
    Ok(frame(
        "vibe-checked-witness/1",
        &[
            h.project,
            h.base,
            h.step,
            &sha256(h.candidate),
            &sha256(&h.packet()?),
            &sha256(&canonical(p).map_err(|_| REQUIRED)?),
        ],
    ))
}
/// Check a detached review against locally held bytes. No policy level, imported actor or
/// model name can substitute for this prerequisite at the destructive frontier.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-COLD-SKEPTIC",
    r = 1
)]
pub fn verify_skeptic(
    local_trust: &TrustStore,
    h: &HeldEffect<'_>,
    packet: &[u8],
    r: &Review,
) -> Result<()> {
    let owner = |bytes: &[u8], sig: &str| {
        local_trust
            .verify_frame(bytes, OWNER, sig)
            .map_err(|_| REQUIRED)
    };
    require(h.packet()? == packet)?;
    let a = &h.author;
    for s in [a.principal, a.session, &r.principal, &r.session]
        .into_iter()
        .chain([
            h.project,
            h.base,
            h.step,
            h.intent,
            &r.finding,
            &r.distinguishing_input,
        ])
    {
        require(!s.trim().is_empty())?;
    }
    owner(&author_capture(h), a.owner_signature)?;
    require(r.principal != a.principal && r.session != a.session && r.disposition == "guarded")?;
    let bytes = r.signing_bytes(h, packet);
    let author_key = crate::trust::decode::<32>(a.public_key_hex).map_err(|_| REQUIRED)?;
    match &r.reviewer {
        Reviewer::Owner => {
            require(r.principal == OWNER && !local_trust.matches_key(OWNER, &author_key))?;
            owner(&bytes, &r.signature)?;
        }
        Reviewer::FreshAgent {
            public_key_hex,
            certificate: sig,
        } => {
            let key = crate::trust::decode::<32>(public_key_hex).map_err(|_| REQUIRED)?;
            require(
                r.principal != OWNER && key != author_key && !local_trust.matches_key(OWNER, &key),
            )?;
            owner(&certificate(h, r, packet, public_key_hex), sig)?;
            let signature = crate::trust::decode::<64>(&r.signature).map_err(|_| REQUIRED)?;
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
                .verify(&bytes, &signature)
                .map_err(|_| REQUIRED)?;
        }
    }
    let guard = h
        .files
        .get(r.surviving_guard.as_str())
        .and_then(|f| f.after)
        .ok_or(REQUIRED)?;
    let hash = sha256(guard.as_bytes());
    let p = h
        .probes
        .iter()
        .find(|p| {
            p.guard == r.surviving_guard
                && p.guard_sha256 == hash
                && p.finding == r.finding
                && p.input == r.distinguishing_input
                && !p.name.trim().is_empty()
                && !p.command.trim().is_empty()
                && !p.intended.trim().is_empty()
                && p.intended == p.final_result
                && !p.counterexample.trim().is_empty()
                && p.counterexample != p.intended
        })
        .ok_or(REQUIRED)?;
    owner(&observation(h, p)?, p.verifier_signature)
}

/// Invoke before returning an instruction; in particular, yolo does not waive review.
pub fn require_clearance(
    trust: &TrustStore,
    h: &HeldEffect<'_>,
    evidence: Option<(&[u8], &Review)>,
) -> Result<()> {
    if h.requires_skeptic() {
        let (packet, review) = evidence.ok_or(REQUIRED)?;
        verify_skeptic(trust, h, packet, review)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn sign(k: &Ed25519KeyPair, b: &[u8]) -> String {
        hex(k.sign(b).as_ref())
    }
    const GUARD: &str = "assert!(expired(7, 7));";
    const FILE: &str = "tests/deadline.rs";
    fn held<'a>(author_key: &'a str) -> HeldEffect<'a> {
        HeldEffect {
            project: "org.example/time",
            step: "retire",
            base: "base-1",
            candidate: b"remove predecessor",
            intent: "trim duplicate tests",
            members: [("boundary", CandidateDisposition::EssentialContract)].into(),
            write_area: &[FILE],
            fold_diff: "",
            cleanup_diff: "-assert!(expired(7, 7));",
            files: [(
                FILE,
                Images {
                    before: Some(GUARD),
                    folded: Some(GUARD),
                    after: None,
                    protected: false,
                },
            )]
            .into(),
            callers: &["tick"],
            local_edges: &["boundary verifies deadline"],
            unknown_consumers: &["external callers unknown"],
            probes: &[],
            author: Author {
                principal: "writer",
                session: "creation",
                public_key_hex: author_key,
                owner_signature: "",
            },
        }
    }
    fn review() -> Review {
        Review {
            reviewer: Reviewer::Owner,
            principal: OWNER.into(),
            session: "human-review".into(),
            finding: "deadline equality must expire".into(),
            distinguishing_input: "now=deadline=7".into(),
            surviving_guard: FILE.into(),
            disposition: "guarded".into(),
            signature: String::new(),
        }
    }
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-COLD-SKEPTIC",
        r = 1
    )]
    fn skeptic_clearance_binds_independent_review_to_actual_diff() {
        let [owner, writer, fresh] =
            [1, 2, 3].map(|n| Ed25519KeyPair::from_seed_unchecked(&[n; 32]).unwrap());
        let trust = TrustStore::test_anchor(OWNER, owner.public_key().as_ref().try_into().unwrap());
        let writer_key = hex(writer.public_key().as_ref());
        let mut h = held(&writer_key);
        let capture = sign(&owner, &author_capture(&h));
        h.author.owner_signature = &capture;
        let denied = Err(REQUIRED);
        assert!(h.requires_skeptic()); // Removed despite its essential-contract label.
        assert_eq!(require_clearance(&trust, &h, None), denied);
        let lost = h.packet().unwrap();
        let mut unresolved = review();
        unresolved.disposition = "unsupported".into();
        unresolved.signature = sign(&owner, &unresolved.signing_bytes(&h, &lost));
        assert_eq!(
            require_clearance(&trust, &h, Some((&lost, &unresolved))),
            denied
        );
        unresolved.disposition = "guarded".into();
        unresolved.signature = sign(&owner, &unresolved.signing_bytes(&h, &lost));
        assert_eq!(verify_skeptic(&trust, &h, &lost, &unresolved), denied);

        h.candidate = b"replace predecessor with boundary guard";
        h.cleanup_diff = "-assert!(expired(7, 7));\n+assert!(expired(8, 8));";
        let guard = "assert!(expired(8, 8));";
        h.files.get_mut(FILE).unwrap().after = Some(guard);
        let digest = sha256(guard.as_bytes());
        let mut r = review();
        r.distinguishing_input = "now=deadline=8".into();
        let probe = Probe {
            name: "boundary",
            command: "deadline --exact boundary",
            finding: &r.finding,
            input: &r.distinguishing_input,
            guard: FILE,
            guard_sha256: &digest,
            intended: "boundary: pass",
            counterexample: "boundary: assertion failed at equality",
            final_result: "boundary: pass",
            verifier_signature: "",
        };
        h.probes = std::slice::from_ref(&probe);
        let obs = sign(&owner, &observation(&h, &probe).unwrap());
        let probe = Probe {
            verifier_signature: &obs,
            ..probe.clone()
        };
        h.probes = std::slice::from_ref(&probe);
        let packet = h.packet().unwrap();
        let human = Review {
            signature: sign(&owner, &r.signing_bytes(&h, &packet)),
            ..r.clone()
        };
        assert_eq!(verify_skeptic(&trust, &h, &packet, &human), denied); // Old author capture.
        let capture = sign(&owner, &author_capture(&h));
        h.author.owner_signature = &capture;
        let make = |issuer, key: &Ed25519KeyPair, principal: &str, session: &str| {
            let mut a = Review {
                principal: principal.into(),
                session: session.into(),
                ..r.clone()
            };
            let pk = hex(key.public_key().as_ref());
            let cert = sign(issuer, &certificate(&h, &a, &packet, &pk));
            a.reviewer = Reviewer::FreshAgent {
                public_key_hex: pk,
                certificate: cert,
            };
            a.signature = sign(key, &a.signing_bytes(&h, &packet));
            a
        };
        let independent = make(&owner, &fresh, "reader", "new-session");
        let check = |r: &Review| require_clearance(&trust, &h, Some((&packet, r)));
        assert_eq!(check(&human), Ok(()));
        assert_eq!(check(&independent), Ok(()));
        for bad in [
            make(&fresh, &fresh, "reader", "new-session"),
            make(&owner, &writer, "alias", "new-session"),
            make(&owner, &fresh, "writer", "new-session"),
            make(&owner, &fresh, "reader", "creation"),
            Review {
                principal: "alias".into(),
                ..independent.clone()
            },
            Review {
                signature: sign(&writer, &independent.signing_bytes(&h, &packet)),
                ..independent.clone()
            },
            unresolved,
        ] {
            assert_eq!(check(&bad), denied);
        }
        let mut bad = human.clone();
        for claim in ["auto-yolo", "human-confirmed", "ok"] {
            bad.signature = claim.into();
            assert_eq!(check(&bad), denied);
        }
        bad.signature = sign(&owner, crate::trust::tests::MESSAGE.as_bytes());
        assert_eq!(check(&bad), denied);
        bad.finding = "looks good".into();
        bad.signature = sign(&owner, &bad.signing_bytes(&h, &packet));
        assert_eq!(check(&bad), denied);
        let forged = Probe {
            verifier_signature: "",
            ..probe.clone()
        };
        h.probes = std::slice::from_ref(&forged);
        assert_eq!(verify_skeptic(&trust, &h, &packet, &human), denied);
        h.probes = std::slice::from_ref(&probe);
        for drift in ["base", "cleanup", "fold"] {
            match drift {
                "base" => h.base = "base-2",
                "cleanup" => h.cleanup_diff = "different cleanup",
                _ => h.fold_diff = "different fold",
            }
            for signed in [&human, &independent] {
                assert_eq!(verify_skeptic(&trust, &h, &packet, signed), denied);
                assert_eq!(
                    verify_skeptic(&trust, &h, &h.packet().unwrap(), signed),
                    denied
                );
            }
            h.base = "base-1";
            h.cleanup_diff = "-assert!(expired(7, 7));\n+assert!(expired(8, 8));";
        }
    }
}
