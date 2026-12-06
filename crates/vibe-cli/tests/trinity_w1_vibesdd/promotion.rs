//! Execute the projected cards against disposable consumers and a scratch owner key.
use super::{Consumer, SLOT, examples, fixture_git, project_files};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use vibe_workflow::{
    decision::EffectManifest,
    model::{ApprovalProvenance, ControlLevel, GateClass},
    state::sha256,
};

const DOC: &str = "spec://org.example/consumer/dispatch";
const TARGET: &str = "spec://org.example/consumer/dispatch#Retry";
const LIVE: &str = "openspec/specs/dispatch/spec.md";
const HISTORY: &str = "openspec/changes/archive/2025-01-01-delivery/specs/dispatch/spec.md";
const SOURCE: &str = "# Dispatch\n\n## Requirements\n\n### Requirement: Retry\n\nThe dispatcher SHALL issue one receipt per retry.\n\n#### Scenario: Duplicate key\n\n- **WHEN** a key repeats\n- **THEN** return the first receipt\n";
const MAP: &str = "openspec/observations/import.json";
const DEST: &str = "vibevm/vibespecs/dispatch.xml";
const REQUEST: &str = "requests/selected.json";
const MANUAL: &str = "delivery/manual.md";
const SCRIPT: &str = "delivery/retry.py";
const STDOUT: &str = "delivery/observations/stdout.txt";

