use super::*;
use crate::{
    model::{StepOutcome, StorageKind, WorkflowTrack},
    state::{NextAction, Store, session_id},
    trust::decision_bytes,
};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
pub(crate) fn git(root: &Path, args: &[&str]) -> String {
    let o = crate::portable::git(root)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()
        .unwrap();
    assert!(o.status.success(), "{:?}", o.stderr);
    String::from_utf8(o.stdout).unwrap().trim().into()
}
pub(crate) fn signer() -> (TrustStore, Ed25519KeyPair) {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::open(dir.path()).unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[18; 32]).unwrap();
    let path = ".vibe/trust/workflow-signers.toml";
    p.write_atomic(
        path,
        format!(
            "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'",
            hex(key.public_key().as_ref())
        )
        .as_bytes(),
    )
    .unwrap();
    for (name, mode) in [
        ("", 0o700),
        (".vibe", 0o700),
        (".vibe/trust", 0o700),
        (path, 0o600),
    ] {
        fs::set_permissions(dir.path().join(name), fs::Permissions::from_mode(mode)).unwrap();
    }
    (
        TrustStore::from_test_home(&p.root_dir().unwrap()).unwrap(),
        key,
    )
}
pub(crate) fn signature(
    v: &Value,
    key: &Ed25519KeyPair,
) -> (MutationRequest, Vec<u8>, EffectManifest) {
    let sheet = v["decision_sheet"].as_str().unwrap();
    let m: EffectManifest = serde_json::from_str(sheet.lines().last().unwrap()).unwrap();
    let bytes = decision_bytes(
        &m,
        &m.base_revision,
        ControlLevel::Strict,
        GateClass::Architectural,
        ApprovalProvenance::HumanConfirmed,
    )
    .unwrap();
    let proof = canonical(&DetachedProof {
        signer_id: "owner".into(),
        signature_hex: hex(key.sign(&bytes).as_ref()),
    })
    .unwrap();
    let req=serde_json::from_value(json!({"schema":1,"session_id":m.session_id,"issued_generation":v["issued_generation"],"expected_predecessor":m.step_id,"op":"decide","args":{"pending_token":v["pending_token"],"actor":"relay","expected_manifest_sha256":m.digest().unwrap(),"proof_sha256":sha256(&proof)}})).unwrap();
    (req, proof, m)
}
fn forbidden(_: Option<&Bundle>) -> Result<(Bundle, Value)> {
    panic!("replayed transition")
}
fn walk(root: &Path, rel: &Path, b: &mut Bundle) {
    for f in fs::read_dir(root.join(rel)).unwrap() {
        let f = f.unwrap();
        let path = rel.join(f.file_name());
        if f.file_type().unwrap().is_dir() {
            walk(root, &path, b)
        } else {
            b.insert(path.to_str().unwrap().into(), fs::read(f.path()).unwrap());
        }
    }
}
fn verify(root: &Path, m: &EffectManifest, req: &MutationRequest, n: u64, pins: &TrustStore) {
    let commit = fs::read(root.join("commit.json")).unwrap();
    let value = json!({"schema":1,"last_request_sha256":sha256(&req.canonical_bytes().unwrap()),"generation":n,"last_response":{"session_id":m.session_id,"generation":n}});
    assert_eq!(commit, canonical(&value).unwrap());
    assert_eq!(m.selection, Some(sha256(&commit)));
    let mut b = Bundle::new();
    walk(
        &root.join(format!("generations/{n}")),
        Path::new(""),
        &mut b,
    );
    let dir = format!("effects/{}", m.digest().unwrap());
    assert_eq!(
        b.remove(&format!("{dir}/effect_manifest.json")).unwrap(),
        m.canonical_bytes().unwrap()
    );
    let r: Receipt =
        serde_json::from_slice(&b.remove(&format!("{dir}/receipt.json")).unwrap()).unwrap();
    assert_eq!(
        r,
        receipt(m, ControlLevel::Strict, r.proof.clone(), Some(pins)).unwrap()
    );
    assert_eq!(
        m.tests,
        b.iter()
            .map(|(p, v)| ArtifactDigest {
                path: p.clone(),
                sha256: sha256(v)
            })
            .collect::<Vec<_>>()
    );
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
fn shared_start_consumes_exact_preview() {
    let (pins, key) = signer();
    for (kind, dest, parent) in [
        (StorageKind::Shared, "shared", "vibevm/workflows"),
        (StorageKind::Custom, "grant", "tracked"),
    ] {
        let t = tempfile::tempdir().unwrap();
        let path = t.path();
        let p = Project::open(path).unwrap();
        git(path, &["init", "-q"]);
        p.write_atomic(".gitignore", b".vibe/\n").unwrap();
        p.write_atomic(
            "vibe.toml",
            b"[project]\nname='fixture'\ngroup='org.test'\nversion='1.0.0'\n",
        )
        .unwrap();
        p.write_atomic("tracked/anchor", b"anchor").unwrap();
        git(path, &["add", ".gitignore", "vibe.toml", "tracked/anchor"]);
        let tree = git(path, &["write-tree"]);
        let head = git(path, &["commit-tree", &tree, "-m", "base"]);
        git(path, &["update-ref", "HEAD", &head]);
        let index = fs::read(path.join(".git/index")).unwrap();
        let id = session_id("pilot").unwrap();
        let root = path.join(parent).join(&id);
        let local = path.join(".vibe/workflow-local").join(&id);
        let grant = Project::open(&path.join("tracked")).unwrap();
        let mut store = Store::new(&p).with_grant("grant", &grant);
        store.test_pins = Some(&pins);
        let start = MutationRequest {
            schema: 1,
            session_id: id.clone(),
            expected_predecessor: None,
            issued_generation: None,
            op: Operation::Start {
                creation_key: "pilot".into(),
                track: WorkflowTrack::Bridge,
                control_level: ControlLevel::Strict,
                storage: kind,
                destination_id: dest.into(),
            },
        };
        let initial = |step: &str| {
            let w = Workflow {
                schema: 1,
                session_id: id.clone(),
                track: WorkflowTrack::Bridge,
                control_level: ControlLevel::Strict,
                step_id: step.into(),
                predecessor_step_id: None,
                base_revision: head.clone(),
                outcome: StepOutcome::IssuePrompt,
                prompt: None,
                repair_history: vec![],
                max_retries: 3,
            };
            Ok((
                Bundle::from([
                    (
                        "workflow.toml".into(),
                        toml::to_string(&w).unwrap().into_bytes(),
                    ),
                    (
                        "candidates.toml".into(),
                        b"schema=1\ncandidates=[]".to_vec(),
                    ),
                ]),
                json!({"session_id":id}),
            ))
        };
        assert_eq!(
            store
                .transact(&start, 0, None, |_| initial("VIBE_PRIVATE"))
                .unwrap_err()
                .code,
            SecretDetected
        );
        assert!(!local.join("pending.json").exists());
        let preview = store
            .transact(&start, 0, None, |_| initial("inspect"))
            .unwrap();
        assert_eq!(preview, store.status(&id).unwrap());
        assert_eq!(preview["local_destination"], root.to_str().unwrap());
        assert_eq!(preview, store.transact(&start, 0, None, forbidden).unwrap());
        assert!(!root.exists() && !local.join("locator.json").exists());
        let next = MutationRequest {
            schema: 1,
            session_id: id.clone(),
            expected_predecessor: Some("inspect".into()),
            issued_generation: Some(1),
            op: Operation::Next {
                action: NextAction::Issue,
                evidence_sha256: None,
                selections: Default::default(),
                verdict_input: None,
            },
        };
        assert_eq!(preview, store.transact(&next, 0, None, forbidden).unwrap());
        let (decision, proof, m) = signature(&preview, &key);
        assert!(store.decide_pending(&decision, 0, b"{}").is_err());
        let pending: Value =
            serde_json::from_slice(&fs::read(local.join("pending.json")).unwrap()).unwrap();
        let frame = local
            .join(pending["stage"].as_str().unwrap())
            .join("commit.json");
        let old = fs::read(&frame).unwrap();
        let mut changed: Value = serde_json::from_slice(&old).unwrap();
        changed["last_response"]["extra"] = 1.into();
        fs::write(&frame, canonical(&changed).unwrap()).unwrap();
        assert_eq!(
            store.decide_pending(&decision, 0, &proof).unwrap_err().code,
            StaleApproval
        );
        fs::write(&frame, old).unwrap();
        fs::create_dir_all(&root).unwrap();
        assert!(store.decide_pending(&decision, 0, &proof).is_err());
        fs::remove_dir(&root).unwrap();
        let preview = store
            .refresh_pending(&start, 0, |_| initial("ready"))
            .unwrap();
        let (d1, p1, m1) = signature(&preview, &key);
        assert_ne!(m1, m);
        assert!(store.decide_pending(&decision, 0, &proof).is_err());
        assert!(!root.exists());
        let mut interrupted = Store::new(&p)
            .with_grant("grant", &grant)
            .with_checkpoint(|at| {
                if at == "installed" {
                    panic!("interrupted")
                }
            });
        interrupted.test_pins = Some(&pins);
        assert!(std::panic::catch_unwind(|| interrupted.decide_pending(&d1, 0, &p1)).is_err());
        let changed = git(path, &["commit-tree", &tree, "-p", &head, "-m", "changed"]);
        git(path, &["update-ref", "HEAD", &changed]);
        assert_eq!(
            store.transact(&start, 0, None, forbidden).unwrap_err().code,
            StaleApproval
        );
        assert!(!local.join("locator.json").exists());
        git(path, &["update-ref", "HEAD", &head]);
        let result = store.transact(&start, 0, None, forbidden).unwrap();
        assert_eq!(result, store.decide_pending(&d1, 0, &p1).unwrap());
        verify(&root, &m1, &start, 1, &pins);
        assert_eq!(store.status(&id).unwrap()["step_id"], "ready");
        let ack = MutationRequest {
            expected_predecessor: Some("ready".into()),
            op: Operation::Next {
                action: NextAction::Ack,
                evidence_sha256: None,
                selections: Default::default(),
                verdict_input: None,
            },
            ..next
        };
        let update = |b: Option<&Bundle>, step: &str| {
            let (new, v) = initial(step)?;
            let mut b = b.unwrap().clone();
            b.extend(new);
            Ok((b, v))
        };
        assert_eq!(
            store
                .transact(&ack, 1, None, |b| update(b, "VIBE_PRIVATE"))
                .unwrap_err()
                .code,
            SecretDetected
        );
        let ignored = format!(".vibe/\n{parent}/{id}/generations/2/candidates.toml\n");
        p.write_atomic(".gitignore", ignored.as_bytes()).unwrap();
        assert_eq!(
            store
                .transact(&ack, 1, None, |b| update(b, "finish"))
                .unwrap_err()
                .code,
            UnsafePath
        );
        p.write_atomic(".gitignore", b".vibe/\n").unwrap();
        let preview = store
            .transact(&ack, 1, None, |b| update(b, "finish"))
            .unwrap();
        let (d2, p2, m2) = signature(&preview, &key);
        assert_eq!(preview, store.status(&id).unwrap());
        assert!(!root.join("generations/2").exists());
        assert!(store.decide_pending(&d2, 1, &p1).is_err());
        let result = store.decide_pending(&d2, 2, &p2).unwrap();
        assert_eq!(result, store.transact(&ack, 1, None, forbidden).unwrap());
        assert_eq!(result, store.decide_pending(&d2, 1, &p2).unwrap());
        assert!(store.decide_pending(&d1, 2, &p1).is_err());
        verify(&root, &m2, &ack, 2, &pins);
        assert_eq!(store.status(&id).unwrap()["step_id"], "finish");
        assert_eq!(fs::read_dir(root.join("generations")).unwrap().count(), 2);
        assert_eq!(fs::read(path.join(".git/index")).unwrap(), index);
    }
}
