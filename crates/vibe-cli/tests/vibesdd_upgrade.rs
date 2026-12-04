//! Compose an offline update with independently authorized consumer changes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
mod common;
#[path = "../src/commands/workflow/upgrade_preview.rs"]
mod upgrade_preview;
mod upgrade_support;
use anyhow::Result;
use common::org_host::git;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use upgrade_preview::Preview;
use upgrade_support::*;
use vibe_safefs::Project;
use vibe_workflow::{
    decision::EffectManifest,
    model::{ApprovalProvenance, ControlLevel, GateClass},
    tracks::upgrade::{LocalConsumerContext, resume_upgrade},
};

const RULE: &str = "vibevm/vibespecs/common/RULE.xml";
const URI: &str = "spec://org.example/desk/common/RULE#Rule";
const ID: &str = "revise-rule";
const HISTORY: &str = "<spec xmlns=\"https://vibevm.org/spec/1\"><Old kind=\"req\" title=\"History\"><p>Preserve the historical promise.</p></Old></spec>\n";
const SELECTED: &str = "vibevm/vibespecs/TIMEOUT.xml";
const NEIGHBOR: &str = "vibevm/vibespecs/HISTORICAL.xml";
const RELEASE: &str = "vibevm/vibepacks/org.fixture/alpha/v1.0.15";
const SLOT: &str = "vibevm/vibedeps/org.fixture.alpha/1.0.15";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn history(f: &Fixture) {
    assert_eq!(fs::read(f.root.join(NEIGHBOR)).unwrap(), HISTORY.as_bytes());
    assert_eq!(
        fs::read(f.root.join("history/vibe.toml")).unwrap(),
        BEFORE.as_bytes()
    );
}
fn seed(f: &Fixture) {
    let p = &f.root;
    let m = fs::read_to_string(p.join("vibe.toml"))
        .unwrap()
        .replace("[project]", "[project]\nprocess='vibesdd'");
    put(p, "vibe.toml", m);
    let package = p.join(RELEASE);
    let declared = fs::read_to_string(package.join("vibe.toml")).unwrap()
        + "\n[[skill]]\nname='timeout'\npath='skills/timeout'\ninclude=['SKILL.md']\n";
    put(&package, "vibe.toml", declared);
    put(&package, "skills/timeout/SKILL.md", "Review the timeout.\n");
    put(p, NEIGHBOR, HISTORY);
    put(
        p,
        SELECTED,
        vibe_specdoc::to_xml(
            &vibe_specdoc::from_markdown("@fact:Wait Bound the wait. @status:spec/done\n").unwrap(),
        ),
    );
    let files = [
        (
            RULE,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <Rule title=\"Rule\" kind=\"req\">\n    <p>Original.</p>\n  </Rule>\n</spec>\n",
        ),
        (
            "vibevm/vibespecs/processes/vibesdd.toml",
            "schema=1\nname='vibesdd'\n[[artifact]]\nid='intent'\nrole='intent'\n[[artifact]]\nid='record'\npatterns=['review.md']\nneeds=['intent']\n[[gate]]\nid='presence'\nkind='review-recorded'\npattern='review.md'\n",
        ),
        (
            "specmap.toml",
            "namespace='org.example/desk'\nscan_roots=['crates/checks']\nspec_roots=['vibevm/vibespecs/common']\n",
        ),
        (
            "Cargo.toml",
            "[workspace]\nmembers=['crates/checks','marker']\nresolver='2'\n",
        ),
        (
            "crates/checks/Cargo.toml",
            "[package]\nname='checks'\nversion='0.1.0'\nedition='2021'\n[dev-dependencies]\nmarker={path='../../marker'}\n",
        ),
        (
            "marker/Cargo.toml",
            "[package]\nname='marker'\nversion='0.1.0'\nedition='2021'\n[lib]\nproc-macro=true\n",
        ),
        (
            "marker/src/lib.rs",
            "use proc_macro::TokenStream; #[proc_macro_attribute] pub fn verifies(_:TokenStream,i:TokenStream)->TokenStream{i}",
        ),
    ];
    for (name, data) in files {
        put(p, name, data);
    }
    put(
        p,
        "crates/checks/tests/contract.rs",
        format!(
            "use marker::verifies;\n#[verifies(\"{URI}\")]\n#[test]\nfn rule() {{ assert!(include_str!(\"../../../{RULE}\").contains(\"<Rule \")); }}\n"
        ),
    );
    let change = p.join("vibevm/vibespecs/changes").join(ID);
    put(
        &change,
        "change.toml",
        format!(
            "schema=1\n[change]\nid='{ID}'\nselected_node='.'\nslug='{ID}'\ntitle='Revise rule'\n[[documents]]\nrole='intent'\npath='intent.md'\nnormative=true\ninput=true\n[[documents]]\nrole='acceptance'\npath='acceptance.md'\nnormative=true\ninput=true\n"
        ),
    );
    put(&change, "intent.md", "@fact:Intent Revise the rule.\n");
    put(&change, "acceptance.md", "@fact:Accept Verify the rule.\n");
    put(&change, "review.md", "Recorded for owner review.\n");
    put(
        &change,
        "delta.toml",
        format!(
            "schema=1\n[[operation]]\nid='op-edit'\nclass='retext'\ntarget='{URI}'\npayload='payload/edit.xml'\n"
        ),
    );
    put(
        &change,
        "payload/edit.xml",
        fs::read_to_string(p.join(RULE))
            .unwrap()
            .replace("Original.", "Revised."),
    );
    f.run(&["change", "pin", ID], None, 0);
}
// Nested semantic verification executes a Rust witness with an isolated HOME. Pass
// the existing toolchain location without exposing the invoking user's settings.
fn wf(f: &Fixture, args: &[&str]) -> Value {
    let mut c = assert_cmd::Command::new(env!("CARGO_BIN_EXE_vibe"));
    c.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", &f.home)
        .env("USERPROFILE", &f.home)
        .env("VIBE_SETTINGS", f.root.join(".vibe/test-settings"))
        .env(
            "RUSTUP_HOME",
            std::env::var_os("RUSTUP_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| dirs::home_dir().unwrap().join(".rustup")),
        )
        .env("CARGO_BUILD_RUSTC_WRAPPER", "")
        .env("VIBE_UPGRADE_TARGET_RELATIVE", TARGET)
        .env("VIBE_UPGRADE_RECOVERY_STORE", &f.store);
    serde_json::from_slice(
        &c.current_dir(&f.root)
            .args(["--json", "workflow"])
            .args(args)
            .assert()
            .success()
            .get_output()
            .stdout,
    )
    .unwrap()
}
fn ack(f: &Fixture, v: &Value, e: Value) -> Value {
    let path = f.home.join("ack-evidence");
    fs::write(&path, e.to_string()).unwrap();
    wf(
        f,
        &[
            "next",
            "--session",
            v["session_id"].as_str().unwrap(),
            "--ack",
            v["step_id"].as_str().unwrap(),
            "--issued-generation",
            &v["generation"].to_string(),
            "--evidence",
            path.to_str().unwrap(),
        ],
    )
}
fn semantic(f: &Fixture) {
    let p = &f.root;
    // Freeze the actual post-update authority and candidate for the signed review.
    git(p, &["add", "."]);
    git(p, &["add", "-f", ".vibe/specmap-authority.json"]);
    git(
        p,
        &["-c", "commit.gpgsign=false", "commit", "-qm", "candidate"],
    );
    let select = ["start", "--track", "bridge", "--control-level", "strict"];
    let start = wf(f, &[&select[..], &["--creation-key", "semantic"]].concat());
    let tests = ack(f, &start, json!({"change_id":ID}));
    let pause = ack(f, &tests, json!({"observe":true}));
    assert_eq!(pause["outcome"], "awaiting-owner", "{pause}");
    let sheet = pause["decision_sheet"].as_str().unwrap();
    let m: EffectManifest = serde_json::from_str(sheet.lines().last().unwrap()).unwrap();
    assert_eq!(m.fold.len(), 1);
    assert_eq!(m.fold[0].path, RULE);
    let signed = vibe_workflow::trust::decision_bytes(
        &m,
        &m.base_revision,
        ControlLevel::Strict,
        GateClass::Architectural,
        ApprovalProvenance::HumanConfirmed,
    )
    .unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[71; 32]).unwrap();
    let hex = |b: &[u8]| b.iter().map(|n| format!("{n:02x}")).collect::<String>();
    let signer = ".vibe/trust/workflow-signers.toml";
    put(
        &f.home,
        signer,
        format!(
            "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'\n",
            hex(key.public_key().as_ref())
        ),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (path, mode) in [(".vibe", 0o700), (".vibe/trust", 0o700), (signer, 0o600)] {
            fs::set_permissions(f.home.join(path), fs::Permissions::from_mode(mode)).unwrap();
        }
    }
    let proof = f.home.join("proof.json");
    fs::write(
        &proof,
        json!({"signer_id":"owner","signature_hex":hex(key.sign(&signed).as_ref())}).to_string(),
    )
    .unwrap();
    let apply = wf(
        f,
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
    );
    assert_eq!(apply["step_id"], "verify-completion");
    let before = fs::read_to_string(p.join(RULE)).unwrap();
    f.run(&["change", "apply", ID], None, 0);
    history(f);
    assert_eq!(
        fs::read_to_string(p.join(RULE)).unwrap(),
        before.replace("Original.", "Revised.")
    );
    assert_eq!(
        ack(f, &apply, json!({"observe":true}))["outcome"],
        "completed"
    );
}
fn frontier(f: &Fixture) -> Value {
    let dirs = fs::read_dir(f.root.join(".vibe/workflows"))
        .unwrap()
        .map(|d| d.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(dirs.len(), 1);
    wf(f, &["next", "--session", &dirs[0]])
}
fn evidence(f: &Fixture, v: &Value) -> Value {
    let id = v["session_id"].as_str().unwrap();
    let n = &v["generation"];
    let path = format!(".vibe/workflows/{id}/generations/{n}/evidence/frontier.json");
    serde_json::from_slice::<Value>(&fs::read(f.root.join(path)).unwrap()).unwrap()["evidence"]
        .clone()
}
fn portable_lock(f: &Fixture, bytes: &[u8]) -> String {
    let text = std::str::from_utf8(bytes).unwrap();
    let lock = vibe_core::manifest::Lockfile::parse_str(text).unwrap();
    assert_eq!(lock.packages.len(), 1);
    let row = &lock.packages[0];
    let url = vibe_registry::vendor::file_url_for_dir(&f.root.join(RELEASE));
    assert_eq!(row.source_url.as_str(), url);
    assert_eq!(row.version.to_string(), "1.0.15");
    let time = &lock.meta.generated_at;
    assert!(vibe_core::timestamp::parse_unix_utc(time).is_some());
    text.replace(
        &format!("source_url = \"{url}\""),
        &format!("source_url = \"{RELEASE}\""),
    )
    .replace(
        &format!("generated_at = \"{time}\""),
        "generated_at = \"<clock>\"",
    )
}
type Files = BTreeMap<String, Vec<u8>>;
fn consumer(f: &Fixture) -> Files {
    let mut out = Files::new();
    for e in walkdir::WalkDir::new(&f.root)
        .into_iter()
        .filter_entry(|e| ![".git", ".vibe"].iter().any(|d| e.path() == f.root.join(d)))
    {
        let e = e.unwrap();
        if e.file_type().is_dir() {
            continue;
        }
        assert!(e.file_type().is_file());
        let rel = vibe_core::machine_json_path(e.path().strip_prefix(&f.root).unwrap());
        let b = fs::read(e.path()).unwrap();
        out.insert(
            rel.clone(),
            if rel == "vibe.lock" {
                portable_lock(f, &b).into_bytes()
            } else {
                b
            },
        );
    }
    out
}
#[derive(PartialEq, Eq, Clone, Copy)]
enum Route {
    Direct,
    Restart,
    Refuse,
}
fn exercise(route: Route) -> Result<(Vec<&'static str>, Files)> {
    let f = Fixture::new();
    seed(&f);
    let (plan, receipts) = f.verified_update();
    let mut issued = vec!["update-lock"];
    history(&f);
    let lock = fs::read(f.root.join("vibe.lock"))?;
    portable_lock(&f, &lock);
    assert_eq!(fs::read(f.root.join(SLOT).join("payload"))?, b"new");
    let v = frontier(&f);
    let state = evidence(&f, &v);
    assert_eq!(state["receipts"], receipts);
    assert_eq!(state["plan"], plan);
    let rows = serde_json::from_value::<Vec<_>>(state["receipts"].clone())?;
    let p = Project::open(&f.root)?;
    let h = Project::open(&f.home)?;
    let ctx = LocalConsumerContext(&p, &h);
    let issued_migration: Value = serde_json::from_str(v["prompt"]["body"].as_str().unwrap())?;
    assert_eq!(v["step_id"], issued_migration["id"]);
    let migration = if route == Route::Restart {
        let before = tree(f.temp.path());
        let absent = f.operation(
            json!({"schema":1,"operation":"inspect","operation_id":issued_migration["id"]}),
            1,
        );
        assert_eq!(absent["outcome"], "refused");
        assert_eq!(absent["error"]["code"], "journal_invalid");
        let view = resume_upgrade(&ctx, None, &state["plan"], &rows)?;
        assert_eq!(view["verified"], json!(["update-lock"]));
        assert_eq!(view["next"], issued_migration);
        assert!(view["recovery"].is_null());
        assert_eq!(tree(f.temp.path()), before);
        view["next"].clone()
    } else {
        issued_migration
    };
    let before = tree(&f.root);
    let mut request: Value = serde_json::from_str(
        migration["stdin_json"]["approved_request_json"]
            .as_str()
            .unwrap(),
    )?;
    if route == Route::Refuse {
        request["recipe"] = json!("unsupported-upgrade-r1");
    }
    issued.push("plan-migration");
    let report: Value = serde_json::from_slice(&f.run(
        &["refactor", "plan-migration"],
        Some(&request),
        if route == Route::Refuse { 1 } else { 0 },
    ))?;
    if report["outcome"]["status"] == "refused" {
        assert_eq!(report["outcome"]["error"]["code"], "unknown_selection");
        let view = resume_upgrade(&ctx, None, &plan, &rows)?;
        assert_eq!(view["verified"], json!(["update-lock"]));
        assert_eq!(view["next"], migration);
        assert_eq!(fs::read(f.root.join(TARGET))?, BEFORE.as_bytes());
        assert_eq!(fs::read(f.root.join("vibe.lock"))?, lock);
        assert_eq!(tree(&f.root), before);
        history(&f);
        return Ok((issued, consumer(&f)));
    }
    assert_eq!(report["outcome"]["status"], "planned");
    issued.push("migrate-manifest");
    let applied = f.operation(migration["stdin_json"].clone(), 0);
    assert_eq!(applied["outcome"], "completed");
    assert_eq!(
        fs::read_to_string(f.root.join(TARGET))?,
        BEFORE.replace("\"snapshot\"", "\"copy\"")
    );
    history(&f);
    let end = ack(&f, &v, json!({"intent_id":applied["intent_id"]}));
    assert_eq!(end["outcome"], "completed");
    let r = evidence(&f, &end)["receipts"].clone();
    assert_eq!(
        r.as_array()
            .unwrap()
            .iter()
            .map(|r| &r["id"])
            .collect::<Vec<_>>(),
        [&json!("update-lock"), &migration["id"]]
    );
    let preview = Preview {
        project: &p,
        binary: Path::new(env!("CARGO_BIN_EXE_vibe")),
    };
    issued.push("convert-source");
    let c = preview.conversion(SELECTED, "markdown")?;
    preview.apply_conversion(&c, false)?;
    assert_eq!(fs::read(f.root.join(&c.target))?, c.output.as_bytes());
    assert!(!f.root.join(SELECTED).exists());
    history(&f);
    for status in ["created", "unchanged"] {
        issued.push("skill-install");
        let skill = preview.skill("timeout", "codex")?;
        assert_eq!(preview.apply_skill(&skill)?["status"], status);
        assert_eq!(
            fs::read(f.root.join(skill.destination).join("SKILL.md"))?,
            b"Review the timeout.\n"
        );
        history(&f);
    }
    issued.push("semantic-fold");
    semantic(&f);
    history(&f);
    assert_eq!(fs::read(f.root.join("vibe.lock"))?, lock);
    Ok((issued, consumer(&f)))
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE",
    r = 1
)]
fn interrupted_upgrade_matches_uninterrupted_and_stops_at_refusal() -> Result<()> {
    let (direct, expected) = exercise(Route::Direct)?;
    assert_eq!(
        direct,
        [
            "update-lock",
            "plan-migration",
            "migrate-manifest",
            "convert-source",
            "skill-install",
            "skill-install",
            "semantic-fold"
        ]
    );
    let (restart, actual) = exercise(Route::Restart)?;
    assert_eq!(restart, direct);
    assert_eq!(
        actual.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in expected {
        assert_eq!(actual[&path], bytes, "{path}");
    }
    let (refused, _) = exercise(Route::Refuse)?;
    assert_eq!(refused, ["update-lock", "plan-migration"]);
    Ok(())
}
