use crate::{
    decision::{DetachedProof, EffectAction},
    gates::{Destination, Evidence, Recipe, RecipeStep},
    model::*,
    portable::Bundle,
    publication::tests::{git, signature, signer},
    state::{MutationRequest, Store, canonical, session_id, sha256},
    trust::decision_bytes,
};
use serde_json::{Value, json};
use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};
use vibe_safefs::Project;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");
#[cfg(test)]
fn request(op: &str, args: Value, n: Option<u64>) -> MutationRequest {
    serde_json::from_value(json!({"schema":1,"session_id":session_id("transfer").unwrap(),"issued_generation":n,"expected_predecessor":n.map(|_|"inspect"),"op":op,"args":args})).unwrap()
}
#[cfg(test)]
fn base(dir: &Path) -> String {
    git(dir, &["init", "-q"]);
    fs::write(dir.join(".gitignore"), ".vibe/\n").unwrap();
    fs::write(
        dir.join("vibe.toml"),
        "[project]\nname='fixture'\ngroup='org.test'\nversion='1.0.0'\n",
    )
    .unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "base"]);
    git(dir, &["rev-parse", "HEAD"])
}
#[cfg(test)]
fn start(mode: ControlLevel) -> MutationRequest {
    request(
        "start",
        json!({"track":"bridge","control_level":mode,"creation_key":"transfer","storage":"private","destination_id":"private"}),
        None,
    )
}
#[cfg(test)]
fn bundle(head: &str, mode: ControlLevel) -> Bundle {
    let mode = serde_json::to_value(mode).unwrap();
    let id = session_id("transfer").unwrap();
    Bundle::from([("workflow.toml".into(),format!("schema=1\nsession_id='{id}'\ntrack='bridge'\ncontrol_level={mode}\nstep_id='inspect'\nbase_revision='{head}'\noutcome='issue-prompt'\nrepair_history=[]\nmax_retries=3").into_bytes()),("candidates.toml".into(),b"schema=1\ncandidates=[]".to_vec())])
}
#[cfg(test)]
fn recover(point: &str, interrupt: fn(&str)) {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let head = base(dir);
    let p = Project::open(dir).unwrap();
    let (pins, key) = signer();
    let open = || {
        let mut s = Store::new(&p);
        s.test_pins = Some(&pins);
        s
    };
    let start = start(ControlLevel::Strict);
    let id = &start.session_id;
    open()
        .transact(&start, 0, None, |_| {
            Ok((bundle(&head, ControlLevel::Strict), json!({})))
        })
        .unwrap();
    let mv = request(
        "move",
        json!({"storage":"shared","destination_id":"shared"}),
        Some(1),
    );
    let (decide, proof, _) = signature(&open().move_session(&mv, 1).unwrap(), &key);
    let index = fs::read(dir.join(".git/index")).unwrap();
    assert!(
        catch_unwind(AssertUnwindSafe(|| open()
            .with_checkpoint(interrupt)
            .decide_pending(&decide, 1, &proof)))
        .is_err()
    );
    let status = open().status(id).unwrap();
    assert_eq!(
        status["generation"],
        if point == "move-selected" { 2 } else { 1 }
    );
    let shared = dir.join(format!("vibevm/workflows/{id}"));
    if point == "move-installed" {
        let held = shared.with_extension("held");
        fs::rename(&shared, &held).unwrap();
        fs::create_dir(&shared).unwrap();
        fs::write(shared.join("sentinel"), "foreign").unwrap();
        assert!(open().move_session(&mv, 1).is_err());
        assert_eq!(fs::read(shared.join("sentinel")).unwrap(), b"foreign");
        fs::remove_dir_all(&shared).unwrap();
        fs::rename(held, &shared).unwrap();
    }
    let response = open().move_session(&mv, 1).unwrap();
    assert_eq!(response["generation"], 2);
    assert_eq!(open().decide_pending(&decide, 1, &proof).unwrap(), response);
    assert!(!dir.join(format!(".vibe/workflows/{id}")).exists());
    let old = fs::read(shared.join("commit.json")).unwrap();
    let next = request("next", json!({"action":"issue"}), Some(2));
    assert!(
        open()
            .transact(&next, 2, None, |b| {
                let mut b = b.unwrap().clone();
                b.get_mut("workflow.toml")
                    .unwrap()
                    .extend(b"\n# VIBE_PRIVATE");
                Ok((b, json!({})))
            })
            .is_err()
    );
    assert_eq!(fs::read(shared.join("commit.json")).unwrap(), old);
    let preview = open()
        .transact(&next, 2, None, |b| Ok((b.unwrap().clone(), json!({}))))
        .unwrap();
    let (d, pf, _) = signature(&preview, &key);
    assert_eq!(open().decide_pending(&d, 2, &pf).unwrap()["generation"], 3);
    assert!(open().move_session(&mv, 1).is_err());
    assert_eq!(open().status(id).unwrap()["step_id"], "inspect");
    assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
}
#[cfg(test)]
fn recipe<'a>(p: &'a Project, id: &str) -> Recipe<'a> {
    Recipe {
        consumer: p,
        staging: p,
        evidence_root: p,
        destination: Destination::Private,
        operation: RecipeStep::Builtin(EffectAction::Diagnose),
        session_id: id.into(),
        step_id: "inspect".into(),
        candidates: vec![],
        fold: vec![],
        cleanup: vec![],
        tests: vec![],
        evidence: Evidence::default(),
    }
}
#[cfg(test)]
fn transfer(mode: ControlLevel, provenance: ApprovalProvenance) {
    let origin = tempfile::tempdir().unwrap();
    let dir = origin.path();
    let head = base(dir);
    let p = Project::open(dir).unwrap();
    let (pins, key) = signer();
    let mut store = Store::new(&p);
    store.test_pins = Some(&pins);
    let start = start(mode);
    let id = &start.session_id;
    let source = recipe(&p, id);
    let obs = source.observe().unwrap();
    let m = obs.manifest();
    let digest = m.digest().unwrap();
    let (_, mut b) = source.record(mode, &digest).unwrap();
    let sig = key.sign(&decision_bytes(m, &head, mode, obs.class(), provenance).unwrap());
    let proof = DetachedProof {
        signer_id: "owner".into(),
        signature_hex: sig.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
    };
    if mode == ControlLevel::Strict {
        let r = crate::decision::confirm_pinned(
            &obs,
            mode,
            &digest,
            "human",
            &canonical(&proof).unwrap(),
            &pins,
        )
        .unwrap();
        b.insert(
            format!("effects/{digest}/receipt.json"),
            canonical(&r).unwrap(),
        );
    }
    b.extend(bundle(&head, mode));
    store
        .transact(&start, 0, None, |_| Ok((b, json!({}))))
        .unwrap();
    let mv = request(
        "move",
        json!({"storage":"shared","destination_id":"shared"}),
        Some(1),
    );
    let preview = store.move_session(&mv, 1).unwrap();
    if mode != ControlLevel::Yolo {
        let (mut d, mut pf, publication) = signature(&preview, &key);
        if mode != ControlLevel::Strict {
            let sig = key.sign(
                &decision_bytes(
                    &publication,
                    &head,
                    mode,
                    GateClass::Architectural,
                    ApprovalProvenance::HumanConfirmed,
                )
                .unwrap(),
            );
            pf = canonical(&DetachedProof {
                signer_id: "owner".into(),
                signature_hex: sig.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
            })
            .unwrap();
            if let crate::state::Operation::Decide { proof_sha256, .. } = &mut d.op {
                *proof_sha256 = sha256(&pf);
            }
        }
        store.decide_pending(&d, 1, &pf).unwrap();
    }
    git(dir, &["add", "vibevm"]);
    git(dir, &["commit", "-qm", "transfer"]);
    for case in ["stale", "absent", "tampered", "matching", "custom"] {
        let clone = tempfile::tempdir().unwrap();
        let dest = clone.path();
        git(
            dest,
            &["clone", "-q", "--no-local", dir.to_str().unwrap(), "."],
        );
        let rel = format!("vibevm/workflows/{id}");
        if case != "stale" {
            git(dest, &["checkout", "-q", &head]);
            git(
                dest,
                &[
                    "restore",
                    "--source=HEAD@{1}",
                    "--staged",
                    "--worktree",
                    &rel,
                ],
            );
        }
        let target = Project::open(dest).unwrap();
        let mut s = Store::new(&target);
        s.test_pins = Some(&pins);
        let local_recipe = recipe(&target, id);
        let custom = dest.join("custom");
        if case == "custom" {
            fs::rename(dest.join("vibevm/workflows"), &custom).unwrap();
            assert!(s.status(id).is_err());
        }
        let grant = Project::open(if case == "custom" {
            custom.as_path()
        } else {
            dest
        })
        .unwrap();
        if case == "custom" {
            s = s.with_grant("new-local", &grant);
        }
        let index = fs::read(dest.join(".git/index")).unwrap();
        let root = if case == "custom" {
            custom.join(id)
        } else {
            dest.join(&rel)
        };
        let receipt = root.join(format!("generations/2/effects/{digest}/receipt.json"));
        if case == "absent" {
            fs::remove_file(&receipt).unwrap();
        }
        if case == "tampered" {
            let mut r: Value = serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
            r["actor"] = "forged".into();
            fs::write(&receipt, canonical(&r).unwrap()).unwrap();
        }
        let status = s.status(id).unwrap();
        assert!(!dest.join(".vibe").exists());
        assert_eq!(status["generation"], 2);
        assert!(s.transact(&start, 0, None, |_| panic!()).is_err());
        let adopt = request(
            "adopt",
            json!({"imported_commit_sha256":status["imported_commit_sha256"]}),
            Some(2),
        );
        let token = fs::read(root.join("commit.json")).unwrap();
        assert!(
            s.adopt_import(&adopt, 1, Some(&local_recipe), Some(&proof))
                .is_err()
        );
        let status = s
            .adopt_import(&adopt, 2, Some(&local_recipe), Some(&proof))
            .unwrap();
        assert_eq!(
            s.adopt_import(&adopt, 2, Some(&local_recipe), Some(&proof))
                .unwrap(),
            status
        );
        if matches!(case, "matching" | "custom") {
            assert_eq!(status["import_provenance"], json!(provenance));
        } else {
            assert_eq!(status["outcome"], "awaiting-owner");
            assert!(status["import_provenance"].is_null());
        }
        if case == "custom" {
            assert!(Store::new(&target).status(id).is_err());
        }
        assert!(!status.to_string().contains(dir.to_str().unwrap()));
        if case == "matching" {
            let next = request("next", json!({"action":"issue"}), Some(2));
            let pending = s
                .transact(&next, 2, None, |b| Ok((b.unwrap().clone(), json!({}))))
                .unwrap();
            assert_eq!(pending["outcome"], "awaiting-owner");
            assert_eq!(s.transact(&next, 2, None, |_| panic!()).unwrap(), pending);
        }
        assert_eq!(fs::read(root.join("commit.json")).unwrap(), token);
        assert_eq!(fs::read(dest.join(".git/index")).unwrap(), index);
    }
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
#[cfg(test)]
fn recover_move_and_adopt_clone() {
    recover("move-before-install", |p| {
        assert_ne!(p, "move-before-install")
    });
    recover("move-installed", |p| assert_ne!(p, "move-installed"));
    recover("move-selected", |p| assert_ne!(p, "move-selected"));
    transfer(ControlLevel::Strict, ApprovalProvenance::HumanConfirmed);
    transfer(ControlLevel::YoloArchGuard, ApprovalProvenance::AutoRoutine);
    transfer(ControlLevel::Yolo, ApprovalProvenance::AutoYolo);
}
