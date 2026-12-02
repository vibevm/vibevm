//! Native publication, preflight refusals and post-write restoration.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE");

use super::documents_cases::{ADDR, SESSION, load, project};
use super::freshness_cases::REPLACE_15;
use super::*;
use std::fs;
use tempfile::TempDir;
use vibe_workspace::Workspace;

const REPLACE: &str = "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n";
const FILE: &str = "vibevm/vibespecs/common/SESSION.xml";
fn session(root: &TempDir) -> String {
    fs::read_to_string(root.path().join(FILE)).unwrap()
}
fn fixture(text: &str) -> TempDir {
    project(REPLACE, &[("op-1.xml", REPLACE_15)], text)
}
fn apply(root: &TempDir, edit: impl FnOnce(&mut FoldEvaluation)) -> FoldResult {
    let (model, docs) = load(root);
    let mut evaluation = plan_fold(&model, &docs, true);
    edit(&mut evaluation);
    let selected = Workspace::discover_selected(root.path()).unwrap();
    apply_fold(&selected, &model, &docs, evaluation).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-POST-VERIFY")]
fn apply_writes_the_planned_document_and_verifies_it() {
    let root = fixture(SESSION);
    let mut planned = None;
    let result = apply(&root, |e| planned = e.plan.operations[0].planned.clone());
    assert_eq!(result.outcome, FoldOutcome::Applied);
    assert_eq!(result.files, [FILE]);
    assert_eq!(result.operations[0].outcome, OperationOutcome::Applied);
    assert_eq!(result.operations[0].result, planned);
    assert_eq!(session(&root), SESSION.replace("30 minutes", "15 minutes"));
    let json = serde_json::to_value(result).unwrap();
    assert_eq!(json["protocol"], "vibe-fold-result/1");
    assert_eq!(json["outcome"], "applied");
    let unchanged = apply(&root, |_| {});
    assert_eq!(unchanged.outcome, FoldOutcome::Applied);
    assert!(unchanged.files.is_empty());
    assert_eq!(
        unchanged.operations[0].outcome,
        OperationOutcome::AlreadyApplied
    );
    assert_eq!(unchanged.operations[0].result, None);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-NATIVE")]
fn a_document_that_is_not_byte_stable_is_refused() {
    let text = SESSION.replace("  <title>Session</title>\n", "  <title>Session</title>\n\n");
    let root = fixture(&text);
    let result = apply(&root, |_| {});
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert_eq!(
        (result.operations[0].outcome, result.operations[0].code),
        (OperationOutcome::Refused, Some("fold-would-reformat"))
    );
    assert!(result.files.is_empty());
    assert_eq!(session(&root), text);
    let delta = REPLACE.replace("SESSION#IDLE-TIMEOUT", "LOGIN#LOCKOUT");
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <LOCKOUT title="Lockout">
    <p>- The system SHALL lock an account after 3 failures.</p>
  </LOCKOUT>
</spec>
"#;
    let root = project(&delta, &[("op-1.xml", xml)], SESSION);
    let path = root.path().join("vibevm/vibespecs/common/LOGIN.md");
    let text = vibe_specdoc::to_markdown(&vibe_specdoc::from_markdown("# Login\n\n## Lockout {#LOCKOUT}\n\nThe system SHALL lock an account after 5 failures.\n").unwrap());
    fs::write(&path, &text).unwrap();
    let result = apply(&root, |e| {
        let planned = &e.documents["common/LOGIN"];
        let bytes = vibe_specdoc::to_markdown(planned);
        assert_ne!(
            vibe_specdoc::from_markdown(&bytes).ok().as_ref(),
            Some(planned)
        );
        assert_eq!(e.writable_preview, WritablePreview::CheckedRefused);
    });
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert_eq!(result.operations[0].code, Some("unsupported-target-format"));
    assert!(result.files.is_empty());
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#FOLD-MARKDOWN-BASELINES"
)]
fn specdoc5_fold_markdown_baseline() {
    use super::documents_cases::ID;
    use vibe_specdoc::{from_markdown, from_xml, to_markdown, unit_digest};

    const LOGIN: &str = "vibevm/vibespecs/common/LOGIN.md";
    const LOCKOUT: &str = r#"<LOCKOUT title="Lockout" kind="req" key="Lockout" label="a:b c:d"><relates verb="references" ref="spec://org.fixture/alpha/common/LOGIN#LOCKOUT"/><p>The system SHALL lock an account after 3 failures.</p></LOCKOUT>"#;
    let xml =
        |title: &str| format!(r#"<spec xmlns="https://vibevm.org/spec/1">{title}{LOCKOUT}</spec>"#);
    let payload = xml("");
    let twin = from_xml(&xml("<title>Login</title>")).unwrap();
    let xml_digest = unit_digest(&twin.sections[0]);
    let baseline = to_markdown(&from_markdown("# Login\n\n## Lockout {#LOCKOUT}\n\nThe system SHALL lock an account after 5 failures.\n").unwrap());
    let delta = REPLACE.replace("SESSION#IDLE-TIMEOUT", "LOGIN#LOCKOUT");
    let setup = |baseline: &str| {
        let root = project(&delta, &[("op-1.xml", &payload)], SESSION);
        fs::write(root.path().join(LOGIN), baseline).unwrap();
        root
    };

    let root = setup(&baseline);
    let result = apply(&root, |e| {
        assert_eq!(e.plan.operations[0].planned.as_ref(), Some(&xml_digest));
    });
    assert_eq!(result.outcome, FoldOutcome::Applied);
    assert_eq!(result.files, [LOGIN]);
    assert_eq!(session(&root), SESSION);
    let payload_path = format!("vibevm/vibespecs/changes/{ID}/payload/op-1.xml");
    assert_eq!(
        fs::read_to_string(root.path().join(payload_path)).unwrap(),
        payload
    );
    let written = fs::read_to_string(root.path().join(LOGIN)).unwrap();
    assert_eq!(written, to_markdown(&twin));
    assert_eq!(
        unit_digest(&from_markdown(&written).unwrap().sections[0]),
        xml_digest
    );

    let noncanonical = format!("{baseline}\n");
    let root = setup(&noncanonical);
    let result = apply(&root, |e| {
        assert!(e.plan.refused());
        assert_eq!(e.plan.operations[0].code, Some("fold-would-reformat"));
    });
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert_eq!(result.operations[0].code, Some("fold-would-reformat"));
    assert!(result.files.is_empty());
    assert_eq!(
        fs::read_to_string(root.path().join(LOGIN)).unwrap(),
        noncanonical
    );

    let root = setup(&baseline);
    let result = apply(&root, |e| {
        e.touched[0].digest = format!("sha256:{}", "0".repeat(64));
    });
    assert_eq!(result.outcome, FoldOutcome::Restored);
    assert_eq!(result.diagnostics[0].code, "post-verify-mismatch");
    assert!(result.files.is_empty());
    assert_eq!(
        fs::read_to_string(root.path().join(LOGIN)).unwrap(),
        baseline
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW")]
fn native_preview_is_the_held_writer_preflight() {
    let noncanonical =
        SESSION.replace("  <title>Session</title>\n", "  <title>Session</title>\n\n");
    let root = fixture(&noncanonical);
    let (model, docs) = load(&root);
    fs::write(root.path().join(FILE), SESSION).unwrap();
    let e = plan_fold(&model, &docs, true);
    assert_eq!(e.writable_preview, WritablePreview::CheckedRefused);
    let row = &e.plan.operations[0];
    assert_eq!(row.outcome, OperationOutcome::Refused);
    assert_eq!(row.code, Some("fold-would-reformat"));
    assert_eq!(row.planned, None);
    let json = serde_json::to_value(&e.plan).unwrap();
    let keys: std::collections::BTreeSet<_> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "protocol",
            "change",
            "freshness",
            "operations",
            "would_drop",
            "diagnostics"
        ]
        .into()
    );
    let selected = Workspace::discover_selected(root.path()).unwrap();
    let diagnostics = e.plan.diagnostics.clone();
    let result = apply_fold(&selected, &model, &docs, e).unwrap();
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert_eq!(result.operations[0].outcome, OperationOutcome::Refused);
    assert_eq!(result.operations[0].code, Some("fold-would-reformat"));
    assert_eq!(result.diagnostics, diagnostics);
    assert!(result.files.is_empty());
    assert_eq!(session(&root), SESSION);

    let e = plan_fold(&model, &docs, false);
    assert_eq!(e.writable_preview, WritablePreview::UncheckedRefusedPlan);
    assert_eq!(
        e.plan
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        ["unpinned-base"]
    );
    let root = fixture(SESSION);
    let (model, docs) = load(&root);
    assert_eq!(
        plan_fold(&model, &docs, true).writable_preview,
        WritablePreview::CheckedOk
    );

    let delta = format!(
        "{REPLACE}\n[[operation]]\nid = \"op-remove\"\nclass = \"remove\"\ntarget = \"{ADDR}#GONE\"\n"
    );
    let root = project(&delta, &[("op-1.xml", REPLACE_15)], &noncanonical);
    let (model, docs) = load(&root);
    let e = plan_fold(&model, &docs, true);
    assert_eq!(e.writable_preview, WritablePreview::CheckedRefused);
    let gone = &e.plan.operations[0];
    assert_eq!(gone.id, "op-remove");
    assert_eq!(
        (gone.outcome, gone.code),
        (OperationOutcome::AlreadyApplied, None)
    );
    assert_eq!(e.plan.operations[1].code, Some("fold-would-reformat"));
    assert!(
        e.plan
            .diagnostics
            .iter()
            .all(|d| d.address.as_deref() != Some(&gone.target) || d.code == "already-applied")
    );

    let root = project("schema = 1\noperation = []\n", &[], &noncanonical);
    let result = apply(&root, |e| {
        assert_eq!(e.writable_preview, WritablePreview::CheckedOk);
        assert!(e.plan.operations.is_empty());
    });
    assert_eq!(result.outcome, FoldOutcome::Applied);
    assert!(result.files.is_empty());
    assert_eq!(session(&root), noncanonical);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW")]
fn raw_plan_input_cannot_publish_native_files() {
    let root = fixture(SESSION);
    let (model, docs) = load(&root);
    let raw = plan_input(FoldInput::native(&model), &docs, true);
    assert_eq!(raw.plan.operations[0].outcome, OperationOutcome::Apply);
    let selected = Workspace::discover_selected(root.path()).unwrap();
    // A public preview verdict alone is not evidence that native files were prepared.
    let mut checked = raw.clone();
    checked.writable_preview = WritablePreview::CheckedOk;
    for e in [raw, checked] {
        let result = apply_fold(&selected, &model, &docs, e).unwrap();
        assert_eq!(result.outcome, FoldOutcome::Refused);
        assert!(result.files.is_empty());
        assert_eq!(session(&root), SESSION);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-INPUT-DRIFT")]
fn drift_and_post_verify_mismatch_leave_the_files_as_they_were() {
    let root = fixture(SESSION);
    let changed = SESSION.replace("5 minutes", "6 minutes");
    let result = apply(&root, |_| {
        fs::write(root.path().join(FILE), &changed).unwrap()
    });
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert_eq!(result.operations[0].code, Some("stale-base"));
    assert_eq!(session(&root), changed);
    let root = fixture(SESSION);
    let result = apply(&root, |e| {
        e.touched[0].digest = format!("sha256:{}", "0".repeat(64))
    });
    assert_eq!(result.outcome, FoldOutcome::Restored);
    assert_eq!(result.diagnostics[0].code, "post-verify-mismatch");
    assert_eq!(
        result.diagnostics[0].address,
        Some(format!("{ADDR}#IDLE-TIMEOUT"))
    );
    assert!(result.files.is_empty());
    assert_eq!(result.operations[0].outcome, OperationOutcome::Apply);
    assert_eq!(result.operations[0].result, None);
    assert_eq!(session(&root), SESSION);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER")]
fn two_documents_are_written_in_path_order_or_restored_together() {
    let second = REPLACE
        .split_once("[[operation]]")
        .unwrap()
        .1
        .replace("op-1", "op-2")
        .replace("SESSION#", "LOGIN#");
    let delta = format!("{REPLACE}\n[[operation]]{second}");
    let login = FILE.replace("SESSION", "LOGIN");
    for mismatch in [true, false] {
        let root = project(
            &delta,
            &[("op-1.xml", REPLACE_15), ("op-2.xml", REPLACE_15)],
            SESSION,
        );
        fs::write(root.path().join(&login), SESSION).unwrap();
        let result = apply(&root, |e| {
            if mismatch {
                e.touched[0].digest.clear();
            }
        });
        if mismatch {
            assert_eq!(result.outcome, FoldOutcome::Restored);
            assert!(result.files.is_empty());
            assert_eq!(session(&root), SESSION);
        } else {
            assert_eq!(result.outcome, FoldOutcome::Applied);
            assert_eq!(result.files, [login.as_str(), FILE]);
            assert_eq!(session(&root), SESSION.replace("30 minutes", "15 minutes"));
        }
        assert_eq!(
            fs::read_to_string(root.path().join(&login)).unwrap(),
            session(&root)
        );
    }
}
