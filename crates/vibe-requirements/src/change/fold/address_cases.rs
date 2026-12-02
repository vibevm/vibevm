//! Regression cases for the fold's review addresses.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-ADDRESSES");

use super::{FoldEvaluation, FoldInput, IdentityPolicy, OperationOutcome, plan_fold, plan_input};
use crate::change::documents_cases::{ADDR, load, project};
use vibe_specdoc::{from_xml, to_xml};

const GROUP: &str = r#"<GROUP title="Group"><A title="A" kind="req"><B title="B" kind="req"/></A><PLAIN title="Plain"/></GROUP>"#;

fn document(body: &str) -> String {
    to_xml(
        &from_xml(&format!(
            r#"<spec xmlns="https://vibevm.org/spec/1">{body}</spec>"#
        ))
        .unwrap(),
    )
}

fn delta(class: &str, id: &str, extra: &str) -> String {
    format!("schema=1\n[[operation]]\nid='op-1'\nclass='{class}'\ntarget='@#{id}'\n{extra}\n")
        .replace('@', ADDR)
}

fn evaluate(source: &str, delta: &str, payload: Option<&str>) -> FoldEvaluation {
    let payload = payload.map(document);
    let files: Vec<_> = payload
        .as_deref()
        .map(|text| ("op-1.xml", text))
        .into_iter()
        .collect();
    let (model, docs) = load(&project(delta, &files, source));
    plan_fold(&model, &docs, true)
}

fn check(e: FoldEvaluation, outcome: OperationOutcome, affected: &[&str], new: &[&str]) {
    let addresses = |ids: &[&str]| {
        ids.iter()
            .map(|id| format!("{ADDR}#{id}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        e.plan.operations[0].outcome, outcome,
        "{:?}",
        e.plan.diagnostics
    );
    assert_eq!(e.affected_addresses, addresses(affected));
    assert_eq!(e.new_addresses, addresses(new));
}

fn lowered_rename() {
    let source = b"# Session\n\n## Requirements\n\n### Requirement: Old title\nThe system SHALL end a session.\n\n#### Scenario: Explicit request\n- **WHEN** requested\n- **THEN** the session ends\n";
    let lexed = vibe_dialect::openspec::lex::lex(source).unwrap();
    let (spec, _) = vibe_dialect::openspec::baseline::lower_capability_spec(
        &lexed,
        "specs/session/spec.md",
        "session",
    );
    let old = IdentityPolicy::Title.renamed_id("Old title").unwrap();
    let new = IdentityPolicy::Title.renamed_id("New title").unwrap();
    let (mut model, mut docs) = load(&project(
        &delta("rename", &old, "to_key='C'"),
        &[],
        &document(""),
    ));
    docs.documents.get_mut("common/SESSION").unwrap().doc = spec.doc;
    model.operations[0].to_key = Some("New title".into());
    let input = FoldInput {
        policy: IdentityPolicy::Title,
        ..FoldInput::native(&model)
    };
    check(
        plan_input(input, &docs, true),
        OperationOutcome::Apply,
        &[&old],
        &[&new],
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-ADDRESSES")]
fn projected_sets_follow_live_subtrees_not_operation_targets() {
    use OperationOutcome::{AlreadyApplied, Apply, Refused};
    let source = document(GROUP);
    let payload = "payload='payload/op-1.xml'";
    check(
        evaluate(
            &document(""),
            &delta("add", "GROUP", &format!("parent='@'\n{payload}")),
            Some(GROUP),
        ),
        Apply,
        &[],
        &["A", "B"],
    );
    let remove = delta("remove", "GROUP", "");
    check(evaluate(&source, &remove, None), Apply, &["A", "B"], &[]);
    check(
        evaluate(&source, &delta("move", "A", "parent='@'"), None),
        Apply,
        &["A", "B"],
        &[],
    );
    check(
        evaluate(&source, &delta("move", "A", "parent='@#GROUP'"), None),
        AlreadyApplied,
        &[],
        &[],
    );
    let stale = format!("parent='@'\nbase='sha256:{}'", "0".repeat(64));
    check(
        evaluate(&source, &delta("move", "A", &stale), None),
        Refused,
        &[],
        &[],
    );
    check(
        evaluate(
            &source,
            &delta("replace", "B", payload),
            Some(r#"<B title="B" kind="req" key="Updated"/>"#),
        ),
        Apply,
        &["B"],
        &[],
    );
    let promoted = GROUP
        .replace("title=\"A\" kind=\"req\"", "title=\"A\"")
        .replace("title=\"Plain\"", "title=\"Plain\" kind=\"req\"");
    check(
        evaluate(
            &source,
            &delta("replace", "GROUP", payload),
            Some(&promoted),
        ),
        Apply,
        &["A"],
        &["PLAIN"],
    );
    check(
        evaluate(&source, &delta("rename", "A", "to_key='C'"), None),
        Apply,
        &["A", "B"],
        &["C"],
    );
    lowered_rename();
    // The writer refuses the noncanonical document but retains the other Apply row.
    let mixed = format!(
        "{remove}[[operation]]\nid='op-2'\nclass='remove'\ntarget='{}#KEEP'\n",
        ADDR.replace("SESSION", "OTHER")
    );
    let root = project(&mixed, &[], &format!("{source}\n"));
    std::fs::write(
        root.path()
            .join(vibe_core::layout::current_specs_root())
            .join("common/OTHER.xml"),
        document(r#"<KEEP title="Keep" kind="req"/>"#),
    )
    .unwrap();
    let (model, docs) = load(&root);
    let e = plan_fold(&model, &docs, true);
    assert_eq!(
        e.plan.operations[0].code,
        Some(vibe_dialect::diagnostic::FOLD_WOULD_REFORMAT)
    );
    assert_eq!(e.plan.operations[1].outcome, Apply);
    assert_eq!(
        e.affected_addresses,
        [format!("{}#KEEP", ADDR.replace("SESSION", "OTHER"))]
    );
    assert!(e.new_addresses.is_empty());
}
