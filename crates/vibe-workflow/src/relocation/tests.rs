use crate::{
    error::WorkflowErrorCode::*,
    portable::Bundle,
    publication::tests::{git, signature, signer},
    state::{Store, session_id, sha256},
};
use serde_json::{Value, json};
use specmark::spec;
use std::{fs, os::unix::fs::symlink, path::Path};
use vibe_safefs::Project;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
fn move_has_one_authority() {
    let home = tempfile::tempdir().unwrap();
    let (pins, key) = signer();
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let p = Project::open(dir).unwrap();
    git(dir, &["init", "-q"]);
    p.write_atomic(".gitignore", b".vibe/\n").unwrap();
    p.write_atomic(
        "vibe.toml",
        b"[project]\nname='fixture'\ngroup='org.test'\nversion='1.0.0'\n",
    )
    .unwrap();
    git(dir, &["add", ".gitignore", "vibe.toml"]);
    git(dir, &["commit", "-qm", "base"]);
    let head = git(dir, &["rev-parse", "HEAD"]);
    let index = fs::read(dir.join(".git/index")).unwrap();
    let id = session_id("move").unwrap();
    let mut store = Store::new(&p);
    store.test_pins = Some(&pins);
    let start = serde_json::from_value(json!({"schema":1,"session_id":id,"issued_generation":null,"expected_predecessor":null,"op":"start","args":{"creation_key":"move","track":"bridge","control_level":"strict","storage":"private","destination_id":"private"}})).unwrap();
    let workflow = format!(
        "schema=1\nsession_id='{id}'\ntrack='bridge'\ncontrol_level='strict'\nstep_id='inspect'\nbase_revision='{head}'\noutcome='issue-prompt'\nrepair_history=[]\nmax_retries=3"
    );
    let candidates = format!(
        "schema=1\n[[candidates]]\nid='a'\ncandidate_sha256='{}'\nsource_path='src/a'\n[[candidates.evidence_refs]]\npath='evidence/a'\nsubject_revision='{head}'",
        sha256(b"a")
    );
    let b = Bundle::from([
        ("workflow.toml".into(), workflow.into_bytes()),
        ("candidates.toml".into(), candidates.into_bytes()),
        ("evidence/a".into(), b"evidence".to_vec()),
    ]);
    store
        .transact(&start, 0, None, |_| {
            Ok((b.clone(), json!({"session_id":id})))
        })
        .unwrap();
    let mut frontier = store.status(&id).unwrap();
    let request = |n: u64, storage: &str, dest: &str| {
        serde_json::from_value(json!({"schema":1,"session_id":id,"issued_generation":n,"expected_predecessor":"inspect","op":"move","args":{"storage":storage,"destination_id":dest}})).unwrap()
    };
    let privroot = dir.join(".vibe/workflows").join(&id);
    let shared = dir.join("vibevm/workflows").join(&id);
    let evidence = privroot.join("generations/1/evidence/a");
    let mv = request(1, "shared", "shared");
    let local = dir.join(".vibe/workflow-local").join(&id);
    let locator = fs::read(local.join("locator.json")).unwrap();
    assert_eq!(
        store
            .move_session(&request(1, "custom", "grant"), 1)
            .unwrap_err()
            .code,
        UnsafePath
    );
    fs::create_dir_all(&shared).unwrap();
    assert_eq!(store.move_session(&mv, 1).unwrap_err().code, UnsafePath);
    fs::remove_dir(&shared).unwrap();
    let alias = shared.with_file_name(id.to_uppercase());
    fs::create_dir(&alias).unwrap();
    assert_eq!(store.move_session(&mv, 1).unwrap_err().code, UnsafePath);
    fs::remove_dir(alias).unwrap();
    let sentinel = home.path().join("sentinel");
    fs::write(&sentinel, b"untouched").unwrap();
    symlink(home.path(), &shared).unwrap();
    assert_eq!(store.move_session(&mv, 1).unwrap_err().code, UnsafePath);
    fs::remove_file(&shared).unwrap();
    fs::write(&evidence, b"VIBE_PRIVATE").unwrap();
    assert_eq!(store.move_session(&mv, 1).unwrap_err().code, SecretDetected);
    fs::write(&evidence, b"evidence").unwrap();
    let preview = store.move_session(&mv, 1).unwrap();
    let (decision, proof, manifest) = signature(&preview, &key);
    assert!(store.decide_pending(&decision, 1, b"{}").is_err());
    let pending: Value =
        serde_json::from_slice(&fs::read(local.join("pending.json")).unwrap()).unwrap();
    let staged = local
        .join(pending["stage"].as_str().unwrap())
        .join("evidence/a");
    fs::write(&staged, b"changed").unwrap();
    assert!(store.decide_pending(&decision, 1, &proof).is_err());
    fs::write(&staged, b"evidence").unwrap();
    assert!(!shared.exists());
    assert_eq!(locator, fs::read(local.join("locator.json")).unwrap());
    let moved = store.decide_pending(&decision, 1, &proof).unwrap();
    assert_eq!(store.move_session(&mv, 1).unwrap(), moved);
    assert_eq!(store.decide_pending(&decision, 1, &proof).unwrap(), moved);
    frontier["generation"] = 2.into();
    assert_eq!(store.status(&id).unwrap(), frontier);
    assert!(!privroot.exists());
    let receipt = Path::new("effects")
        .join(manifest.digest().unwrap())
        .join("receipt.json");
    let signed = fs::read(shared.join("generations/2").join(&receipt)).unwrap();
    let private = request(2, "private", "private");
    let back = store.move_session(&private, 2).unwrap();
    assert_eq!(back["history_erased"], false);
    assert_eq!(back, store.move_session(&private, 2).unwrap());
    assert!(!shared.exists());
    frontier["generation"] = 3.into();
    assert_eq!(store.status(&id).unwrap(), frontier);
    let custom = tempfile::tempdir().unwrap();
    let grant = Project::open(custom.path()).unwrap();
    let granted = store.with_grant("grant", &grant);
    let third = request(3, "custom", "grant");
    assert_eq!(granted.move_session(&third, 3).unwrap()["generation"], 4);
    frontier["generation"] = 4.into();
    assert_eq!(granted.status(&id).unwrap(), frontier);
    assert!(!privroot.exists());
    assert!(Store::new(&p).status(&id).is_err());
    let latest = custom.path().join(&id).join("generations/4");
    for (k, v) in b {
        assert_eq!(fs::read(latest.join(k)).unwrap(), v);
    }
    assert_eq!(fs::read(latest.join(receipt)).unwrap(), signed);
    assert_eq!(fs::read(sentinel).unwrap(), b"untouched");
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
}
