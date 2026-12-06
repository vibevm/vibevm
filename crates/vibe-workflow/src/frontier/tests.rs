specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::{fs, path::Path, process::Command};
use vibe_requirements::change::review::review_change;
use vibe_workspace::{Workspace, vibedeps::sha256_bytes};
const URI: &str = "spec://org.fixture/alpha/common/SESSION#Rule";
const DAY: &str = "2026-12-03";
const FILE: &str = "crates/checks/tests/contract.rs";
const PROCESS: &str = "schema=1\nname='desk'\n[[artifact]]\nid='intent'\nrole='intent'\n[[artifact]]\nid='record'\npatterns=['review.md']\nneeds=['intent']\n[[gate]]\nid='presence'\nkind='review-recorded'\npattern='review.md'\n";
fn put(root: &Path, path: &str, body: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, body).unwrap();
}
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn baseline(root: &Path) {
    let project = "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\nprocess='desk'\n";
    let config = "namespace='org.fixture/alpha'\nscan_roots=['crates/checks']\nspec_roots=['vibevm/vibespecs']\n";
    put(root, "vibe.toml", project);
    put(root, "specmap.toml", config);
    let inputs = [
        ("specmap.toml", Some(sha256_bytes(config.as_bytes()))),
        ("vibe.toml", Some(sha256_bytes(project.as_bytes()))),
        ("vibe.lock", None),
    ]
    .map(|(path, sha256)| serde_json::json!({"root":root,"path":path,"sha256":sha256}));
    put(root,".vibe/specmap-authority.json", &serde_json::json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.fixture/alpha","self_namespace":"org.fixture/alpha","node_roots":{},"dependencies":[],"inputs":inputs}).to_string());
    put(root, "vibevm/vibespecs/processes/desk.toml", PROCESS);
    let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <Rule title=\"Rule\" kind=\"req\">\n    <p>Original.</p>\n  </Rule>\n</spec>\n";
    put(root, "vibevm/vibespecs/common/SESSION.xml", doc);
    put(
        root,
        "Cargo.toml",
        "[workspace]\nmembers=['crates/checks','marker']\nresolver='2'\n",
    );
    put(
        root,
        "crates/checks/Cargo.toml",
        "[package]\nname='checks'\nversion='0.1.0'\nedition='2021'\n[dev-dependencies]\nmarker={path='../../marker'}\n",
    );
    put(
        root,
        "marker/Cargo.toml",
        "[package]\nname='marker'\nversion='0.1.0'\nedition='2021'\n[lib]\nproc-macro=true\n",
    );
    put(
        root,
        "marker/src/lib.rs",
        "use proc_macro::TokenStream; #[proc_macro_attribute] pub fn verifies(_: TokenStream, item: TokenStream) -> TokenStream {item}",
    );
    put(
        root,
        FILE,
        &format!(
            "use marker::verifies;\n#[verifies(\"{URI}\")]\n#[test]\nfn establishes_rule() {{ assert_eq!(2 + 2, 4); }}\n"
        ),
    );
    put(root, ".gitignore", ".vibe/\n");
    git(root, &["init", "-q"]);
    git(root, &["add", "-f", "."]);
    git(root, &["commit", "-qm", "fixture"]);
}
fn create(root: &Path, change: &Path, id: &str) -> String {
    put(
        change,
        "change.toml",
        &format!(
            "schema=1\n[change]\nid='{id}'\nselected_node='.'\nslug='change-rule'\ntitle='Change rule'\n[[documents]]\nrole='intent'\npath='intent.md'\nnormative=true\ninput=true\n[[documents]]\nrole='acceptance'\npath='acceptance.md'\nnormative=true\ninput=true\n"
        ),
    );
    put(change, "intent.md", "# Intent\n@fact:INTENT Change rule.\n");
    put(
        change,
        "acceptance.md",
        "# Acceptance\n@fact:ACCEPT Verify rule.\n",
    );
    put(change, "review.md", "Recorded, not approved.\n");
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='retext'\ntarget='{URI}'\npayload='payload/op-1.xml'\n"
    );
    put(change, "delta.toml", &delta);
    put(
        change,
        "payload/op-1.xml",
        &fs::read_to_string(root.join("vibevm/vibespecs/common/SESSION.xml"))
            .unwrap()
            .replace("Original.", "Revised."),
    );
    let selected = Workspace::discover_selected(root).unwrap();
    let review = review_change(&selected, id, None, false, DAY, &HostTraceCoverage).unwrap();
    put(
        change,
        "delta.toml",
        &format!(
            "{delta}base='{}'\n",
            review.operations[0].current_digest.as_deref().unwrap()
        ),
    );
    fs::read_to_string(change.join("change.toml")).unwrap()
}
fn ack(store: &Store, v: &Value, e: Value) -> Transition<Value> {
    let bytes = canonical(&e)?;
    let req = MutationRequest {
        schema: 1,
        session_id: v["session_id"].as_str().unwrap().into(),
        issued_generation: v["generation"].as_u64(),
        expected_predecessor: Some(v["step_id"].as_str().unwrap().into()),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(sha256(&bytes)),
            selections: Default::default(),
            verdict_input: None,
        },
    };
    next(
        store,
        &req,
        store.status(&req.session_id)?["generation"]
            .as_u64()
            .unwrap(),
        Some(&bytes),
        DAY,
    )
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
fn frontier_uses_observations_and_halts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("project");
    if std::env::var_os("BRIDGE_PROOF").is_none() {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "frontier::tests::frontier_uses_observations_and_halts",
                "--exact",
                "--nocapture",
            ])
            .env("BRIDGE_PROOF", &root)
            .env("VIBE_SETTINGS", root.join("settings"))
            .env(
                "RUSTUP_HOME",
                std::env::var_os("RUSTUP_HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| {
                        std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup")
                    }),
            )
            .env("HOME", temp.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let root = std::path::PathBuf::from(std::env::var_os("BRIDGE_PROOF").unwrap());
    baseline(&root);
    let project = Project::open(&root).unwrap();
    let store = Store::new(&project);
    let id = crate::state::session_id("pilot").unwrap();
    let req = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: None,
        issued_generation: None,
        op: Operation::Start {
            creation_key: "pilot".into(),
            track: WorkflowTrack::Bridge,
            control_level: ControlLevel::Strict,
            storage: StorageKind::Private,
            destination_id: "private".into(),
        },
    };
    let mut import = req.clone();
    if let Operation::Start { track, .. } = &mut import.op {
        *track = WorkflowTrack::Import;
    }
    assert_eq!(start(&store, &import).unwrap_err().code, MissingSelection);
    if let Operation::Start { track, .. } = &mut import.op {
        *track = WorkflowTrack::Adopt;
    }
    assert_eq!(start(&store, &import).unwrap_err().code, MissingSelection);
    assert_eq!(
        start_selected(&store, &req, Some("unavailable"))
            .unwrap_err()
            .code,
        UnsupportedTrack
    );
    let v = start(&store, &req).unwrap();
    assert_eq!(v, start(&Store::new(&project), &req).unwrap());
    let none = json!({"change_id":null});
    let creation = ack(&store, &v, none.clone()).unwrap();
    assert_eq!(creation, ack(&store, &v, none).unwrap());
    let name = recipe::name(&id);
    let change = root.join(recipe::dir(&name));
    let selection = json!({"change_id":name});
    assert_eq!(
        creation["prompt"]["write_area"],
        json!([recipe::dir(&name)])
    );
    assert_eq!(
        ack(&store, &creation, selection.clone()).unwrap_err().code,
        PrerequisiteMissing
    );
    let original = create(&root, &change, &name);
    let questions = |q: &str| {
        put(
            &change,
            "change.toml",
            &format!(
                "{original}\n[[metadata.questions]]\nid='{q}'\ntext='Why?'\nasked_at='{DAY}'\n"
            ),
        )
    };
    questions("first");
    let mut v = ack(&store, &creation, selection).unwrap();
    assert_eq!(v["step_id"], "review");
    let first = v.clone();
    for n in 1..=4 {
        questions(&format!("q-{n}"));
        v = ack(&store, &v, json!({"observe":true})).unwrap();
        assert_eq!(
            v["outcome"],
            if n == 4 {
                "halted-repeat"
            } else {
                "repair-needed"
            }
        );
        if n == 2 {
            assert_eq!(
                ack(&store, &first, json!({"run_id":"late"}))
                    .unwrap_err()
                    .code,
                StalePredecessor
            );
            assert_eq!(store.status(&id).unwrap()["generation"], v["generation"]);
        }
    }
    assert!(
        v["prompt"]["body"]
            .as_str()
            .unwrap()
            .contains("WF-REPEAT-HALT")
    );
    put(&change, "change.toml", &original);
    git(&root, &["add", "vibevm/vibespecs/changes"]);
    git(&root, &["commit", "-qm", "create change"]);
    v = ack(&store, &v, json!({"outcome":"pass"})).unwrap();
    assert_eq!(v["step_id"], "tests");
    let fake = json!({"outcome":"pass","run_id":"one"});
    let repair = ack(&store, &v, fake.clone()).unwrap();
    assert_eq!(repair, ack(&store, &v, fake).unwrap());
    let halt = ack(&store, &repair, json!({"outcome":"pass","run_id":"two"})).unwrap();
    assert_eq!(halt["outcome"], "halted-repeat");
    put(&root, "outside.txt", "survives");
    let go = json!({"observe":true});
    assert_eq!(
        ack(&store, &halt, go.clone()).unwrap_err().code,
        WriteAreaViolation
    );
    assert_eq!(
        fs::read_to_string(root.join("outside.txt")).unwrap(),
        "survives"
    );
    assert_eq!(store.status(&id).unwrap()["generation"], halt["generation"]);
    fs::remove_file(root.join("outside.txt")).unwrap();
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
    let pause = ack(&store, &halt, go.clone()).unwrap();
    assert_eq!(pause["outcome"], "awaiting-owner", "{pause}");
    assert_eq!(
        store.status(&id).unwrap()["decision_sheet"],
        pause["decision_sheet"]
    );
    assert_eq!(
        ack(&store, &pause, go.clone()).unwrap_err().code,
        ApprovalRequired
    );
    let digest = pause["effect_manifest_sha256"].as_str().unwrap();
    let m: crate::decision::EffectManifest = serde_json::from_slice(
        &fs::read(root.join(format!(
            ".vibe/workflows/{id}/generations/{}/effects/{digest}/effect_manifest.json",
            pause["generation"]
        )))
        .unwrap(),
    )
    .unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let key = Ed25519KeyPair::from_seed_unchecked(&[23; 32]).unwrap();
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    put(
        &home,
        ".vibe/trust/workflow-signers.toml",
        &format!(
            "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'",
            hex(key.public_key().as_ref())
        ),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (path, mode) in [
            ("", 0o700),
            (".vibe", 0o700),
            (".vibe/trust", 0o700),
            (".vibe/trust/workflow-signers.toml", 0o600),
        ] {
            fs::set_permissions(home.join(path), fs::Permissions::from_mode(mode)).unwrap();
        }
    }
    let signed = crate::trust::decision_bytes(
        &m,
        &m.base_revision,
        ControlLevel::Strict,
        GateClass::Architectural,
        ApprovalProvenance::HumanConfirmed,
    )
    .unwrap();
    let proof =
        canonical(&json!({"signer_id":"owner","signature_hex":hex(key.sign(&signed).as_ref())}))
            .unwrap();
    let n = pause["generation"].as_u64().unwrap();
    let decide = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        issued_generation: Some(n),
        expected_predecessor: Some("owner".into()),
        op: Operation::Decide {
            pending_token: None,
            actor: "human".into(),
            expected_manifest_sha256: digest.into(),
            proof_sha256: sha256(&proof),
        },
    };
    let approved = submit_decision(&store, &decide, n, &proof, DAY).unwrap();
    assert_eq!(
        approved,
        submit_decision(&store, &decide, n, &proof, DAY).unwrap()
    );
    let source = fs::read_to_string(root.join(FILE)).unwrap();
    put(&root, FILE, &source.replace("2 + 2", "2 + 3"));
    assert_eq!(
        ack(&store, &approved, go.clone()).unwrap_err().code,
        StaleApproval
    );
    assert_eq!(
        store.status(&id).unwrap()["generation"],
        approved["generation"]
    );
    put(&root, FILE, &source);
    assert_eq!(ack(&store, &approved, go).unwrap()["outcome"], "completed");
}