fn put(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, bytes).unwrap();
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn cli(c: &Consumer, args: &[&str], code: i32) -> Value {
    let result = c
        .command()
        .env("HOME", c.user.settings.parent().unwrap())
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .args(args)
        .assert()
        .code(code);
    serde_json::from_slice(&result.get_output().stdout).unwrap()
}
fn owner(c: &Consumer) -> Ed25519KeyPair {
    let key = Ed25519KeyPair::from_seed_unchecked(&[74; 32]).unwrap();
    let home = c.user.settings.parent().unwrap();
    let path = ".vibe/trust/workflow-signers.toml";
    put(
        home,
        path,
        format!(
            "schema=1\n[[signers]]\nid='fixture'\npublic_key_hex='{}'\n",
            hex(key.public_key().as_ref())
        ),
    );
    for (p, mode) in [
        ("", 0o700),
        (".vibe", 0o700),
        (".vibe/trust", 0o700),
        (path, 0o600),
    ] {
        fs::set_permissions(home.join(p), fs::Permissions::from_mode(mode)).unwrap();
    }
    key
}
fn consumer(enrolled: bool) -> Consumer {
    let c = Consumer::new();
    if enrolled {
        c.command()
            .env("HOME", c.user.settings.parent().unwrap())
            .args([
                "--offline",
                "init",
                ".",
                "--group",
                "org.example",
                "--name",
                "consumer",
                "--from-flow",
                "org.vibevm.sdd/vibesdd@=1.0.15",
                "--registry",
            ])
            .arg(&c.registry)
            .assert()
            .success();
        cli(
            &c,
            &[
                "--json",
                "spec",
                "new",
                "dispatch.xml",
                "--title",
                "Dispatch",
            ],
            0,
        );
        c.project_skills();
    }
    put(c.root(), LIVE, SOURCE);
    put(
        c.root(),
        HISTORY,
        SOURCE
            .replace("## Requirements", "## ADDED Requirements")
            .replace("one receipt", "two receipts"),
    );
    put(c.root(), MANUAL, "retry: one\n");
    put(
        c.root(),
        SCRIPT,
        "import sys\nif sys.argv[1] == 'retry':\n    print('two')\n",
    );
    c
}
fn card(c: &Consumer, track: &str) -> String {
    fs::read_to_string(c.root().join(format!(
        ".claude/skills/vibe-workflow-driver/references/{track}.md"
    )))
    .unwrap()
}
fn preview(c: &Consumer, guide: &str) -> Value {
    let cmd = guide.split('`').nth(1).unwrap();
    assert_eq!(cmd, "vibe workflow diagnose");
    let state = || {
        (
            project_files(c.root()),
            project_files(c.user.settings.parent().unwrap()),
        )
    };
    let before = state();
    let args: Vec<_> = ["--json"]
        .into_iter()
        .chain(cmd.split_whitespace().skip(1))
        .collect();
    let report = cli(c, &args, 0);
    assert_eq!(
        state(),
        before,
        "diagnose wrote to the consumer or its user home"
    );
    report
}
fn domain<'a>(report: &'a Value, key: &str, name: &str) -> &'a Value {
    report["domains"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d.get(key))
        .find(|p| p["domain"] == name || p["cohort"] == name)
        .unwrap_or_else(|| panic!("missing {key} for {name}: {report}"))
}
fn live(preview: &Value) -> &Value {
    preview["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["source_path"] == LIVE && r["source_id"] == "Retry")
        .unwrap()
}
fn prepare(c: &Consumer, guide: &str, enrolled: bool) -> String {
    prepare_with_dest(c, guide, enrolled, DEST)
}
fn prepare_with_dest(c: &Consumer, guide: &str, enrolled: bool, dest: &str) -> String {
    let d = preview(c, guide);
    let row = live(domain(&d, "import_preview", "openspec"));
    let mapping = json!({"source_path":LIVE,"source_id":row["source_id"],"locator":row["locator"],"origin_space":row["origin_space"],"target":TARGET,"input":"retry","expected_output":"one"});
    put(
        c.root(),
        MAP,
        json!({"schema":1,"document":DOC,"mappings":[mapping],"witnesses":[]}).to_string(),
    );
    fixture_git(c, &["init", "-q"]);
    fixture_git(c, &["add", "--", LIVE, HISTORY, MAP, MANUAL, SCRIPT]);
    if enrolled {
        fixture_git(
            c,
            &[
                "add",
                "-f",
                "--",
                "vibe.toml",
                "vibe.lock",
                dest,
                "vibevm/vibespecs/principles.xml",
            ],
        );
    }
    fixture_git(c, &["commit", "-qm", "Record dispatch sources"]);
    let oid = fixture_git(c, &["rev-parse", "HEAD"]);
    let output = std::process::Command::new("python3")
        .current_dir(c.root())
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args(["-I", "-B", SCRIPT, "retry"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"two\n");
    put(c.root(), STDOUT, &output.stdout);
    put(c.root(),"delivery/observations/run.json",json!({"schema":1,"subject_revision":oid,"implementation_path":SCRIPT,"input":"retry","exit_code":0,"stdout_path":STDOUT,"stdout_sha256":sha256(&output.stdout),"document_sha256":sha256(&fs::read(c.root().join(MANUAL)).unwrap())}).to_string());
    put(c.root(),"delivery/observations/input.json",json!({"schema":1,"rows":[{"subject_revision":oid,"source_locator":"delivery/manual.md:L1","input":"retry","claim":"Receipt count for retry","documented_output":"one","observed_output":"two","suspected_bug":"duplicate receipt","evidence_refs":[STDOUT]}]}).to_string());
    oid
}
fn sign(c: &Consumer, key: &Ed25519KeyPair, track: &str, d: &Value, oid: &str) {
    let (p, name, locator, origin, answer) = if track == "import" {
        let p = domain(d, "import_preview", "openspec");
        let row = live(p);
        assert_eq!(row["mapping"], "proposed");
        assert_eq!(row["target"], TARGET);
        assert_eq!(row["source_sha256"], sha256(SOURCE.as_bytes()));
        assert!(
            p["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["source_path"] == HISTORY && r["mapping"] == "historical")
        );
        (p, "openspec", &row["locator"], &row["origin_space"], TARGET)
    } else {
        let p = domain(d, "adopt_preview", "delivery");
        let r = &p["claims"][0];
        assert_eq!(p["outcome"], "no norm yet");
        assert_eq!(r["reflexion"], "DIVERGENCE");
        assert_eq!(r["document_witness"]["line"], "retry: one");
        assert_eq!(r["observed_behavior"], "two");
        assert_eq!(r["run_witness"]["stdout_path"], STDOUT);
        (
            p,
            "delivery",
            &r["source_locator"],
            &r["origin_space"],
            "one",
        )
    };
    assert_eq!(p["subject_revision"], oid);
    let rationale = "One retry must not issue a second receipt.";
    let digest = &p["preview_sha256"];
    let frame = json!([
        "vibe-workflow-selection-v1",
        d["project_binding"],
        track,
        name,
        TARGET,
        locator,
        origin,
        digest,
        oid,
        answer,
        rationale
    ]);
    let signature = key.sign(&serde_json::to_vec(&frame).unwrap());
    put(c.root(),REQUEST,json!({"schema":1,"action":"promote","domain":name,"target":TARGET,"selection":{"locator":locator,"origin_space":origin,"preview_sha256":digest,"subject_revision":oid,"answer":answer,"rationale":rationale,"signer_id":"fixture","signature_hex":hex(signature.as_ref())}}).to_string());
}
fn start(c: &Consumer, guide: &str, track: &str, creation: &str, code: i32) -> Value {
    let line = examples(guide)
        .into_iter()
        .find(|s| s.starts_with("vibe --json workflow start"))
        .unwrap();
    assert_eq!(
        line,
        format!(
            "vibe --json workflow start --track {track} --storage private --creation-key KEY --request FILE"
        )
    );
    let args: Vec<_> = line
        .split_whitespace()
        .skip(1)
        .map(|a| match a {
            "KEY" => creation,
            "FILE" => REQUEST,
            _ => a,
        })
        .collect();
    let result = cli(c, &args, code);
    if code == 0 {
        let session = result["session_id"].as_str().unwrap();
        let generation = result["generation"].as_u64().unwrap();
        let path = c.root().join(format!(
            ".vibe/workflows/{session}/generations/{generation}/workflow.toml"
        ));
        let workflow = super::table(path);
        assert_eq!(workflow["track"].as_str(), Some(track));
        assert_eq!(workflow["session_id"].as_str(), Some(session));
    }
    result
}
fn ack(c: &Consumer, step: &Value, evidence: Value, code: i32) -> Value {
    put(&c.user.settings, "ack.json", evidence.to_string());
    cli(
        c,
        &[
            "--json",
            "workflow",
            "next",
            "--session",
            step["session_id"].as_str().unwrap(),
            "--ack",
            step["step_id"].as_str().unwrap(),
            "--issued-generation",
            &step["generation"].to_string(),
            "--evidence",
            c.user.settings.join("ack.json").to_str().unwrap(),
        ],
        code,
    )
}
fn issued(c: &Consumer, command: &str) -> Value {
    let args: Vec<String> = serde_json::from_str(command).unwrap();
    assert_eq!(args[0], "vibe");
    cli(
        c,
        &["--json"]
            .into_iter()
            .chain(args[1..].iter().map(String::as_str))
            .collect::<Vec<_>>(),
        0,
    )
}
fn accept_effect(c: &Consumer, key: &Ed25519KeyPair, gate: &Value, oid: &str) -> Value {
    accept_effect_for(c, key, gate, oid, DEST)
}
fn accept_effect_for(
    c: &Consumer,
    key: &Ed25519KeyPair,
    gate: &Value,
    oid: &str,
    dest: &str,
) -> Value {
    assert_eq!(gate["outcome"], "awaiting-owner");
    let manifest = format!(
        ".vibe/workflows/{}/generations/{}/effects/{}/effect_manifest.json",
        gate["session_id"].as_str().unwrap(),
        gate["generation"],
        gate["effect_manifest_sha256"].as_str().unwrap()
    );
    let effect: EffectManifest =
        serde_json::from_slice(&fs::read(c.root().join(manifest)).unwrap()).unwrap();
    assert_eq!(
        effect.selection,
        Some(sha256(&fs::read(c.root().join(REQUEST)).unwrap()))
    );
    assert_eq!(effect.candidate_sha256, [sha256(SOURCE.as_bytes())]);
    assert_eq!(effect.base_revision, oid);
    assert_eq!(effect.fold.len(), 1);
    assert_eq!(effect.fold[0].path, dest);
    let digest = effect.digest().unwrap();
    assert_eq!(gate["effect_manifest_sha256"], digest);
    let frame = vibe_workflow::trust::decision_bytes(
        &effect,
        oid,
        ControlLevel::YoloArchGuard,
        GateClass::Architectural,
        ApprovalProvenance::HumanConfirmed,
    )
    .unwrap();
    put(
        &c.user.settings,
        "proof.json",
        json!({"signer_id":"fixture","signature_hex":hex(key.sign(&frame).as_ref())}).to_string(),
    );
    cli(
        c,
        &[
            "--json",
            "workflow",
            "decide",
            "--session",
            gate["session_id"].as_str().unwrap(),
            "--step",
            gate["step_id"].as_str().unwrap(),
            "--issued-generation",
            &gate["generation"].to_string(),
            "--actor",
            "human",
            "--confirm-digest",
            &digest,
            "--proof",
            c.user.settings.join("proof.json").to_str().unwrap(),
        ],
        0,
    )
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
fn w1_selected_promotion_import() {
    let c = consumer(true);
    let guide = card(&c, "import");
    let key = owner(&c);
    let oid = prepare(&c, &guide, true);
    let keep = || {
        [
            LIVE,
            HISTORY,
            MAP,
            "vibe.toml",
            "vibe.lock",
            "vibevm/vibespecs/principles.xml",
            &format!("{SLOT}/bootstrap/principles.xml"),
            DEST,
        ]
        .map(|p| fs::read(c.root().join(p)).unwrap())
    };
    let before = keep();
    let report = preview(&c, &guide);
    sign(&c, &key, "import", &report, &oid);
    let step = start(&c, &guide, "import", "retry", 0);
    let made = issued(&c, step["prompt"]["body"].as_str().unwrap());
    let id = made["change_id"].as_str().unwrap();
    let stage = ack(&c, &step, json!({"change_id":id}), 0);
    let mut lines = stage["prompt"]["body"]
        .as_str()
        .unwrap()
        .splitn(3, '\n')
        .skip(1);
    issued(&c, lines.next().unwrap());
    put(
        c.root(),
        &format!("vibevm/vibespecs/changes/{id}/payload/op-import.xml"),
        lines.next().unwrap(),
    );
    let observed = json!({"observe":true});
    let gate = ack(&c, &stage, observed.clone(), 0);
    let plan = accept_effect(&c, &key, &gate, &oid);
    assert_eq!(plan["step_id"], "plan-import");
    for verb in ["review", "check"] {
        cli(&c, &["--json", "change", verb, id, "--against", &oid], 0);
    }
    cli(&c, &["--json", "change", "apply", id, "--plan-only"], 0);
    assert_eq!(keep(), before);
    let apply = ack(&c, &plan, observed, 0);
    assert_eq!(apply["step_id"], "apply-import");
    let retained = fs::read(c.root().join(REQUEST)).unwrap();
    put(
        c.root(),
        LIVE,
        SOURCE.replace("one receipt", "three receipts"),
    );
    assert_eq!(
        start(&c, &guide, "import", "fresh-key", 1)["code"],
        "WF-MISSING-SELECTION"
    );
    c.command()
        .env("HOME", c.user.settings.parent().unwrap())
        .args(["change", "apply", id])
        .assert()
        .code(1);
    assert_eq!(keep()[1..], before[1..]);
    assert_eq!(fs::read(c.root().join(REQUEST)).unwrap(), retained);
    let fresh = preview(&c, &guide);
    assert_ne!(
        domain(&report, "import_preview", "openspec")["preview_sha256"],
        domain(&fresh, "import_preview", "openspec")["preview_sha256"]
    );
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-ADOPT")]
fn w1_selected_promotion_adopt_and_refusals() {
    let c = consumer(true);
    let adopt = card(&c, "adopt");
    let import = card(&c, "import");
    let key = owner(&c);
    let oid = prepare(&c, &adopt, true);
    let d = preview(&c, &adopt);
    for (track, guide) in [("adopt", &adopt), ("import", &import)] {
        assert_eq!(
            start(&c, guide, track, "no-request", 1)["code"],
            "WF-MISSING-SELECTION"
        );
        assert!(!c.root().join(".vibe/workflows").exists());
    }
    sign(&c, &key, "adopt", &d, &oid);
    start(&c, &adopt, "adopt", "selected", 0);
    let mixed = consumer(false);
    let key = owner(&mixed);
    let oid = prepare(&mixed, &import, false);
    for (track, guide) in [("import", &import), ("adopt", &adopt)] {
        let d = preview(&mixed, guide);
        assert_eq!(
            start(&mixed, guide, track, "empty", 1)["code"],
            "WF-MISSING-SELECTION"
        );
        sign(&mixed, &key, track, &d, &oid);
        let before = project_files(mixed.root());
        assert_eq!(
            start(&mixed, guide, track, "selected", 1)["code"],
            "WF-PREREQUISITE-MISSING"
        );
        assert_eq!(project_files(mixed.root()), before);
        assert!(!mixed.root().join(".vibe/workflows").exists());
        assert!(!mixed.root().join("vibe.toml").exists());
        fs::remove_file(mixed.root().join(REQUEST)).unwrap();
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#FOLD-MARKDOWN-BASELINES"
)]
fn w1_selected_promotion_import_markdown_baseline() {
    let c = Consumer::new();
    c.command()
        .env("HOME", c.user.settings.parent().unwrap())
        .args([
            "--offline",
            "init",
            ".",
            "--group",
            "org.example",
            "--name",
            "consumer",
            "--from-flow",
            "org.vibevm.sdd/vibesdd@=1.0.15",
            "--registry",
        ])
        .arg(&c.registry)
        .assert()
        .success();
    let manifest_path = c.root().join("vibe.toml");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    let updated = manifest.replace(
        "process = \"vibesdd\"",
        "process = \"vibesdd\"\nspec_format = \"markdown\"",
    );
    assert_ne!(updated, manifest);
    fs::write(&manifest_path, updated).unwrap();
    c.command()
        .env("HOME", c.user.settings.parent().unwrap())
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&c.registry)
        .assert()
        .success();
    cli(
        &c,
        &[
            "--json",
            "spec",
            "new",
            "dispatch.md",
            "--title",
            "Dispatch",
        ],
        0,
    );
    c.project_skills();
    put(c.root(), LIVE, SOURCE);
    put(
        c.root(),
        HISTORY,
        SOURCE
            .replace("## Requirements", "## ADDED Requirements")
            .replace("one receipt", "two receipts"),
    );
    put(c.root(), MANUAL, "retry: one\n");
    put(
        c.root(),
        SCRIPT,
        "import sys\nif sys.argv[1] == 'retry':\n    print('two')\n",
    );

    // Verify canonical Markdown example ships alongside XML example with identical unit digest.
    let sample_md =
        fs::read_to_string(c.root().join(format!("{SLOT}/examples/sample.md"))).unwrap();
    let sample_xml =
        fs::read_to_string(c.root().join(format!("{SLOT}/examples/sample.xml"))).unwrap();
    let md_doc = vibe_specdoc::from_markdown(&sample_md).expect("canonical sample.md");
    let xml_doc = vibe_specdoc::from_xml(&sample_xml).expect("canonical sample.xml");
    assert_eq!(vibe_specdoc::to_markdown(&md_doc), sample_md);
    assert_eq!(
        vibe_specdoc::unit_digest(&md_doc.sections[0]),
        vibe_specdoc::unit_digest(&xml_doc.sections[0])
    );

    let guide = card(&c, "import");
    let key = owner(&c);
    let oid = prepare_with_dest(&c, &guide, true, "vibevm/vibespecs/dispatch.md");
    let report = preview(&c, &guide);
    let actions = domain(&report, "import_preview", "openspec")["setup_actions"]
        .as_array()
        .unwrap();
    assert!(
        actions.iter().any(|v| v
            .as_str()
            .is_some_and(|s| s.contains("vibe spec new domain.md"))),
        "markdown project should recommend domain.md: {actions:?}"
    );

    sign(&c, &key, "import", &report, &oid);
    let step = start(&c, &guide, "import", "md-retry", 0);
    let made = issued(&c, step["prompt"]["body"].as_str().unwrap());
    let id = made["change_id"].as_str().unwrap();
    let stage = ack(&c, &step, json!({"change_id": id}), 0);
    let mut lines = stage["prompt"]["body"]
        .as_str()
        .unwrap()
        .splitn(3, '\n')
        .skip(1);
    issued(&c, lines.next().unwrap());
    put(
        c.root(),
        &format!("vibevm/vibespecs/changes/{id}/payload/op-import.xml"),
        lines.next().unwrap(),
    );
    let observed = json!({"observe": true});
    let gate = ack(&c, &stage, observed.clone(), 0);
    let plan = accept_effect_for(&c, &key, &gate, &oid, "vibevm/vibespecs/dispatch.md");
    assert_eq!(plan["step_id"], "plan-import");
    for verb in ["review", "check"] {
        cli(&c, &["--json", "change", verb, id, "--against", &oid], 0);
    }
    cli(&c, &["--json", "change", "apply", id, "--plan-only"], 0);
    let apply = ack(&c, &plan, observed.clone(), 0);
    assert_eq!(apply["step_id"], "apply-import");
    cli(&c, &["--json", "change", "apply", id], 0);
    let close = ack(&c, &apply, observed.clone(), 0);
    assert_eq!(close["step_id"], "close-import");
    cli(&c, &["--json", "change", "close", id], 0);
    let done = ack(&c, &close, observed, 0);
    assert_eq!(done["outcome"], "completed");

    // Verify folded Markdown baseline is canonical specdoc/5 Markdown and passes spec fmt --check.
    let dest_md = fs::read_to_string(c.root().join("vibevm/vibespecs/dispatch.md")).unwrap();
    assert!(dest_md.contains("# Dispatch {#root}"));
    assert!(dest_md.contains("## Retry {#Retry"));
    assert!(dest_md.contains("The dispatcher SHALL issue one receipt per retry."));
    cli(&c, &["--json", "spec", "fmt", "--check", "dispatch.md"], 0);

    // Fail-closed ambiguity check: spec new refuses a colliding dispatch.xml twin,
    // and a manually placed dispatch.xml twin alongside dispatch.md refuses promotion start.
    cli(
        &c,
        &[
            "--json",
            "spec",
            "new",
            "dispatch.xml",
            "--title",
            "Dispatch",
        ],
        1,
    );
    put(
        c.root(),
        DEST,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Dispatch</title>\n</spec>\n",
    );
    assert_eq!(
        start(&c, &guide, "import", "ambiguous-pair", 1)["code"],
        "WF-PREREQUISITE-MISSING"
    );
}
