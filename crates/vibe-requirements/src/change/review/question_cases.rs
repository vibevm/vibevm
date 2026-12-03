specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS");

use super::open_questions;
use crate::change::{
    dialect_change_cases as dialect,
    documents_cases::{ID, SESSION, project},
    evaluation::{EvaluationSource, evaluate},
    read_change_model,
};
use std::fs;
use vibe_workspace::Workspace;

const QUESTIONS: &str = r#"
[[metadata.questions]]
id="q-2"
text="Retry?"
asked_at="2026-12-02"
[[metadata.questions]]
id="q-1"
text="Source?"
asked_at="2026-12-02"
about="spec://org.fixture/other/common/D#R"
about_sha256="sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
[[metadata.questions]]
id="q-3"
text="Answered?"
asked_at="2026-12-02"
[[documents]]
role="refinement"
path="refinements/q-3.md"
normative=true
input=true
"#;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS")]
fn review_questions_come_from_held_manifest_in_order() {
    let root = project("schema = 1\n", &[], SESSION);
    let change = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("changes")
        .join(ID);
    let manifest = change.join("change.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    fs::create_dir(change.join("refinements")).unwrap();
    fs::write(change.join("refinements/q-3.md"), "# Answer\nYes.\n").unwrap();
    fs::write(&manifest, format!("{original}{QUESTIONS}")).unwrap();
    let selected = Workspace::discover_selected(root.path()).unwrap();
    let read = || EvaluationSource::Native(read_change_model(&selected, ID).unwrap());
    let held = read();
    fs::write(&manifest, &original).unwrap();
    // Only the declaration counts, not a file at the expected answer path.
    fs::write(change.join("refinements/q-2.md"), "# Undeclared\n").unwrap();
    let rows = open_questions(&selected, &held).unwrap();
    assert_eq!(
        rows.iter()
            .map(|q| (
                q.id.as_str(),
                q.text.as_str(),
                q.about.as_deref(),
                q.state.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("q-2", "Retry?", None, "open"),
            (
                "q-1",
                "Source?",
                Some("spec://org.fixture/other/common/D#R"),
                "stale"
            ),
        ]
    );
    assert!(open_questions(&selected, &read()).unwrap().is_empty());

    fs::write(
        &manifest,
        format!("{original}\n[[metadata.questions]]\nid='q-4'\ntext='When?'\n"),
    )
    .unwrap();
    let err = open_questions(&selected, &read()).unwrap_err();
    assert_eq!(err.field, "metadata.questions");
    assert!(err.detail.contains("asked_at"), "{err}");

    let other = dialect::project(&[("remember-me/specs/session/spec.md", dialect::REMEMBER)]);
    let selected = Workspace::discover_selected(other.path()).unwrap();
    let held = evaluate(&selected, "openspec:remember-me", None, "2026-12-02").unwrap();
    assert!(matches!(held.source, EvaluationSource::Dialect { .. }));
    assert!(open_questions(&selected, &held.source).unwrap().is_empty());
}
