specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND");
mod overlay_support;

use overlay_support::{ADDR, ID, Overlay, SESSION};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use vibe_core::manifest::change::ClosureRecord;

fn invoke(o: &Overlay, line: &str, code: i32) -> Output {
    let out = o
        .user
        .vibe()
        .current_dir(o.root.path())
        .args(line.split_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{line}: {out:?}");
    out
}

fn text(o: &Overlay, line: &str, code: i32) -> String {
    String::from_utf8(invoke(o, line, code).stdout).unwrap()
}

fn json(o: &Overlay, line: &str, code: i32) -> Value {
    serde_json::from_str(&text(o, line, code)).unwrap()
}

fn refusal(o: &Overlay, line: &str, reason: &str) {
    let out = invoke(o, &format!("--json {line}"), 1);
    assert!(out.stdout.is_empty(), "{out:?}");
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert!(error["error"].as_str().unwrap().contains(reason), "{error}");
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Review",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}

fn native() -> Overlay {
    let payload = "<spec xmlns=\"https://vibevm.org/spec/1\"><IDLE-TIMEOUT title=\"Idle timeout\"><p>The system SHALL end a session after 15 minutes without activity.</p></IDLE-TIMEOUT></spec>";
    let o = Overlay::new("schema=1", &[("op-1.xml", payload)]);
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='retext'\ntarget='{ADDR}#IDLE-TIMEOUT'\nbase='{}'\npayload='payload/op-1.xml'\n",
        o.digest("IDLE-TIMEOUT")
    );
    fs::write(o.change_dir().join("delta.toml"), delta).unwrap();
    let path = o.change_dir().join("change.toml");
    let mut manifest: toml::Table = o.read(&path).parse().unwrap();
    manifest.remove("origins");
    fs::write(path, toml::to_string(&manifest).unwrap()).unwrap();
    o
}

fn same_plan(o: &Overlay, id: &str, preview: &str, outcome: &str, code: Option<&str>) -> Value {
    let plan = json(
        o,
        &format!("--json change apply {id} --plan-only"),
        i32::from(outcome == "refused"),
    );
    let report = json(o, &format!("change review {id} --format json"), 0);
    assert_eq!(report["protocol"], "vibe-change-review/1");
    assert_eq!(report["writable_preview"], preview);
    assert_eq!(report["aggregate_freshness"], plan["freshness"]);
    for key in ["change", "would_drop", "diagnostics"] {
        assert_eq!(report[key], plan[key], "{key}");
    }
    let row = &report["operations"][0];
    assert_eq!(row["outcome"], outcome);
    assert_eq!(row["code"].as_str(), code);
    for key in ["id", "class", "target", "freshness", "outcome", "code"] {
        assert_eq!(row[key], plan["operations"][0][key], "{key}");
    }
    report
}

// Check the preflight refusal, and prove that it never masks an earlier stale pin.
fn refusals(o: &Overlay, source: &Path, canonical: &str) {
    let noncanonical = format!("{canonical}\n");
    fs::write(source, &noncanonical).unwrap();
    same_plan(
        o,
        ID,
        "checked-refused",
        "refused",
        Some("fold-would-reformat"),
    );
    fs::write(source, noncanonical.replace("30 minutes", "20 minutes")).unwrap();
    same_plan(
        o,
        ID,
        "unchecked-refused-plan",
        "refused",
        Some("stale-base"),
    );
    fs::write(source, canonical).unwrap();
}

fn markdown_preflight() {
    let o = native();
    let path = o.session_path().with_extension("md");
    let canonical = vibe_specdoc::to_markdown(&vibe_specdoc::from_xml(SESSION).unwrap());
    fs::remove_file(o.session_path()).unwrap();
    fs::write(&path, &canonical).unwrap();
    same_plan(&o, ID, "checked-ok", "apply", None);
    refusals(&o, &path, &canonical);
    assert_eq!(
        json(&o, &format!("--json change apply {ID}"), 0)["outcome"],
        "applied"
    );
    assert!(o.read(&path).contains("after 15 minutes"));
    same_plan(&o, ID, "checked-ok", "already-applied", None);
}

fn dialect_patch() {
    let o = Overlay::new("schema=1", &[]);
    let root = o.root.path();
    let manifest = root.join("vibe.toml");
    fs::write(&manifest, o.read(&manifest) + "\n[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\n").unwrap();
    let unit = "### Requirement: Idle timeout\n\nThe system SHALL end a session after 30 minutes.\n\n#### Scenario: An idle session\n\n- **WHEN** no request arrives\n- **THEN** the session ends\n";
    for (name, body) in [
        (
            "openspec/specs/session/spec.md",
            format!("# Session\n\n## Purpose\n\nSession expiration.\n\n## Requirements\n\n{unit}"),
        ),
        (
            "openspec/changes/shorten/specs/session/spec.md",
            format!(
                "## MODIFIED Requirements\n\n{}",
                unit.replace("30 minutes", "15 minutes")
            ),
        ),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let id = "openspec:shorten";
    invoke(&o, &format!("change pin {id}"), 0);
    let before = o.snapshot();
    let report = same_plan(&o, id, "checked-ok", "apply", None);
    assert!(
        report["operations"][0]["unified_diff"]
            .as_str()
            .unwrap()
            .contains("after 15 minutes")
    );
    refusal(
        &o,
        &format!("change diff {id} --against main"),
        "unsupported-construct",
    );
    assert_eq!(o.snapshot(), before);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-COMMAND")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-REPORT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-POWERED-BY-FOLD")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-COMMAND")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CLOSED-CHANGES")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE")]
fn review_cli_alias_renders_the_same_plan_and_replay() {
    let o = native();
    let root = o.root.path();
    let source = o.session_path();
    let pin = o.digest("IDLE-TIMEOUT");
    let ws = vibe_workspace::Workspace::discover(root).unwrap();
    vibe_workspace::specmap_authority::publish(
        &ws,
        root,
        &[(".".into(), Default::default())].into(),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "original"]);
    git(root, &["branch", "local"]);
    fs::write(&source, SESSION.replace("30 minutes", "20 minutes")).unwrap();
    git(root, &["commit", "-qam", "shorten to twenty minutes"]);
    let main = git(root, &["rev-parse", "main"]);
    git(root, &["checkout", "-q", "local"]);
    let report = same_plan(&o, ID, "checked-ok", "apply", None);
    assert_eq!(report["target_ref"], "working-tree");
    assert!(report["target_oid"].is_null());
    assert_eq!(report.as_object().unwrap().len(), 14);
    assert!(report.get("verdict").is_none());
    assert!(report["coverage"].is_null());
    assert!(text(&o, "change --help", 0).contains("[aliases: diff]"));
    let covered = json(
        &o,
        "change review chg-0123456789abcdef0123456789abcdef --with-coverage --format json",
        0,
    );
    assert!(covered["coverage"].is_array());
    assert!(covered["coverage_snapshot"].is_object());
    for format in ["text", "markdown", "json"] {
        let doc = text(&o, &format!("change review {ID} --format {format}"), 0);
        assert_eq!(
            doc,
            text(&o, &format!("change diff {ID} --format {format}"), 0)
        );
        match format {
            "text" => assert_eq!(doc, text(&o, &format!("change review {ID}"), 0)),
            "json" => assert_eq!(doc, text(&o, &format!("--json change review {ID}"), 0)),
            _ => {
                assert!(doc.starts_with("# Change review"));
                assert_eq!(doc.lines().filter(|l| l.starts_with("## ")).count(), 1);
            }
        }
    }
    for line in [
        "change review",
        "change diff a b",
        "change review a --format yaml",
        "--json change review a --format text",
        "--json change diff a --format markdown",
    ] {
        assert!(
            invoke(&o, &format!("{line} --path does-not-exist"), 2)
                .stdout
                .is_empty()
        );
    }

    refusals(&o, &source, SESSION);
    assert_eq!(o.digest("IDLE-TIMEOUT"), pin);
    assert_eq!(
        json(&o, &format!("--json change apply {ID}"), 0)["outcome"],
        "applied"
    );
    assert_eq!(
        o.read(&source),
        SESSION.replacen("30 minutes", "15 minutes", 1)
    );
    same_plan(&o, ID, "checked-ok", "already-applied", None);
    assert_eq!(
        json(&o, &format!("--json change close {ID}"), 0)["outcome"],
        "closed"
    );
    let closure = ClosureRecord::parse_str(&o.read(&o.change_dir().join("closure.toml"))).unwrap();
    assert_eq!(closure.change, ID);
    assert_eq!(closure.operations[0].base.as_ref(), Some(&pin));
    assert_eq!(
        closure.operations[0].result.as_ref(),
        Some(&o.digest("IDLE-TIMEOUT"))
    );
    let before = o.snapshot(); // Includes the closed change, payload, delta, source and Git index.
    let md = text(
        &o,
        "change diff chg-0123456789abcdef0123456789abcdef --against main --format markdown",
        0,
    );
    assert_eq!(
        md,
        text(
            &o,
            &format!("change review {ID} --against main --format markdown"),
            0
        )
    );
    assert!(!md.contains("```diff"));
    let replay = json(&o, &format!("--json change review {ID} --against main"), 0);
    assert_eq!(replay["target_ref"], "main");
    assert_eq!(replay["target_oid"], main);
    let row = &replay["operations"][0];
    assert_eq!(row["base_pin"], pin);
    assert_eq!(row["code"], "stale-base");
    assert_eq!(row["freshness"], "stale");
    assert_eq!(row["outcome"], "refused");
    assert!(row["unified_diff"].is_null());
    let check = json(
        &o,
        "--json change check --against main chg-0123456789abcdef0123456789abcdef",
        1,
    );
    assert_eq!(check["changes"][0]["target_oid"], main);
    assert_eq!(check["changes"][0]["operations"][0]["freshness"], "stale");
    refusal(
        &o,
        &format!("change review {ID} --against no-such-ref"),
        "replay target no-such-ref not found in this repository",
    );
    refusal(&o, "change review mystery --against main", "mystery");
    refusal(&o, &format!("change review {ID}"), ID);
    assert_eq!(before, o.snapshot());
    markdown_preflight();
    dialect_patch();
}
