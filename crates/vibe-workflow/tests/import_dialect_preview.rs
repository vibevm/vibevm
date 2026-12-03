specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use progress_core::{evidence::NoEvidence, parse::parse_document, terminal::counts_for_doc};
use serde_json::{Value, json};
use specmark::spec;
use std::{fs, path::Path, process::Command};
use vibe_workflow::{diagnose::diagnose, state::sha256, tracks::import_dialect::preview_dialect};
use vibe_workflow::{frontier::area::SourceSnapshot, state::session_id};
const SESSION: &str = include_str!(
    "../../vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/specs/session/spec.md"
);
const SHORTEN: &str = include_str!(
    "../../vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/changes/ten-minutes/specs/session/spec.md"
);
const SPEC: &str = "# Feature Specification: Export\n## Requirements\n### Functional Requirements\n- **FR-001**: System MUST export a report as CSV.\n";
const PRINCIPLES: &str = "# Constitution\n## Core Principles\n### I. Review protocol\nDevelopers MUST review changes.\n### II. Decision: CSV\nDevelopers MUST choose CSV.\n";
const DOC: &str = "spec://org.acme/export/common/Export";
const SESSION_PATH: &str = "openspec/specs/session/spec.md";
const ARCHIVE: &str =
    "openspec/changes/archive/2026-11-30-shorten-idle-timeout/specs/session/spec.md";
