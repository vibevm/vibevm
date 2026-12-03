//! Prebuilt Wave 1 witness. All mutations take place in disposable consumers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
#[path = "wave1_host_pilot/replay.rs"]
mod replay;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_workflow::{
    decision::{EffectAction, EffectManifest},
    gates::{Destination, GatePlan, Recipe, RecipeStep},
    model::{ApprovalProvenance, ControlLevel, GateClass},
    state::sha256,
};
const BASE: &str = "eb7d1fe52e5185c75012d315130b74055beec98c";
const LOCK: &str = "campaigns/vibesdd-adoption-2026-12/evidence/wave1-lock.json";
const PILOT: &str = "campaigns/vibesdd-adoption-2026-12/evidence/wave1-pilot.json";
const ID: &str = "chg-09400000000000000000000000000001";
const CHANGE: &str = "vibevm/vibespecs/changes/chg-09400000000000000000000000000001";
const FILE: &str = "vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml";
const SECTION: &str = "spec://org.vibevm.core/vibevm/common/PROP-094#host";
const FACT: &str = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED";
fn host() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_else(|| panic!("missing {k}"))
}
fn read(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}
fn put(p: &Path, b: impl AsRef<[u8]>) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b).unwrap();
}
fn git(root: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env(
            "GIT_CONFIG_GLOBAL",
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("absent-gitconfig"),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
fn checkout(src: &Path, rev: &str, root: &Path) {
    assert!(rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()));
    fs::create_dir(root).unwrap();
    git(
        root,
        &[
            "clone",
            "--quiet",
            "--shared",
            "--no-checkout",
            src.to_str().unwrap(),
            ".",
        ],
    );
    git(root, &["checkout", "--quiet", "--detach", rev]);
    assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), rev);
}
fn cli_path() -> PathBuf {
    std::env::var_os("WAVE1_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_vibe")))
}
fn cli(root: &Path, args: &[&str], ok: bool) -> Value {
    let home = root.parent().unwrap().join("owner");
    fs::create_dir_all(&home).unwrap();
    let o = Command::new(cli_path())
        .current_dir(root)
        .env("HOME", &home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("VIBE_AGENT_RELAY", "1")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        o.status.success(),
        ok,
        "{args:?}: {} {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    serde_json::from_slice(&o.stdout).unwrap()
}
fn wf(root: &Path, args: &[&str], ok: bool) -> Value {
    cli(root, &[&["workflow"][..], args].concat(), ok)
}
fn ack(root: &Path, v: &Value, e: Value, ok: bool) -> Value {
    let p = root.parent().unwrap().join("ack.json");
    put(&p, e.to_string());
    wf(
        root,
        &[
            "next",
            "--session",
            s(v, "session_id"),
            "--ack",
            s(v, "step_id"),
            "--issued-generation",
            &v["generation"].to_string(),
            "--evidence",
            p.to_str().unwrap(),
        ],
        ok,
    )
}
fn approve(root: &Path, v: &Value, level: ControlLevel) -> Value {
    assert_eq!(v["outcome"], "awaiting-owner");
    assert_eq!(
        ack(root, v, json!({"approve":true}), false)["code"],
        "WF-APPROVAL-REQUIRED"
    );
    let m: EffectManifest =
        serde_json::from_str(s(v, "decision_sheet").lines().last().unwrap()).unwrap();
    let digest = m.digest().unwrap();
    assert_eq!(digest, v["effect_manifest_sha256"]);
    let bytes = vibe_workflow::trust::decision_bytes(
        &m,
        git(root, &["rev-parse", "HEAD"]).trim(),
        level,
        GateClass::Architectural,
        ApprovalProvenance::HumanConfirmed,
    )
    .unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[46; 32]).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let home = root.parent().unwrap().join("owner");
    let pin = home.join(".vibe/trust/workflow-signers.toml");
    put(
        &pin,
        format!(
            "schema=1\n[[signers]]\nid='fixture'\npublic_key_hex='{}'\n",
            hex(key.public_key().as_ref())
        ),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (p, mode) in [
            (&home, 0o700),
            (&home.join(".vibe"), 0o700),
            (&home.join(".vibe/trust"), 0o700),
            (&pin, 0o600),
        ] {
            fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
        }
    }
    let proof = home.join("proof.json");
    put(
        &proof,
        json!({"signer_id":"fixture","signature_hex":hex(key.sign(&bytes).as_ref())}).to_string(),
    );
    wf(
        root,
        &[
            "decide",
            "--session",
            s(v, "session_id"),
            "--step",
            s(v, "step_id"),
            "--issued-generation",
            &v.get("issued_generation")
                .unwrap_or(&v["generation"])
                .to_string(),
            "--actor",
            "human",
            "--confirm-digest",
            &digest,
            "--proof",
            proof.to_str().unwrap(),
        ],
        true,
    )
}
fn receipt(
    dir: &Path,
    action: EffectAction,
    base: &str,
    step: &str,
    provenance: &str,
) -> EffectManifest {
    let (m, r) = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find_map(|p| {
            let m: EffectManifest =
                serde_json::from_value(read(&p.join("effect_manifest.json"))).unwrap();
            (m.action == action).then(|| (m, read(&p.join("receipt.json"))))
        })
        .unwrap();
    assert_eq!(m.base_revision, base);
    assert_eq!(m.step_id, step);
    assert_eq!(m.digest().unwrap(), r["effect_manifest_sha256"]);
    assert_eq!(r["provenance"], provenance);
    m
}
fn routine(root: &Path, level: ControlLevel, id: &str) {
    let p = vibe_safefs::Project::open(root).unwrap();
    let r = Recipe {
        consumer: &p,
        staging: &p,
        evidence_root: &p,
        destination: Destination::Private,
        operation: RecipeStep::Builtin(EffectAction::Diagnose),
        session_id: id.into(),
        step_id: "inspect".into(),
        candidates: vec!["vibe.toml".into()],
        fold: vec![],
        cleanup: vec![],
        tests: vec![],
        evidence: Default::default(),
    };
    let d = r.observe().unwrap().manifest().digest().unwrap();
    let (plan, b) = r.record(level, &d).unwrap();
    let row = b.get(&format!("effects/{d}/receipt.json"));
    match level {
        ControlLevel::Strict => {
            assert_eq!(plan, GatePlan::AwaitingOwner);
            assert!(row.is_none());
        }
        _ => {
            let v: Value = serde_json::from_slice(row.unwrap()).unwrap();
            assert_eq!(v["effect_manifest_sha256"], d);
            assert_eq!(
                v["provenance"],
                if level == ControlLevel::Yolo {
                    "auto-yolo"
                } else {
                    "auto-routine"
                }
            );
        }
    }
}
// Only the two input hunks are needed to exercise the gate; never represent them as an install.
fn stage(root: &Path) {
    let mut m: toml::Table =
        toml::from_str(&fs::read_to_string(root.join("vibe.toml")).unwrap()).unwrap();
    assert!(m["project"].get("process").is_none());
    m["project"]
        .as_table_mut()
        .unwrap()
        .insert("process".into(), "vibesdd".into());
    let mut l: toml::Table =
        toml::from_str(&fs::read_to_string(root.join("vibe.lock")).unwrap()).unwrap();
    let rows = l["package"].as_array_mut().unwrap();
    assert!(!rows.iter().any(|r| r["name"].as_str() == Some("vibesdd")));
    let old = rows
        .iter()
        .position(|r| r["name"].as_str() == Some("working-rules"))
        .unwrap();
    let template = rows.remove(old);
    for (n, v) in [("working-rules", "1.0.14"), ("vibesdd", "1.0.15")] {
        let slot = root.join(format!("vibevm/vibepacks/org.vibevm.world/{n}/v{v}"));
        m["requires"]["packages"]
            .as_table_mut()
            .unwrap()
            .insert(format!("flow:org.vibevm.world/{n}"), format!("={v}").into());
        let mut row = template.clone();
        row["name"] = n.into();
        row["version"] = v.into();
        row["content_hash"] = vibe_registry::compute_content_hash(&slot).unwrap().into();
        row["source_url"] = format!("file://{}", slot.display()).into();
        rows.push(row);
    }
    let names = ["vibe.toml", "vibe.lock"];
    let dir = root.join(".vibe/bridge-rehearsal");
    for (i, doc) in [m, l].iter().enumerate() {
        put(&dir.join(format!("{i}.json")),json!({"before":sha256(&fs::read(root.join(names[i])).unwrap()),"replacement":toml::to_string(doc).unwrap().as_bytes()}).to_string());
    }
    put(&dir.join("paths.json"), json!(names).to_string());
}
fn movement(root: &Path, level: ControlLevel, start: &Value, base: &str) {
    let id = s(start, "session_id");
    let move_to = |n: &str, to: &str| {
        wf(
            root,
            &[
                "move",
                "--session",
                id,
                "--step",
                "inspect",
                "--issued-generation",
                n,
                "--to",
                to,
            ],
            true,
        )
    };
    let mut v = move_to("1", "shared");
    if level != ControlLevel::Yolo {
        assert!(
            !root
                .join(format!("vibevm/workflows/{id}/commit.json"))
                .exists()
        );
        v = approve(root, &v, level);
    }
    let locator = root.join(format!(".vibe/workflow-local/{id}/locator.json"));
    assert_eq!(read(&locator)["storage"], "shared");
    let shared = format!("vibevm/workflows/{id}");
    assert_eq!(v["generation"], 2);
    receipt(
        &root.join(&shared).join("generations/2/effects"),
        EffectAction::Publish,
        base,
        "inspect",
        if level == ControlLevel::Yolo {
            "auto-yolo"
        } else {
            "human-confirmed"
        },
    );
    // Publish the exact generation to a disposable Git ref. Moving the locator cannot retract it.
    git(root, &["add", "--", &shared]);
    let tree = git(root, &["write-tree"]);
    let history = git(
        root,
        &[
            "commit-tree",
            tree.trim(),
            "-p",
            base,
            "-m",
            "Published snapshot",
        ],
    );
    git(
        root,
        &["update-ref", "refs/heads/published", history.trim()],
    );
    git(root, &["restore", "--staged", "--", &shared]);
    let published = git(root, &["show", &format!("published:{shared}/commit.json")]);
    let back = move_to("2", "private");
    assert_eq!(back["history_erased"], false);
    assert_eq!(read(&locator)["storage"], "private");
    let v = wf(root, &["status", "--session", id], true);
    let next = ack(root, &v, json!({"change_id":null}), true);
    assert_eq!(next["step_id"], "create-change");
    assert_eq!(
        read(&root.join(format!(".vibe/workflows/{id}/commit.json")))["generation"],
        next["generation"]
    );
    assert_eq!(
        git(root, &["show", &format!("published:{shared}/commit.json")]),
        published
    );
}
fn controls(base: &str) {
    for level in [
        ControlLevel::Strict,
        ControlLevel::YoloArchGuard,
        ControlLevel::Yolo,
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("consumer");
        checkout(&host(), base, &root);
        stage(&root);
        let start = |key| {
            let mut a = vec!["start", "--track", "bridge", "--creation-key", key];
            if level != ControlLevel::YoloArchGuard {
                a.extend([
                    "--control-level",
                    if level == ControlLevel::Strict {
                        "strict"
                    } else {
                        "yolo"
                    },
                ]);
            }
            wf(&root, &a, true)
        };
        let v = start("legacy");
        routine(&root, level, s(&v, "session_id"));
        let inv: Value =
            serde_json::from_str(v["prompt"]["expected_evidence"][1].as_str().unwrap()).unwrap();
        assert_eq!(inv["base_revision"], base);
        assert!(inv["process"].is_null());
        let mut bad = inv.clone();
        bad["manifest_sha256"] = "wrong".into();
        assert_eq!(ack(&root, &v, bad, false)["code"], "WF-STALE-APPROVAL");
        let mut approved = ack(&root, &v, inv, true);
        if level != ControlLevel::Yolo {
            approved = approve(&root, &approved, level);
        }
        assert_eq!(approved["step_id"], "install-enrollment");
        let dir = root.join(format!(
            ".vibe/workflows/{}/generations/{}/effects",
            s(&v, "session_id"),
            approved["generation"]
        ));
        let m = receipt(
            &dir,
            EffectAction::Enroll,
            base,
            "approve-enrollment",
            if level == ControlLevel::Yolo {
                "auto-yolo"
            } else {
                "human-confirmed"
            },
        );
        assert_eq!(
            m.candidate_sha256,
            [sha256(&fs::read(root.join("vibe.toml")).unwrap())]
        );
        assert_eq!(m.fold.len(), 2);
        movement(&root, level, &start("move"), base);
    }
}
fn real() -> bool {
    std::env::var_os("WAVE1_REQUIRE_REAL_RECEIPT").is_some_and(|v| v == "1")
}
fn verify_scoped_coverage(subject: &Path, obs: &Value) {
    let tmp = tempfile::tempdir().unwrap();
    let cov = tmp.path().join("cov");
    fs::create_dir_all(cov.join("settings")).unwrap();
    put(&cov.join(".gitignore"), "/observations.json\n/settings/\n");
    put(
        &cov.join("vibe.toml"),
        "[project]\ngroup = \"org.vibevm.core\"\nname = \"vibevm\"\nversion = \"1.0.14\"\nspec_format = \"xml\"\n",
    );
    put(
        &cov.join("specmap.toml"),
        "namespace = \"org.vibevm.core/vibevm\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"vibevm/vibespecs\"]\nspec_exclude = [\"vibevm/vibespecs/boot/STATIC.xml\"]\n",
    );
    put(
        &cov.join(FILE),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">PROP-094</title>\n  <HOST-BRIDGE-MIXED title=\"HOST-BRIDGE-MIXED\" kind=\"req\">\n    <p>Before.</p>\n  </HOST-BRIDGE-MIXED>\n</spec>\n",
    );
    put(
        &cov.join("crates/vibe-cli/tests/wave1_host_pilot.rs"),
        fs::read(subject.join("crates/vibe-cli/tests/wave1_host_pilot.rs")).unwrap(),
    );
    git(&cov, &["init", "-q"]);
    let run_cov = |args: &[&str]| {
        let o = Command::new(cli_path())
            .current_dir(&cov)
            .env("VIBE_SETTINGS", cov.join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("CI", "1")
            .stdin(std::process::Stdio::null())
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    };
    let inst = Command::new(cli_path())
        .current_dir(&cov)
        .env("VIBE_SETTINGS", cov.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("CI", "1")
        .stdin(std::process::Stdio::null())
        .args([
            "--offline",
            "install",
            "--no-default-registry",
            "--assume-yes",
        ])
        .output()
        .unwrap();
    assert!(
        inst.status.success(),
        "install: {}",
        String::from_utf8_lossy(&inst.stderr)
    );
    run_cov(&["change", "new", "--id", ID, "--title", "Coverage witness"]);
    run_cov(&[
        "change", "op", "retext", "--change", ID, "--target", FACT, "--body", "After.", "--pin",
    ]);
    git(&cov, &["add", "-f", "."]);
    git(&cov, &["commit", "-q", "-m", "scoped coverage"]);
    let oid = git(&cov, &["rev-parse", "HEAD"]).trim().to_owned();
    let mut scoped = obs.clone();
    scoped["commit"] = oid.into();
    put(&cov.join("observations.json"), json!([scoped]).to_string());
    let cov_ok = run_cov(&[
        "coverage",
        "--change",
        ID,
        "--evidence",
        "observations.json",
    ]);
    assert_eq!(cov_ok["snapshot"]["map_state"], "clean");
    assert_eq!(cov_ok["snapshot"]["evidence_policy"], "eligible");
    assert!(
        cov_ok["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["address"] == FACT && v["coverage_state"] == "verified-observed")
    );
    put(&cov.join("observations.json"), json!([obs]).to_string());
    let cov_stale = run_cov(&[
        "coverage",
        "--change",
        ID,
        "--evidence",
        "observations.json",
    ]);
    assert!(
        !cov_stale["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["address"] == FACT && v["coverage_state"] == "verified-observed")
    );
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn host_zero_bypass_witness() {
    if let Some(root) = std::env::var_os("WAVE1_SUBJECT_ROOT") {
        replay::explicit(&PathBuf::from(root));
    } else {
        assert!(!real(), "real witness requires an explicit candidate");
        let lock = host().join(LOCK);
        let base = if lock.exists() {
            s(&read(&lock), "base_revision").to_owned()
        } else {
            BASE.into()
        };
        controls(&base);
        replay::fixture();
    }
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn replay_uses_explicit_subject() {
    replay::fixture();
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn host_pilot_receipt_replays() {
    if real() || host().join(PILOT).exists() {
        replay::real_receipt();
    } else {
        replay::fixture();
    }
}
