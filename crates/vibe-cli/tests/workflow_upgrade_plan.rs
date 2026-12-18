//! Exercise the real scoped updater and migration planner from an isolated CLI session.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
use serde_json::{Value, json};
mod common;
use common::{app_registry::AppRegistry, org_host::git};
use std::{fs, path::Path};
use vibe_core::manifest::{CURRENT_ABSENT, LEGACY_ABSENT, SNAPSHOT_TO_COPY};
use vibe_workflow::state::sha256;
fn put(root: &Path, path: &str, data: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap()
}
fn release(root: &Path, name: &str, v: &str) {
    put(
        root,
        &format!("vibevm/vibepacks/org.example/{name}/v{v}/vibe.toml"),
        &format!("[package]\ngroup='org.example'\nname='{name}'\nversion='{v}'\nkind='flow'\n"),
    )
}
const COORD: &str = "org.example/alpha";
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
fn upgrade_plan_keeps_file_authority_separate_from_release() {
    let fixture = AppRegistry::new();
    let root = fixture.root.path().join("consumer");
    let home = fixture.home();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir_all(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let manifest = "[project]\ngroup='org.example'\nname='desk'\nversion='1.0.0'\n[requires.packages]\n'org.example/alpha'='^1.0.14'\n'org.example/other'='=1.0.14'\n";
    let legacy = "[package]\nname=\"demo\"\ngroup=\"org.example\"\nkind=\"flow\"\nversion=\"1.1.0\"\nmaterialization=\"snapshot\"\n";
    put(&root, "vibe.toml", manifest);
    put(&root, "legacy/vibe.toml", legacy);
    put(&root, ".gitignore", ".vibe/\n");
    let run = |args: &[&str]| {
        let mut cmd = fixture.user.vibe();
        cmd.current_dir(&root)
            .env("HOME", &home)
            .env("VIBE_SETTINGS", root.join(".vibe/test-settings"))
            .env(
                "RUSTUP_HOME",
                std::env::var_os("RUSTUP_HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| dirs::home_dir().unwrap().join(".rustup")),
            )
            .args(args)
            .output()
            .unwrap()
    };
    for name in ["alpha", "other"] {
        release(&root, name, "1.0.14");
    }
    assert!(
        run(&["--offline", "install", "--assume-yes"])
            .status
            .success()
    );
    git(&root, &["init", "-q"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["-c", "commit.gpgsign=false", "commit", "-qm", "fixture"],
    );
    let wf = |args: &[&str], ok| {
        let o = run(&[&["--json", "workflow"][..], args].concat());
        assert_eq!(o.status.success(), ok, "{args:?}: {o:?}");
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    };
    let start = |key: &str| {
        wf(
            &["start", "--track", "upgrade", "--creation-key", key],
            true,
        )
    };
    let ack = |v: &Value, e: Value, ok| {
        let f = home.join("evidence");
        fs::write(&f, e.to_string()).unwrap();
        wf(
            &[
                "next",
                "--session",
                v["session_id"].as_str().unwrap(),
                "--ack",
                v["step_id"].as_str().unwrap(),
                "--issued-generation",
                &v["generation"].to_string(),
                "--evidence",
                f.to_str().unwrap(),
            ],
            ok,
        )
    };
    let request = json!({"coordinate":COORD,"registry":"vibevm/vibepacks","target":"1.0.15","manifests":{"legacy/vibe.toml":{"source_profile":LEGACY_ABSENT,"target_profile":CURRENT_ABSENT,"recipe":SNAPSHOT_TO_COPY}}});
    let parse =
        |v: &Value| serde_json::from_str::<Value>(v["prompt"]["body"].as_str().unwrap()).unwrap();
    let plan = |key: &str| ack(&start(key), request.clone(), true);
    let lock = fs::read(root.join("vibe.lock")).unwrap();
    release(&root, "alpha", "1.0.15");
    release(&root, "alpha", "1.0.16");
    let wrong = parse(&plan("mismatch"));
    assert_eq!(wrong["resolved"], "1.0.16");
    assert_eq!(wrong["effects"], json!([]));
    fs::remove_dir_all(root.join("vibevm/vibepacks/org.example/alpha/v1.0.16")).unwrap();
    put(&root, "vibe.toml", &manifest.replace("^1.0.14", "=1.0.14"));
    let proposal = parse(&plan("constraint"));
    assert_eq!(proposal["effects"].as_array().unwrap().len(), 1);
    assert_eq!(proposal["effects"][0]["kind"], "constraint-proposal");
    put(&root, "vibe.toml", manifest);
    let view = plan("positive");
    let positive = parse(&view);
    assert_eq!(positive["status"], "planned");
    let e = &positive["effects"];
    assert_eq!(e[0]["kind"], "update-lock");
    assert_eq!(e[1]["kind"], "migrate-manifest");
    assert_eq!(e[1]["stdin_json"]["operation"], "apply");
    assert!(e[1]["stdin_json"].get("authority").is_none());
    assert_eq!(fs::read(root.join("vibe.lock")).unwrap(), lock);
    assert_eq!(
        fs::read_to_string(root.join("legacy/vibe.toml")).unwrap(),
        legacy
    );
    let review = json!({"review":sha256(positive.to_string().as_bytes())});
    let slot = "vibevm/vibepacks/org.example/alpha/v1.0.15/note";
    put(&root, slot, "changed");
    assert!(!ack(&view, review.clone(), false)["ok"].as_bool().unwrap());
    fs::remove_file(root.join(slot)).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for mode in [0o720, 0o702] {
            fs::set_permissions(&home, fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(ack(&view, review.clone(), false)["code"], "WF-UNSAFE-PATH");
        }
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let issued = ack(&view, review, true);
    assert_eq!(issued["step_id"], "update-lock");
    assert!(
        run(&["--offline", "update", COORD, "--assume-yes"])
            .status
            .success()
    );
    let post = fs::read_to_string(root.join("vibe.lock")).unwrap();
    assert!(post.contains("version = \"1.0.15\""));
    assert!(
        root.join("vibevm/vibedeps/org.example.alpha/1.0.15/vibe.toml")
            .is_file()
    );
    let next = ack(&issued, json!({}), true);
    assert_eq!(next["step_id"], e[1]["id"]);
    put(
        &root,
        "vibevm/workflow.toml",
        "schema=1\ncontrol_level=\"yolo\"\n",
    );
    // An independently selected native change must pass a real architectural gate.
    let id = "edit-rule";
    let change = root.join("vibevm/vibespecs/changes").join(id);
    let project = manifest.replace(
        "[requires.packages]",
        "process=\"desk\"\n[requires.packages]",
    );
    contract_files(&root, &project);
    create(&root, &change, id);
    git(&root, &["add", "."]);
    git(&root, &["add", "-f", ".vibe/specmap-authority.json"]);
    git(&root, &["commit", "-qm", "selected candidate"]);
    let mut selected = request.clone();
    selected["manifests"] = json!({});
    selected["semantic_fold"] = json!(id);
    let review = ack(&start("semantic"), selected, true);
    let plan = parse(&review);
    assert_eq!(plan["effects"][1]["kind"], "semantic-fold");
    let update = ack(
        &review,
        json!({"review":sha256(plan.to_string().as_bytes())}),
        true,
    );
    // The target was already verified in the first session; observe it without replaying the update.
    let inspect = ack(&update, json!({}), true);
    assert_eq!(inspect["step_id"], "semantic-review");
    let pause = ack(&inspect, json!({"observe":true}), true);
    assert_eq!(pause["outcome"], "awaiting-owner", "{pause}");
    let sheet = pause["decision_sheet"].as_str().unwrap();
    let m: Value = serde_json::from_str(sheet.lines().last().unwrap()).unwrap();
    assert_eq!(m["fold"][0]["path"], "vibevm/vibespecs/common/SESSION.xml");
    assert_eq!(
        ack(&pause, json!({"observe":true}), false)["code"],
        "WF-APPROVAL-REQUIRED"
    );
    let manifest: vibe_workflow::decision::EffectManifest = serde_json::from_value(m).unwrap();
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use vibe_workflow::model::{ApprovalProvenance, ControlLevel, GateClass};
    let bytes = vibe_workflow::trust::decision_bytes(
        &manifest,
        &manifest.base_revision,
        ControlLevel::Strict,
        GateClass::Architectural,
        ApprovalProvenance::HumanConfirmed,
    )
    .unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[23; 32]).unwrap();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    put(
        &home,
        ".vibe/trust/workflow-signers.toml",
        &format!(
            "schema=1\n[[signers]]\nid=\"owner\"\npublic_key_hex=\"{}\"\n",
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
    let proof = home.join("proof.json");
    fs::write(
        &proof,
        json!({"signer_id":"owner","signature_hex":hex(key.sign(&bytes).as_ref())}).to_string(),
    )
    .unwrap();
    let apply = wf(
        &[
            "decide",
            "--session",
            pause["session_id"].as_str().unwrap(),
            "--step",
            "owner",
            "--issued-generation",
            &pause["generation"].to_string(),
            "--actor",
            "human",
            "--confirm-digest",
            pause["effect_manifest_sha256"].as_str().unwrap(),
            "--proof",
            proof.to_str().unwrap(),
        ],
        true,
    );
    assert_eq!(apply["step_id"], "verify-completion");
    assert_eq!(
        ack(&apply, json!({"observe":true}), false)["code"],
        "WF-WRITE-AREA-VIOLATION"
    );
    let applied = run(&["change", "apply", id]);
    assert!(applied.status.success(), "{applied:?}");
    assert_eq!(
        ack(&apply, json!({"observe":true}), true)["outcome"],
        "completed"
    );
}

use vibe_requirements::change::review::review_change;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::Workspace;
const URI: &str = "spec://org.example/desk/common/SESSION#Rule";
const DAY: &str = "2026-12-03";
const FILE: &str = "crates/checks/tests/contract.rs";
const PROCESS: &str = "schema=1\nname='desk'\n[[artifact]]\nid='intent'\nrole='intent'\n[[artifact]]\nid='record'\npatterns=['review.md']\nneeds=['intent']\n[[gate]]\nid='presence'\nkind='review-recorded'\npattern='review.md'\n";
fn contract_files(root: &Path, project: &str) {
    let config = "namespace='org.example/desk'\nscan_roots=['crates/checks']\nspec_roots=['vibevm/vibespecs']\n";
    put(root, "vibe.toml", project);
    put(root, "specmap.toml", config);
    let inputs = [
        ("specmap.toml", Some(sha256(config.as_bytes()))),
        ("vibe.toml", Some(sha256(project.as_bytes()))),
        (
            "vibe.lock",
            Some(sha256(&fs::read(root.join("vibe.lock")).unwrap())),
        ),
    ]
    .map(|(path, sha256)| serde_json::json!({"root":root,"path":path,"sha256":sha256}));
    put(root,".vibe/specmap-authority.json", &serde_json::json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.example/desk","self_namespace":"org.example/desk","node_roots":{},"dependencies":[],"inputs":inputs}).to_string());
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
}
fn create(root: &Path, change: &Path, id: &str) {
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
}
