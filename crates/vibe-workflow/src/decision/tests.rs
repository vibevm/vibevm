use super::*;
use crate::{
    gates::*,
    portable::git,
    state::{MutationRequest, Store, session_id},
    trust::{TrustStore, decision_bytes},
};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use vibe_safefs::Project;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");

fn run(root: &Path, args: &[&str]) -> String {
    let out = git(root)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn signer() -> (TrustStore, Ed25519KeyPair) {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".vibe/trust");
    fs::create_dir_all(&dir).unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let file = dir.join("workflow-signers.toml");
    fs::write(
        &file,
        format!(
            "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'",
            hex(key.public_key().as_ref())
        ),
    )
    .unwrap();
    for path in [home.path(), dir.parent().unwrap(), &dir] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
    (
        TrustStore::from_test_home(&Project::open(home.path()).unwrap().root_dir().unwrap())
            .unwrap(),
        key,
    )
}
fn sign(
    key: &Ed25519KeyPair,
    e: &ObservedEffect,
    mode: ControlLevel,
    provenance: ApprovalProvenance,
) -> DetachedProof {
    let m = e.manifest();
    let bytes = decision_bytes(m, &m.base_revision, mode, e.class(), provenance).unwrap();
    DetachedProof {
        signer_id: "owner".into(),
        signature_hex: hex(key.sign(&bytes).as_ref()),
    }
}
// Start publication is a separate protocol. Seed its already committed on-disk layout.
fn seed(p: &Project, m: &EffectManifest, mode: ControlLevel, outcome: StepOutcome) -> String {
    let id = &m.session_id;
    let root = format!("vibevm/workflows/{id}");
    let workflow = crate::state::Workflow {
        schema: 1,
        session_id: id.clone(),
        track: WorkflowTrack::Bridge,
        control_level: mode,
        step_id: m.step_id.clone(),
        predecessor_step_id: None,
        base_revision: m.base_revision.clone(),
        outcome,
        prompt: None,
        repair_history: vec![],
        max_retries: 3,
    };
    let hash = m.digest().unwrap();
    let put = |path: &str, bytes: &[u8]| p.write_atomic(path, bytes).unwrap();
    let gen1 = format!("{root}/generations/1");
    put(
        &format!("{gen1}/workflow.toml"),
        toml::to_string(&workflow).unwrap().as_bytes(),
    );
    put(
        &format!("{gen1}/candidates.toml"),
        b"schema=1\ncandidates=[]",
    );
    put(
        &format!("{gen1}/effects/{hash}/effect_manifest.json"),
        &m.canonical_bytes().unwrap(),
    );
    put(&format!("{root}/commit.json"), &canonical(&json!({"schema":1,"generation":1,"last_request_sha256":sha256(b"start"),"last_response":{}})).unwrap());
    let identity = Project::open(&p.root_path().join(&root))
        .unwrap()
        .identity_token()
        .unwrap();
    put(&format!(".vibe/workflow-local/{id}/locator.json"), &canonical(&json!({"schema":1,"storage":"shared","destination_id":"shared","root_identity":identity})).unwrap());
    root
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
fn human_confirmation_is_out_of_band() {
    use ApprovalProvenance::*;
    use ControlLevel::*;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path();
    let git = |args: &[&str]| run(path, args);
    git(&["init", "-q"]);
    let p = Project::open(path).unwrap();
    p.write_atomic(".gitignore", b".vibe/\n").unwrap();
    git(&["add", ".gitignore"]);
    let tree = git(&["write-tree"]);
    let head = git(&["commit-tree", &tree, "-m", "base"]);
    git(&["update-ref", "HEAD", &head]);
    p.write_atomic(
        "vibe.toml",
        b"[project]\nname='fixture'\ngroup='org.test'\nversion='1.0.0'\n",
    )
    .unwrap();
    p.write_atomic("test.txt", b"original").unwrap();
    let id = session_id("confirm").unwrap();
    let mut recipe = Recipe {
        consumer: &p,
        staging: &p,
        evidence_root: &p,
        destination: Destination::Shared,
        operation: RecipeStep::Builtin(EffectAction::Diagnose),
        session_id: id.clone(),
        step_id: "inspect".into(),
        candidates: vec![],
        tests: vec!["test.txt".into()],
        fold: vec![],
        cleanup: vec![],
        evidence: Evidence::default(),
    };
    let actual = recipe.observe().unwrap();
    let m = actual.manifest();
    let hash = m.digest().unwrap();
    let bytes = m.canonical_bytes().unwrap();
    let root = seed(&p, m, Strict, StepOutcome::AwaitingOwner);
    let store = Store::new(&p);
    let (pins, key) = signer();
    let proof = canonical(&sign(&key, &actual, Strict, HumanConfirmed)).unwrap();
    let req: MutationRequest = serde_json::from_value(json!({"schema":1,"session_id":id,"expected_predecessor":"inspect","issued_generation":1,"op":"decide","args":{"actor":"relay","expected_manifest_sha256":hash,"proof_sha256":sha256(&proof)}})).unwrap();
    let index = fs::read(path.join(".git/index")).unwrap();
    let unchanged = || {
        assert_eq!(store.status(&id).unwrap()["generation"], 1);
        assert_eq!(fs::read(path.join(".git/index")).unwrap(), index);
        assert_eq!(
            fs::read_dir(path.join(&root).join("generations"))
                .unwrap()
                .count(),
            1
        );
    };
    assert_eq!(
        store
            .transact(&req, 1, None, |_| panic!())
            .unwrap_err()
            .code,
        Error::ApprovalRequired
    );
    assert_eq!(
        store
            .issue(&recipe, &req, &hash, None, Some(&pins))
            .err()
            .unwrap()
            .code,
        Error::ApprovalRequired
    );
    let fabricated = canonical(&DetachedProof {
        signer_id: "owner".into(),
        signature_hex: "00".repeat(64),
    })
    .unwrap();
    let mut echo = req.clone();
    if let crate::state::Operation::Decide { proof_sha256, .. } = &mut echo.op {
        *proof_sha256 = sha256(&fabricated);
    }
    assert_eq!(
        store
            .issue(&recipe, &echo, &hash, Some(&fabricated), Some(&pins))
            .err()
            .unwrap()
            .code,
        Error::ApprovalRequired
    );
    unchanged();
    let token = store
        .issue(&recipe, &req, &hash, Some(&proof), Some(&pins))
        .unwrap();
    p.write_atomic("test.txt", b"dirty").unwrap();
    assert_eq!(
        store
            .transact(&req, 1, Some(&token), |_| panic!())
            .unwrap_err()
            .code,
        Error::StaleApproval
    );
    unchanged();
    p.write_atomic("test.txt", b"original").unwrap();
    let changed = git(&["commit-tree", &tree, "-p", &head, "-m", "next"]);
    git(&["update-ref", "HEAD", &changed]);
    assert_eq!(
        store
            .transact(&req, 1, Some(&token), |_| panic!())
            .unwrap_err()
            .code,
        Error::StaleApproval
    );
    unchanged();
    git(&["update-ref", "HEAD", &head]);
    let wrong = Recipe {
        destination: Destination::Private,
        ..recipe
    };
    assert_eq!(
        store
            .issue(&wrong, &req, &hash, Some(&proof), Some(&pins))
            .err()
            .unwrap()
            .code,
        Error::StaleApproval
    );
    let other = Recipe {
        destination: Destination::Shared,
        step_id: "other".into(),
        ..wrong
    };
    assert_eq!(
        store
            .issue(&other, &req, &hash, Some(&proof), Some(&pins))
            .err()
            .unwrap()
            .code,
        Error::StaleApproval
    );
    unchanged();
    recipe = Recipe {
        step_id: "inspect".into(),
        ..other
    };
    let token = store
        .issue(&recipe, &req, &hash, Some(&proof), Some(&pins))
        .unwrap();
    assert_eq!(
        store
            .transact(&req, 1, Some(&token), |b| {
                let (b, _) = token.recording(b)?;
                Ok((b, json!({"bad":1})))
            })
            .unwrap_err()
            .code,
        Error::StaleApproval
    );
    unchanged();
    let committed = store
        .transact(&req, 1, Some(&token), |b| token.recording(b))
        .unwrap();
    assert_eq!(committed["generation"], 2);
    assert_eq!(
        store.transact(&req, 1, None, |_| panic!()).unwrap(),
        committed
    );
    let effects = path
        .join(root)
        .join(format!("generations/2/effects/{hash}"));
    assert_eq!(
        fs::read(effects.join("effect_manifest.json")).unwrap(),
        bytes
    );
    let receipt: Receipt =
        serde_json::from_slice(&fs::read(effects.join("receipt.json")).unwrap()).unwrap();
    assert_eq!(
        (receipt.provenance, receipt.actor.as_str()),
        (HumanConfirmed, "human")
    );
    assert_eq!(fs::read(path.join(".git/index")).unwrap(), index);
    recipe.destination = Destination::Private;
    for (mode, prov) in [
        (Strict, HumanConfirmed),
        (YoloArchGuard, AutoRoutine),
        (Yolo, AutoYolo),
    ] {
        let actual = recipe.observe().unwrap();
        let m = actual.manifest();
        let proof = sign(&key, &actual, mode, prov);
        let human = prov == HumanConfirmed;
        let mut r = Receipt {
            schema: 1,
            effect_manifest_sha256: m.digest().unwrap(),
            approval_mode: mode,
            gate_class: actual.class(),
            provenance: prov,
            actor: if human { "human" } else { "system" }.into(),
            proof: human.then(|| proof.clone()),
        };
        let bytes = m.canonical_bytes().unwrap();
        let verify = |r: &Receipt, b: &[u8], a: Option<&DetachedProof>| {
            validate_pinned(&recipe, mode, b, &canonical(r).unwrap(), a, Some(&pins))
        };
        let attestation = (!human).then_some(&proof);
        assert_eq!(
            verify(&r, &bytes, attestation),
            ImportStatus::Verified(prov)
        );
        assert_eq!(
            verify(&r, &[bytes.as_slice(), b" "].concat(), attestation),
            ImportStatus::AwaitingOwner
        );
        r.proof = None;
        assert_eq!(verify(&r, &bytes, None), ImportStatus::AwaitingOwner);
        r.gate_class = GateClass::Architectural;
        assert_eq!(verify(&r, &bytes, attestation), ImportStatus::AwaitingOwner);
    }
}
