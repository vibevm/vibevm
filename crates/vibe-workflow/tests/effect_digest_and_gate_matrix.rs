use serde_json::json;
use specmark::spec;
use std::process::Command;
use vibe_safefs::Project;
use vibe_workflow::{
    decision::{ArtifactDigest, EffectAction as A, EffectManifest, Receipt},
    error::WorkflowErrorCode as E,
    gates::*,
    model::{ApprovalProvenance::*, ControlLevel::*, GateClass::*},
    portable::preflight,
    state::sha256,
};
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL");
fn put(p: &Project, path: &str, b: &[u8]) {
    p.write_atomic(path, b).unwrap();
}
fn proof(root: &Project, path: &str) -> ArtifactDigest {
    put(root, path, path.as_bytes());
    ArtifactDigest {
        path: path.into(),
        sha256: sha256(path.as_bytes()),
    }
}
fn stage(
    p: &Project,
    path: &str,
    hunk: &str,
    before: Option<&[u8]>,
    after: Option<&[u8]>,
) -> StagedFile {
    put(
        p,
        hunk,
        &serde_json::to_vec(&json!({"before":before.map(sha256),"replacement":after})).unwrap(),
    );
    StagedFile {
        path: path.into(),
        patch: hunk.into(),
    }
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-DIGEST-APPROVAL")]
fn effect_digest_and_gate_matrix() {
    let home = tempfile::tempdir().unwrap();
    let src = Project::open(home.path()).unwrap();
    let local = tempfile::tempdir().unwrap();
    let st = Project::open(local.path()).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(home.path())
            .args(args)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    let tree = git(&["write-tree"]);
    let head = git(&["commit-tree", &tree, "-m", "base"]);
    git(&["update-ref", "HEAD", &head]);
    put(
        &src,
        "vibe.toml",
        b"[project]\nname='fixture'\ngroup='org.test'\nversion='1.0.0'\n",
    );
    put(&src, "src/a.rs", b"before");
    put(&src, "tests/check.rs", b"check");
    put(&src, "tests/b.rs", b"b");
    let mut recipe = Recipe {
        consumer: &src,
        staging: &st,
        evidence_root: &st,
        destination: Destination::Private,
        operation: RecipeStep::Builtin(A::Diagnose),
        session_id: "wf-pilot".into(),
        step_id: "step-1".into(),
        candidates: vec!["src/a.rs".into(), "tests/b.rs".into()],
        tests: vec!["tests/check.rs".into(), "tests/b.rs".into()],
        fold: vec![],
        cleanup: vec![],
        evidence: Evidence {
            subject_revision: head.clone(),
            witnesses: vec![proof(&st, "evidence/run")],
            skeptic: vec![proof(&st, "evidence/review")],
            selection: None,
        },
    };
    for (level, plan) in [
        (Strict, GatePlan::AwaitingOwner),
        (YoloArchGuard, GatePlan::Automatic(AutoRoutine)),
        (Yolo, GatePlan::Automatic(AutoYolo)),
    ] {
        let e = recipe.observe().unwrap();
        assert_eq!(e.class(), Routine);
        assert_eq!(e.plan(level), plan);
    }
    let named = b"# Contract\n\n##PROMISE Return a stable result. @spec/done\n";
    put(&src, "specs/contract.md", named);
    recipe.operation = RecipeStep::Builtin(A::NoncontractUpdate);
    recipe.fold = vec![
        stage(
            &st,
            "src/a.rs",
            "src-patch",
            Some(b"before"),
            Some(b"after"),
        ),
        stage(
            &st,
            "specs/contract.md",
            "spec-patch",
            Some(named),
            Some(b"# Contract\n"),
        ),
    ];
    recipe.cleanup = vec![stage(&st, "notes/empty", "empty-patch", None, Some(b""))];
    let e = recipe.observe().unwrap();
    let m = e.manifest();
    assert_eq!(m.action, A::Retire);
    assert_eq!(m.project, "org.test/fixture");
    assert_eq!(m.base_revision, head);
    assert_eq!(m.fold[0].before, Some(sha256(b"before")));
    assert_eq!(m.fold[0].after, Some(sha256(b"after")));
    assert_eq!(m.tests[0].sha256, sha256(b"check"));
    assert_eq!(m.cleanup[0].before, None);
    assert_eq!(m.cleanup[0].after, Some(sha256(b"")));
    let hash = m.digest().unwrap();
    let bytes = m.canonical_bytes().unwrap();
    let sheet = m.decision_sheet().unwrap();
    assert!(sheet.starts_with("# DECISION-SHEET.md\n"));
    for text in [
        &hash,
        "fixture",
        "private",
        &head,
        "step-1",
        "src/a.rs",
        "notes/empty",
        &sha256(b"before"),
    ] {
        assert!(sheet.contains(text));
    }
    recipe.fold.reverse();
    recipe.tests.reverse();
    recipe.candidates.reverse();
    assert_eq!(
        recipe
            .observe()
            .unwrap()
            .manifest()
            .canonical_bytes()
            .unwrap(),
        bytes
    );
    let wire = serde_json::to_value(m).unwrap();
    assert!(wire.get("deslop_diffs").is_none());
    let mut d = m.clone();
    d.step_id = "deslop-apply".into();
    assert_eq!(d.digest(), Err(E::InvalidState));
    let pair = vibe_workflow::decision::DeslopDiffs {
        fold: proof(&st, "fold.diff"),
        cleanup: proof(&st, "cleanup.diff"),
    };
    d.deslop_diffs = Some(pair.clone());
    let bound = d.digest().unwrap();
    assert_eq!(
        serde_json::from_slice::<EffectManifest>(&d.canonical_bytes().unwrap())
            .unwrap()
            .digest()
            .unwrap(),
        bound
    );
    d.deslop_diffs = Some(vibe_workflow::decision::DeslopDiffs {
        fold: pair.cleanup,
        cleanup: pair.fold,
    });
    assert_ne!(d.digest().unwrap(), bound);
    for (key, value) in [
        ("action", json!("merge")),
        ("selection", json!("affirmative")),
        ("gate_reason", json!("other reason")),
        ("project", json!("other")),
        ("destination", json!("shared")),
        ("session_id", json!("other-session")),
        ("step_id", json!("other-step")),
        ("base_revision", json!("other-revision")),
        ("candidate_sha256", json!([])),
        ("fold", json!([])),
        ("cleanup", json!([])),
        ("tests", json!([])),
        ("witnesses", json!([])),
        ("skeptic", json!([])),
    ] {
        let mut changed = wire.clone();
        changed[key] = value;
        assert_ne!(
            serde_json::from_value::<EffectManifest>(changed)
                .unwrap()
                .digest()
                .unwrap(),
            hash,
            "{key}"
        );
    }
    for (group, field) in [
        ("fold", "before"),
        ("fold", "after"),
        ("cleanup", "before"),
        ("tests", "sha256"),
        ("witnesses", "sha256"),
        ("skeptic", "sha256"),
        ("fold", "path"),
        ("cleanup", "path"),
        ("tests", "path"),
        ("witnesses", "path"),
        ("skeptic", "path"),
    ] {
        let mut changed = wire.clone();
        changed[group][0][field] = if field == "path" {
            json!("other/file")
        } else {
            json!(sha256(b"different"))
        };
        assert_ne!(
            serde_json::from_value::<EffectManifest>(changed)
                .unwrap()
                .digest()
                .unwrap(),
            hash
        );
    }
    let mut invalid = m.clone();
    invalid.schema += 1;
    assert!(invalid.digest().is_err());
    assert!(serde_json::from_value::<A>(json!("pause-or-ignore")).is_err());
    invalid = m.clone();
    invalid.cleanup[0].path = "SRC/alias".into();
    assert_eq!(invalid.digest(), Err(E::UnsafePath));
    invalid = m.clone();
    invalid
        .candidate_sha256
        .push(invalid.candidate_sha256[0].clone());
    assert_eq!(invalid.digest(), Err(E::InvalidState));
    let manifest = format!("effects/{hash}/effect_manifest.json");
    let receipt = format!("effects/{hash}/receipt.json");
    for (level, plan) in [
        (Strict, GatePlan::AwaitingOwner),
        (YoloArchGuard, GatePlan::AwaitingOwner),
        (Yolo, GatePlan::Automatic(AutoYolo)),
    ] {
        let (actual, bundle) = recipe.record(level, &hash).unwrap();
        assert_eq!(actual, plan);
        assert_eq!(bundle[&manifest], bytes);
        assert_eq!(sha256(&bundle[&manifest]), hash);
        if actual == GatePlan::AwaitingOwner {
            assert!(!bundle.contains_key(&receipt));
            assert_eq!(
                recipe.apply_automatic(level, &hash, |_| ()),
                Err(E::ApprovalRequired)
            );
            continue;
        }
        let r: Receipt = serde_json::from_slice(&bundle[&receipt]).unwrap();
        assert_eq!(
            (
                r.approval_mode,
                r.gate_class,
                r.provenance,
                r.actor.as_str(),
                r.proof
            ),
            (Yolo, Architectural, AutoYolo, "system", None)
        );
        let check = |b| {
            preflight(
                &src,
                &src.root_dir().unwrap(),
                "vibevm/workflows/s",
                vibe_workflow::model::StorageKind::Shared,
                None,
                b,
            )
            .map(|_| ())
        };
        assert!(check(bundle.clone()).is_ok());
        let mut orphan = bundle.clone();
        orphan.remove(&manifest);
        assert!(check(orphan).is_err());
        let mut swapped = bundle.clone();
        swapped.insert(manifest.clone(), b"{}".to_vec());
        assert!(check(swapped).is_err());
        let mut extra = bundle.clone();
        extra.insert(format!("effects/{hash}/other"), b"x".to_vec());
        assert!(check(extra).is_err());
    }
    put(&src, "tests/check.rs", b"dirty");
    assert_eq!(recipe.record(Yolo, &hash).unwrap_err(), E::StaleApproval);
    assert_eq!(
        recipe.apply_automatic(Yolo, &hash, |_| ()),
        Err(E::StaleApproval)
    );
    put(&src, "tests/check.rs", b"check");
    let review = recipe.evidence.skeptic.pop().unwrap();
    assert!(matches!(recipe.observe(), Err(E::SkepticRequired)));
    recipe.evidence.skeptic.push(review);
    recipe.operation = RecipeStep::Builtin(A::Promote);
    for level in [Strict, YoloArchGuard, Yolo] {
        assert_eq!(
            recipe.record(level, &hash).unwrap_err(),
            E::MissingSelection
        );
    }
    let s = json!({"selected":true,"candidate_sha256":sha256(b"before"),"project":m.project,"subject_revision":head,"session_id":m.session_id,"step_id":m.step_id});
    let data = serde_json::to_vec(&s).unwrap();
    put(&st, "evidence/choice", &data);
    recipe.evidence.selection = Some(ArtifactDigest {
        path: "evidence/choice".into(),
        sha256: sha256(&data),
    });
    assert!(recipe.observe().unwrap().manifest().selection.is_some());
    recipe.destination = Destination::Custom(&st);
    let id = recipe.observe().unwrap().manifest().destination.clone();
    assert!(id.starts_with("custom:"));
    assert!(!id.contains(local.path().to_str().unwrap()));
}
