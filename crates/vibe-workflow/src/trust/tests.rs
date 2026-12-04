use super::*;
use crate::decision::EffectAction;
use ring::signature::Ed25519KeyPair;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");

// RFC 8032 test seed #1. The workflow vector was computed separately using
// Python cryptography Ed25519 and json.dumps(sort_keys=True,separators=(',',':')).
const SEED: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const KEY: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
const SIGNATURE: &str = concat!(
    "aa78a85fed2326c3b85a0640128d044c0502b94946bbcadf880a20adde785f40",
    "42725503effc7145f712870e6ef48cc9deac01a614e5ff40dd02ef496d020706"
);
const HEAD: &str = "8888888888888888888888888888888888888888";
pub(crate) const MESSAGE: &str = concat!(
    r#"{"approval_mode":"strict","base_revision":"8888888888888888888888888888888888888888","#,
    r#""effect_manifest_sha256":"1a9554bf81f8f6f95702026c9db99b492721c33d51f909aba134eaad9afa2e73","#,
    r#""gate_class":"architectural","project":"org.example/fixture","protocol":"vibe-workflow-decision-v1","#,
    r#""provenance":"human-confirmed","session_id":"session-1","step_id":"step-1"}"#
);
const MODE: ControlLevel = ControlLevel::Strict;
const CLASS: GateClass = GateClass::Architectural;
const HUMAN: ApprovalProvenance = ApprovalProvenance::HumanConfirmed;
fn manifest() -> EffectManifest {
    EffectManifest {
        schema: 1,
        action: EffectAction::Promote,
        selection: None,
        deslop_diffs: None,
        gate_reason: "contract".into(),
        project: "org.example/fixture".into(),
        destination: "main".into(),
        session_id: "session-1".into(),
        step_id: "step-1".into(),
        base_revision: HEAD.into(),
        candidate_sha256: vec![],
        fold: vec![],
        cleanup: vec![],
        tests: vec![],
        witnesses: vec![],
        skeptic: vec![],
    }
}
fn row(id: &str, key: &str) -> String {
    format!("[[signers]]\nid={id:?}\npublic_key_hex={key:?}\n")
}
fn pins() -> String {
    format!("schema=1\n{}", row("owner", KEY))
}
fn proof() -> DetachedProof {
    DetachedProof {
        signer_id: "owner".into(),
        signature_hex: SIGNATURE.into(),
    }
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
fn pinned_signer_known_answer() {
    Ed25519KeyPair::from_seed_and_public_key(
        &decode::<32>(SEED).unwrap(),
        &decode::<32>(KEY).unwrap(),
    )
    .unwrap();
    let actual = manifest();
    assert_eq!(
        decision_bytes(&actual, HEAD, MODE, CLASS, HUMAN).unwrap(),
        MESSAGE.as_bytes()
    );
    let store = TrustStore::parse(&pins()).unwrap();
    assert_eq!(
        store.verify(&actual, HEAD, MODE, CLASS, HUMAN, &proof()),
        Ok(())
    );
}

#[test]
fn signature_requires_the_original_decision_and_pinned_key() {
    let store = TrustStore::parse(&pins()).unwrap();
    let actual = manifest();
    let verify = |m: &EffectManifest, head: &str, mode, class, provenance, p: &DetachedProof| {
        store.verify(m, head, mode, class, provenance, p)
    };
    let denied = Err(Error::ApprovalRequired);
    let p = proof();
    assert_eq!(
        verify(&actual, "new HEAD", MODE, CLASS, HUMAN, &p),
        Err(Error::StaleApproval)
    );
    let mut changed = actual.clone();
    changed.destination.push('2');
    assert_eq!(verify(&changed, HEAD, MODE, CLASS, HUMAN, &p), denied);
    changed.base_revision = "new HEAD".into();
    assert_eq!(verify(&changed, "new HEAD", MODE, CLASS, HUMAN, &p), denied);
    assert_eq!(
        verify(&actual, HEAD, ControlLevel::Yolo, CLASS, HUMAN, &p),
        denied
    );
    assert_eq!(
        verify(&actual, HEAD, MODE, GateClass::Routine, HUMAN, &p),
        denied
    );
    for prov in [
        ApprovalProvenance::AutoRoutine,
        ApprovalProvenance::AutoYolo,
    ] {
        assert_eq!(verify(&actual, HEAD, MODE, CLASS, prov, &p), denied);
    }
    let mut wrong = p.clone();
    wrong.signer_id = "other".into();
    assert_eq!(verify(&actual, HEAD, MODE, CLASS, HUMAN, &wrong), denied);
    for sig in [
        "0".repeat(128),
        "00".into(),
        "+1".repeat(64),
        "zz".repeat(64),
    ] {
        wrong.signature_hex = sig;
        wrong.signer_id = p.signer_id.clone();
        assert_eq!(verify(&actual, HEAD, MODE, CLASS, HUMAN, &wrong), denied);
    }
    let other = TrustStore::parse(&pins().replace(KEY, &"01".repeat(32))).unwrap();
    assert_eq!(other.verify(&actual, HEAD, MODE, CLASS, HUMAN, &p), denied);
}

#[test]
fn rejects_ambiguous_or_malformed_trust_files() {
    for text in [
        "schema=1".into(),
        pins().replace("schema=1", "schema=2"),
        pins().replace("schema=1", "schema=1\nkey='extra'"),
        pins() + "typo='extra'",
        pins() + &row("owner", &"01".repeat(32)),
        pins() + &row("other", &KEY.to_uppercase()),
        pins().replace("owner", ""),
        pins().replace(KEY, "00"),
        pins().replace(KEY, &"+1".repeat(32)),
    ] {
        assert!(TrustStore::parse(&text).is_err());
    }
}

#[cfg(unix)]
#[test]
fn held_home_allows_only_the_pinned_regular_file() {
    use std::{
        fs::{self, Permissions},
        os::unix::fs::{PermissionsExt, symlink},
    };
    let tmp = tempfile::tempdir().unwrap();
    let home = vibe_safefs::Project::open(tmp.path())
        .unwrap()
        .root_dir()
        .unwrap();
    let read = || TrustStore::from_test_home(&home);
    let trust = tmp.path().join(".vibe/trust");
    fs::create_dir_all(&trust).unwrap();
    let file = trust.join("workflow-signers.toml");
    assert!(read().is_err());
    fs::write(&file, pins()).unwrap();
    for dir in [tmp.path(), &tmp.path().join(".vibe"), &trust] {
        fs::set_permissions(dir, Permissions::from_mode(0o700)).unwrap();
    }
    fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    let m = manifest();
    assert_eq!(
        read()
            .unwrap()
            .verify(&m, HEAD, MODE, CLASS, HUMAN, &proof()),
        Ok(())
    );
    for path in [&file, &trust, tmp.path()] {
        let original = fs::metadata(path).unwrap().permissions();
        fs::set_permissions(path, Permissions::from_mode(0o777)).unwrap();
        assert!(read().is_err());
        fs::set_permissions(path, original).unwrap();
    }
    fs::set_permissions(&file, Permissions::from_mode(0o644)).unwrap();
    assert!(read().is_err());
    fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    let alias = tmp.path().join("duplicate");
    fs::hard_link(&file, &alias).unwrap();
    assert!(read().is_err());
    fs::remove_file(alias).unwrap();
    for path in [&file, &trust, &tmp.path().join(".vibe")] {
        let other = path.with_extension("other");
        fs::rename(path, &other).unwrap();
        symlink(&other, path).unwrap();
        assert!(read().is_err());
        fs::remove_file(path).unwrap();
        fs::rename(other, path).unwrap();
    }
    fs::write(&file, pins() + &" ".repeat(65536)).unwrap();
    assert!(read().is_err());
}
