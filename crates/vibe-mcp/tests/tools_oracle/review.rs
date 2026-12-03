specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MCP");

use super::{McpTool, ServerContext, ToolError, Value, dispatch_one, json};
use std::{fs, path::Path, process::Command};
use vibe_mcp::tools::ChangeReviewMcpTool;
use vibe_requirements::{
    change::{
        evaluation::evaluate,
        review::{render_markdown, review_change},
    },
    coverage::coverage_for_evaluation,
};
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::Workspace;

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const DOC: &str = "spec://org.fixture/alpha/common/SESSION";
const NS: &str = "https://vibevm.org/spec/1";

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
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

// A proposed requirement isn't in the map yet. A second operation refuses;
// that refusal belongs in a successful report, not a tool-level error.
fn fixture(root: &Path) -> String {
    let specs = root.join(vibe_core::layout::current_specs_root());
    let change = specs.join("changes").join(ID);
    fs::create_dir_all(change.join("payload")).unwrap();
    fs::create_dir_all(specs.join("common")).unwrap();
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::write(
        specs.join("common/SESSION.xml"),
        format!("<spec xmlns='{NS}'><SESSION title='Session'/></spec>"),
    )
    .unwrap();
    fs::write(
        change.join("change.toml"),
        include_str!("../../../../formats/corpora/change-manifest/e1/valid/representative.toml"),
    )
    .unwrap();
    fs::write(
        change.join("intent.md"),
        "# Intent\n@fact:INTENT Add a requirement.\n",
    )
    .unwrap();
    fs::write(
        change.join("acceptance.md"),
        "# Acceptance\n@fact:ACCEPT Review it.\n",
    )
    .unwrap();
    fs::write(change.join("delta.toml"), format!("schema=1\n[[operation]]\nid='op-1'\nclass='add'\ntarget='{DOC}#NEW'\nparent='{DOC}'\nbase='absent'\npayload='payload/new.xml'\n[[operation]]\nid='op-2'\nclass='move'\ntarget='{DOC}#MISSING'\nparent='{DOC}'\n")).unwrap();
    fs::write(
        change.join("payload/new.xml"),
        format!(
            "<spec xmlns='{NS}'><NEW title='New' kind='req' key='New'><p>New.</p></NEW></spec>"
        ),
    )
    .unwrap();
    let ws = Workspace::discover(root).unwrap();
    vibe_workspace::specmap_authority::publish(
        &ws,
        root,
        &[(".".into(), Default::default())].into(),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "baseline"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "snapshot"]);
    git(root, &["rev-parse", "HEAD"])
}

fn call(root: &Path, args: Value) -> Value {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"change_review","arguments":args}});
    let wire = dispatch_one(ServerContext::new(root), &request.to_string()).unwrap();
    serde_json::from_str::<Value>(&wire).unwrap()["result"].clone()
}

fn assert_markdown(result: Value, markdown: String) {
    assert_eq!(result["isError"], false, "{result}");
    assert!(result.get("structuredContent").is_none());
    assert_eq!(result["content"], json!([{"type":"text", "text":markdown}]));
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MCP")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-IS-NOT-A-VERDICT")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-IS-NOT-A-VERDICT")]
fn change_review_mcp_json_and_text_only_markdown_share_one_report() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    let ctx = ServerContext::new(&root);
    for args in [
        json!(null),
        json!([]),
        json!({}),
        json!({"id":false}),
        json!({"id":null}),
        json!({"id":""}),
        json!({"id":":change"}),
        json!({"id":"native:"}),
        json!({"id":"m:m:id"}),
        json!({"id":"a/b"}),
        json!({"id":"Open_Spec:change"}),
        json!({"id":"common:change"}),
        json!({"id":ID,"path":"elsewhere"}),
        json!({"id":ID,"evidence":"runs.json"}),
        json!({"id":ID,"against":null}),
        json!({"id":ID,"against":3}),
        json!({"id":ID,"against":""}),
        json!({"id":ID,"with_coverage":null}),
        json!({"id":ID,"with_coverage":"false"}),
        json!({"id":ID,"format":null}),
        json!({"id":"chg-0123456789abcdef0123456789abcdef","format":"text"}),
    ] {
        let result = ChangeReviewMcpTool.run(&args, &ctx);
        assert!(
            matches!(result, Err(ToolError::InvalidArguments(_))),
            "{args}: {result:?}"
        );
    }
    let oid = fixture(&root);
    let selected = Workspace::discover_selected(&root).unwrap();
    let today = chrono::Utc::now().date_naive().to_string();
    let direct = |reference, coverage| {
        review_change(
            &selected,
            ID,
            reference,
            coverage,
            &today,
            &HostTraceCoverage,
        )
        .unwrap()
    };
    let report = direct(None, true);
    let result = call(
        &root,
        json!({"id":"native:chg-0123456789abcdef0123456789abcdef","format":"json","with_coverage":true}),
    );
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(
        result["structuredContent"],
        serde_json::to_value(&report).unwrap()
    );
    let operations = result["structuredContent"]["operations"]
        .as_array()
        .unwrap();
    assert!(
        operations.iter().any(|op| op["outcome"] == "refused"),
        "{operations:?}"
    );
    assert_markdown(
        call(
            &root,
            json!({"id":ID,"format":"markdown","with_coverage":true}),
        ),
        render_markdown(&report),
    );

    let held = evaluate(&selected, ID, None, &today).unwrap();
    let coverage = coverage_for_evaluation(
        &root,
        ID,
        &held.evaluation.affected_addresses,
        &held.evaluation.new_addresses,
        &held.target,
        &held.witness,
        &HostTraceCoverage,
    )
    .unwrap();
    assert_eq!(report.coverage.as_ref().unwrap(), &coverage.rows);
    assert_eq!(
        result["structuredContent"]["coverage_snapshot"],
        serde_json::to_value(coverage.snapshot).unwrap()
    );
    let new = coverage
        .rows
        .iter()
        .find(|r| r.address == format!("{DOC}#NEW"))
        .unwrap();
    assert_eq!(new.coverage_state, "target-missing-from-map");
    assert!(new.observations.is_empty());

    let plain = direct(None, false);
    assert_eq!(
        call(&root, json!({"id":ID}))["structuredContent"],
        serde_json::to_value(&plain).unwrap()
    );
    assert_markdown(
        call(
            &root,
            json!({"id":"chg-0123456789abcdef0123456789abcdef","format":"markdown"}),
        ),
        render_markdown(&plain),
    );
    let replay = call(
        &root,
        json!({"id":ID,"against":"baseline","with_coverage":true}),
    );
    assert_eq!(replay["isError"], false, "{replay}");
    let replay = &replay["structuredContent"];
    assert_eq!(
        *replay,
        serde_json::to_value(direct(Some("baseline"), true)).unwrap()
    );
    assert_eq!(replay["target_ref"], "baseline");
    assert_eq!(replay["target_oid"], oid);
    for args in [
        json!({"id":"not-found"}),
        json!({"id":ID,"against":"missing"}),
    ] {
        let refused = call(&root, args);
        assert_eq!(refused["isError"], true);
        assert!(refused.get("structuredContent").is_none());
    }
}