const FEATURE: &str = "kit/specs/003-export/spec.md";
const CONSTITUTION: &str = "kit/.specify/memory/constitution.md";
fn put(root: &Path, path: &str, data: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn snapshot(root: &Path) -> SourceSnapshot {
    let p = vibe_safefs::Project::open(root).unwrap();
    SourceSnapshot::capture(&p, &session_id("fixture").unwrap(), None).unwrap()
}
fn observe(root: &Path, domain: &str) -> Value {
    let (dialect, edition) =
        [("openspec", "2.2"), ("speckit", "1.4")][usize::from(domain == "kit")];
    let before = snapshot(root);
    let r = preview_dialect(root, domain.as_ref(), dialect, edition).unwrap();
    assert_eq!(before, snapshot(root));
    json!(r)
}
fn row<'a>(preview: &'a Value, path: &str, id: &str) -> &'a Value {
    let rows = preview["candidates"].as_array().unwrap();
    rows.iter()
        .find(|r| r["source_path"] == path && r["source_id"] == id)
        .unwrap()
}
fn assert_fields(row: &Value, expected: Value) {
    for (k, v) in expected.as_object().unwrap() {
        assert_eq!(&row[k], v, "{k}");
    }
}
macro_rules! fields { ($row:expr, $($json:tt)+) => {assert_fields($row,json!($($json)+))}; }
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(["-c", "user.name=T", "-c", "user.email=t@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
fn dialect_preview_preserves_bytes_and_history() {
    let [a, b] = [(); 2].map(|_| tempfile::tempdir().unwrap());
    let root = a.path();
    git(root, &["init", "-q"]);
    git(b.path(), &["init", "-q"]);
    let native = r#"<spec xmlns="https://vibevm.org/spec/1"><title>Export</title></spec>"#;
    let files = [
        (SESSION_PATH, SESSION),
        (ARCHIVE, SHORTEN),
        (FEATURE, SPEC),
        (CONSTITUTION, PRINCIPLES),
        ("kit/specs/003-export/tasks.md", "- [x] T001 Write export\n"),
        ("vibevm/vibespecs/common/Export.xml", native),
    ];
    files.iter().for_each(|(p, s)| put(root, p, s));
    files.iter().rev().for_each(|(p, s)| put(b.path(), p, s));
    let open = observe(root, "openspec");
    assert_eq!(open, observe(b.path(), "openspec"));
    let live = row(&open, SESSION_PATH, "Idle_timeout");
    let body = &SESSION[SESSION.find("### Requirement:").unwrap()..];
    fields!(live,{"locator":format!("{SESSION_PATH}:L9-L21"),"body":body,"status":"spec/done","requires":"implementation,verification"});
    let archived = row(&open, ARCHIVE, "Idle_timeout");
    fields!(archived,{"locator":format!("{ARCHIVE}:L3-L15"),"mapping":"historical","origin_space":"closed"});
    let kit = observe(root, "kit");
    assert_eq!(kit, observe(b.path(), "kit"));
    let fr = row(&kit, FEATURE, "FR-001");
    fields!(fr,{"locator":format!("{FEATURE}:L4-L4"),"body":SPEC.lines().last().unwrap().to_string()+"\n","status":"spec/done","requires":"implementation,verification","target":null,"reflexion":"unknown"});
    assert_eq!(kit["changes"][0]["work_items"][0]["checked"], true);
    let protocol = row(&kit, CONSTITUTION, "Review_protocol");
    let rows = kit["candidates"].as_array().unwrap();
    let decision = rows.iter().find(|r| r["requires"] == "decision").unwrap();
    for (r, lines, kind) in [
        (protocol, "L3-L4", "specification"),
        (decision, "L5-L6", "decision"),
    ] {
        fields!(r,{"status":"spec/done","requires":kind,"audience":"dev","action":null,"actionstage":null,"ref":null,"locator":format!("{CONSTITUTION}:{lines}")});
        let text = format!("# T {{#t}}\n\n@fact:A norm @requires:{kind} @spec/done\n");
        let doc = parse_document("a.md", &text);
        assert_eq!(counts_for_doc(&doc, &NoEvidence).terminal, 1);
    }
    let diag = diagnose(root).unwrap().domains;
    let diagnosed = diag.iter().find(|d| d.level == "L4b").unwrap();
    assert_eq!(json!(diagnosed.import_preview), kit);
    let map = |r: &Value, id: &str| json!({"source_path":r["source_path"],"locator":r["locator"],"source_id":r["source_id"],"origin_space":r["origin_space"],"target":format!("{DOC}#{id}"),"input":"export","expected_output":"csv"});
    let publish = |maps: Value, witnesses: Value| {
        let data = json!({"schema":1,"document":DOC,"mappings":maps,"witnesses":witnesses});
        put(root, "kit/observations/import.json", &data.to_string());
    };
    publish(json!([map(fr, "A"), map(protocol, "A")]), json!([]));
    let collision = observe(root, "kit");
    for (p, id) in [(FEATURE, "FR-001"), (CONSTITUTION, "Review_protocol")] {
        assert_eq!(row(&collision, p, id)["mapping"], "unresolved");
    }
    let tree = git(root, &["write-tree"]);
    let head = git(root, &["commit-tree", &tree, "-m", "fixture"]);
    git(root, &["update-ref", "HEAD", &head]);
    let maps = json!([map(fr, "A"), map(protocol, "B"), map(decision, "C")]);
    let witness = |id: &str, bytes: &str| json!({"target":format!("{DOC}#{id}"),"input":"export","subject_revision":head,"exit_code":0,"stdout_path":format!("runs/{id}"),"stdout_sha256":sha256(bytes.as_bytes())});
    let raw = "csv \n";
    put(root, "runs/A", "csv\n");
    put(root, "runs/B", raw);
    let runs = [
        witness("A", "csv\n"),
        witness("B", raw),
        witness("C", "csv\n"),
    ];
    publish(maps, json!(runs));
    let known = observe(root, "kit");
    let yes = row(&known, FEATURE, "FR-001");
    fields!(yes,{"mapping":"proposed","reflexion":"CONVERGENCE"});
    assert_eq!(yes["evidence_for"][0]["witness"]["stdout_path"], "runs/A");
    let no = row(&known, CONSTITUTION, "Review_protocol");
    fields!(no,{"reflexion":"DIVERGENCE","expected_output":"csv"});
    assert_eq!(no["evidence_against"][0]["stdout"], raw);
    let id = decision["source_id"].as_str().unwrap();
    assert_eq!(row(&known, CONSTITUTION, id)["reflexion"], "unknown");
    put(root, "runs/A", "altered\n");
    let changed = observe(root, "kit");
    assert_eq!(row(&changed, FEATURE, "FR-001")["reflexion"], "unknown");
    assert_ne!(changed["preview_sha256"], known["preview_sha256"]);
}
