//! Ordered review sections are independent of later edits to the same subtree.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS");

use super::{FoldEvaluation, FoldInput, IdentityPolicy, OperationOutcome, plan_fold, plan_input};
use crate::change::documents_cases::{ADDR, load, project};
use vibe_specdoc::{
    doc::{Section, SpecDoc},
    from_xml, section_xml, to_xml, unit_digest,
};

fn document(body: &str) -> SpecDoc {
    from_xml(&format!(
        r#"<spec xmlns="https://vibevm.org/spec/1">{body}</spec>"#
    ))
    .unwrap()
}

fn a(a: &str, b: &str) -> String {
    format!(r#"<A title="A"><p>{a}</p>{}</A>"#, child(b))
}

fn child(text: &str) -> String {
    format!(r#"<B title="B"><p>{text}</p></B>"#)
}

fn assert_section(actual: Option<&Section>, body: &str) {
    let want = &document(body).sections[0];
    let actual = actual.unwrap();
    assert_eq!(section_xml(actual), section_xml(want));
    assert_eq!(unit_digest(actual), unit_digest(want));
}

fn operation(id: &str, class: &str, target: &str, extra: &str) -> String {
    format!("[[operation]]\nid='{id}'\nclass='{class}'\ntarget='@#{target}'\n{extra}\n")
        .replace('@', ADDR)
}

fn retext(id: &str, target: &str, old: &str) -> String {
    let pin = unit_digest(&document(old).sections[0]);
    operation(
        id,
        "retext",
        target,
        &format!("base='{pin}'\npayload='payload/{id}.xml'"),
    )
}

fn ordered(reverse: bool, dialect: bool) {
    let (a_id, b_id) = if reverse {
        ("op-2", "op-1")
    } else {
        ("op-1", "op-2")
    };
    let initial = a("a0", "b0");
    let delta = format!(
        "schema=1\n{}{}",
        retext(a_id, "A", &initial),
        retext(b_id, "B", &child("b0"))
    );
    let a_file = format!("{a_id}.xml");
    let b_file = format!("{b_id}.xml");
    let a_xml = to_xml(&document(r#"<A title="A"><p>a1</p></A>"#));
    let b_xml = to_xml(&document(&child("b1")));
    let (model, docs) = load(&project(
        &delta,
        &[(&a_file, &a_xml), (&b_file, &b_xml)],
        &to_xml(&document(&initial)),
    ));
    let e = if dialect {
        // Make the title finish observable independently of B's later edit.
        let finish = |_: &str, doc: &mut SpecDoc| {
            doc.sections[0].title = "Finished".into();
        };
        plan_input(
            FoldInput {
                policy: IdentityPolicy::Title,
                finish: Some(&finish),
                ..FoldInput::native(&model)
            },
            &docs,
            false,
        )
    } else {
        plan_fold(&model, &docs, false)
    };
    assert_eq!(e.plan.operations.len(), 2);
    assert!(
        e.plan
            .operations
            .iter()
            .all(|row| row.outcome == OperationOutcome::Apply),
        "{:?}",
        e.plan.diagnostics
    );
    let a_view = e.operation_view(a_id).unwrap();
    assert_eq!(a_view.old_parent.as_deref(), Some(ADDR));
    let b_at_a = if reverse { "b1" } else { "b0" };
    for (side, text) in [(&a_view.before, "a0"), (&a_view.after, "a1")] {
        let mut expected = a(text, b_at_a);
        if dialect {
            expected = expected.replace("title=\"A\"", "title=\"Finished\"");
        }
        assert_section(side.as_ref(), &expected);
    }
    let b_view = e.operation_view(b_id).unwrap();
    assert_eq!(b_view.old_parent, Some(format!("{ADDR}#A")));
    assert_section(b_view.before.as_ref(), &child("b0"));
    assert_section(b_view.after.as_ref(), &child("b1"));
}

fn single(
    source: &str,
    class: &str,
    target: &str,
    extra: &str,
    outcome: OperationOutcome,
) -> FoldEvaluation {
    let delta = format!("schema=1\n{}", operation("op-1", class, target, extra));
    let (model, docs) = load(&project(&delta, &[], source));
    let e = plan_fold(&model, &docs, true);
    assert_eq!(
        e.plan.operations[0].outcome, outcome,
        "{:?}",
        e.plan.diagnostics
    );
    e
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS"
)]
fn fold_views_retain_each_ordered_pivot() {
    use OperationOutcome::{AlreadyApplied, Apply, Refused};
    ordered(false, false);
    ordered(true, false);
    ordered(false, true);
    let initial = a("a0", "b0");
    let source = to_xml(&document(&initial));
    let rename = single(&source, "rename", "A", "to_key='C'", Apply);
    let view = rename.operation_view("op-1").unwrap();
    assert_section(view.before.as_ref(), &initial);
    assert_section(
        view.after.as_ref(),
        &initial.replace("<A ", "<C ").replace("</A>", "</C>"),
    );
    let renamed = &rename.documents["common/SESSION"];
    let again = single(
        &to_xml(renamed),
        "rename",
        "A",
        "to_key='C'",
        AlreadyApplied,
    );
    let again = again.operation_view("op-1").unwrap();
    assert_eq!(again.before, view.after);
    assert_eq!(again.after, again.before);
    let moved = single(&source, "move", "B", "parent='@'", Apply);
    let view = moved.operation_view("op-1").unwrap();
    assert_eq!(view.old_parent, Some(format!("{ADDR}#A")));
    assert_eq!(view.before, view.after);
    let unnamed = to_xml(&document(&format!(
        r#"<section title="Group">{initial}</section>"#
    )));
    let removed = single(&unnamed, "remove", "A", "heir='@#C'", Apply);
    let view = removed.operation_view("op-1").unwrap();
    assert_eq!(view.old_parent, None);
    assert_section(view.before.as_ref(), &initial);
    let void = view.after.as_ref().unwrap();
    assert!(crate::change::model::is_tombstone(void));
    assert_eq!(
        void.status.as_ref().unwrap().r#ref,
        Some(format!("{ADDR}#C"))
    );
    assert!(crate::change::model::is_tombstone(&void.sections[0]));
    let absent = single(&source, "remove", "MISSING", "", AlreadyApplied);
    assert_eq!(
        absent.operation_view("op-1").unwrap().as_ref(),
        &super::OperationView::default()
    );
    let refused = single(&format!("{source}\n"), "remove", "A", "", Refused);
    let row = &refused.plan.operations[0];
    assert_eq!(
        row.code,
        Some(vibe_dialect::diagnostic::FOLD_WOULD_REFORMAT)
    );
    assert_eq!(row.planned, None);
    let refused = refused.operation_view("op-1").unwrap();
    assert_section(refused.before.as_ref(), &initial);
    assert_eq!(refused.after, None);
}
