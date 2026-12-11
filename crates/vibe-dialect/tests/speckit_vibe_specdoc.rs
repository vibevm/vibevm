//! End-to-end witnesses for enriched SpecKit documents and their source maps.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT");

use vibe_dialect::{Lowered, LoweredDocument, Severity, SourceFile, SourceTree, recipe};
use vibe_specdoc::{UnitKind, doc::Block, from_xml, to_xml};

fn lower(files: &[(&str, &str)]) -> Lowered {
    let source = SourceTree {
        files: files
            .iter()
            .map(|(path, text)| SourceFile {
                path: (*path).into(),
                bytes: text.as_bytes().into(),
            })
            .collect(),
    };
    let lowered = recipe("speckit", "1.4").unwrap().lower(&source);
    for document in &lowered.documents {
        assert_eq!(
            from_xml(&to_xml(&document.doc)),
            Ok(document.doc.clone()),
            "{}",
            document.source
        );
    }
    lowered
}

fn doc<'a>(lowered: &'a Lowered, path: &str) -> &'a LoweredDocument {
    lowered
        .documents
        .iter()
        .find(|doc| doc.path == path)
        .unwrap()
}

fn origins(doc: &LoweredDocument) -> Vec<(&str, u32, u32)> {
    doc.fact_origins
        .iter()
        .map(|o| (o.id.as_str(), o.start_line, o.end_line))
        .collect()
}

#[test]
fn vanilla_speckit_corpora_questions_and_tasks_unchanged() {
    let result = lower(&[
        (
            "specs/001-template/spec.md",
            include_str!("corpus/speckit/1.4/unfilled-template/input/specs/001-template/spec.md"),
        ),
        (
            "specs/005-remember/spec.md",
            include_str!("corpus/speckit/1.4/task-story-label/input/specs/005-remember/spec.md"),
        ),
        (
            "specs/005-remember/tasks.md",
            include_str!("corpus/speckit/1.4/task-story-label/input/specs/005-remember/tasks.md"),
        ),
    ]);
    assert!(result.documents.iter().all(|d| d.fact_origins.is_empty()));
    assert_eq!(
        to_xml(&doc(&result, "001-template/spec").doc),
        include_str!("corpus/speckit/1.4/unfilled-template/expected/lowered/001-template/spec.xml")
    );
    assert_eq!(
        to_xml(&doc(&result, "005-remember/tasks").doc),
        include_str!("corpus/speckit/1.4/task-story-label/expected/lowered/005-remember/tasks.xml")
    );
    assert_eq!(
        result.changes[0]
            .questions
            .iter()
            .map(|q| (q.line, q.about.id.as_deref()))
            .collect::<Vec<_>>(),
        [(98, Some("FR-006")), (99, Some("FR-007"))]
    );
    assert_eq!(
        result.changes[1]
            .work_items
            .iter()
            .map(|w| (w.id.as_str(), w.line, w.checked))
            .collect::<Vec<_>>(),
        [
            ("work-t001", 3, false),
            ("work-t010", 7, false),
            ("work-t011", 8, false),
            ("work-t012", 12, true)
        ]
    );
}

#[test]
fn speckit_constitution_spec_and_plain_docs_enrich_facts_code_facts_status_relations_and_heading_attrs()
 {
    let plain = "# Plan\n\n###### Design {#PLAN kind=design key=\"Plan key\" label=\"local:plan\"}\n---\n@status:spec/work\n@relates:references spec://org.demo/p/m/D#R\n\n@fact/code:SAMPLE example\n```rs\n0\n```";
    let result = lower(&[
        (
            ".specify/memory/constitution.md",
            "# Charter\n## Core Principles\n### I. Honesty {#Honesty kind=principle label=\"local:law\"}\n<status stage=\"spec\" state=\"done\"/>\n\n@fact:LAW Claim\n## Notes {#NOTES}\n@fact:N Body",
        ),
        (
            "specs/001-test/spec.md",
            "# Feature\n## Notes {#NOTE}\n@fact:INTRO text\n### User Story 1 - Work (Priority: P1) {#US1 key=\"US1\" label=\"local:story\"}\n@status:impl/work\n**Acceptance Scenarios**:\n1. @fact:SCENE Given a condition\n### Functional Requirements {#FUNCTIONAL}\n- **FR-001**: @status:impl/work\n  @relates:references spec://org.demo/p/m/D#MUST\n\n  @fact:CLAIM Describe the behavior [serves spec://org.demo/p/m/D#US1]\n## Success Criteria\n- **SC-001**: @status:spec/done\n  @fact:COUNT Count the results",
        ),
        ("specs/001-test/plan.md", plain),
        ("specs/001-test/research.md", plain),
        ("specs/001-test/data-model.md", plain),
        ("specs/001-test/quickstart.md", plain),
        ("specs/001-test/contracts/api.md", plain),
        ("specs/001-test/tasks.md", plain),
    ]);
    assert_eq!(
        result
            .diagnostics
            .iter()
            .map(|d| (d.code, d.start_line))
            .collect::<Vec<_>>(),
        [("no-modal-word", Some(9))]
    );
    let constitution = doc(&result, "constitution");
    let principle = &constitution.doc.sections[0].sections[0];
    assert_eq!(
        (
            principle.id.as_deref(),
            principle.kind,
            principle.status.is_some()
        ),
        (Some("Honesty"), Some(UnitKind::Principle), true)
    );
    assert_eq!(principle.label, ["local:law"]);
    assert_eq!(origins(constitution), [("LAW", 6, 6), ("N", 8, 8)]);
    let spec = doc(&result, "001-test/spec");
    assert_eq!(
        origins(spec),
        [
            ("INTRO", 3, 3),
            ("SCENE", 7, 7),
            ("CLAIM", 12, 12),
            ("COUNT", 15, 15)
        ]
    );
    let story = &spec.doc.sections[0].sections[0];
    assert_eq!(story.title, "Work");
    assert_eq!(story.label, ["speckit:user-story", "local:story"]);
    assert!(story.status.is_some());
    let fr = &spec.doc.sections[0].sections[1].sections[0];
    assert!(fr.status.is_some());
    assert_eq!(
        fr.relations
            .iter()
            .map(|r| r.verb.as_str())
            .collect::<Vec<_>>(),
        ["references", "serves"]
    );
    assert!(
        matches!(&fr.blocks[..],[b] if matches!(&b.block, Block::Paragraph(u) if u.text=="Describe the behavior"))
    );
    assert!(spec.doc.sections[1].sections[0].status.is_some());
    for path in [
        "plan",
        "research",
        "data-model",
        "quickstart",
        "contracts/api",
        "tasks",
    ] {
        let plain = doc(&result, &format!("001-test/{path}"));
        let s = &plain.doc.sections[0];
        assert_eq!(
            (s.title.as_str(), s.id.as_deref(), s.kind, s.key.as_deref()),
            (
                "Design",
                Some("PLAN"),
                Some(UnitKind::Design),
                Some("Plan key")
            )
        );
        assert_eq!(s.label, ["local:plan"]);
        assert!(s.status.is_some());
        assert_eq!(s.relations.len(), 1);
        assert_eq!(plain.units.len(), 1);
        assert_eq!(
            (plain.units[0].start_line, plain.units[0].end_line),
            (3, 11)
        );
        assert_eq!(origins(plain), [("SAMPLE", 8, 11)]);
    }
}

#[test]
fn speckit_fr_continuation_indented_code_fact_binds_fence_cleanly() {
    for (heading, key, indent, delimiter) in [
        ("### Functional Requirements", "FR-001", "  ", "```"),
        ("## Success Criteria", "SC-001", "\t", "~~~"),
    ] {
        let text = format!(
            "# Feature\n{heading}\n- **{key}**: @status:impl/work\n{indent}The result MUST match.\n\n{indent}@fact/code:EXAMPLE sample\n{indent}{delimiter}rs\n{indent}@fact:IGNORED\n\n{indent}{delimiter}\n```text\nparent fence\n```\n"
        );
        let result = lower(&[("specs/001-test/spec.md", &text)]);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let spec = &result.documents[0];
        let parent = &spec.doc.sections[0];
        let item = &parent.sections[0];
        assert_eq!(origins(spec), [("EXAMPLE", 6, 10)]);
        assert_eq!((spec.units[0].start_line, spec.units[0].end_line), (3, 10));
        assert!(
            matches!(&item.blocks.last().unwrap().block, Block::Fence { fact,lang,text } if fact.as_deref()==Some("EXAMPLE") && lang.as_deref()==Some("rs") && text.starts_with("@fact:IGNORED"))
        );
        assert!(
            matches!(&parent.blocks[..],[b] if matches!(&b.block,Block::Fence {fact:None,text,..} if text=="parent fence"))
        );
    }
}

#[test]
fn speckit_structural_id_precedence_both_orders_and_cross_feature_fr_passes() {
    let aliases = "## Alias {#FR-001 kind=guide}\n@fact:FR-001 This name is taken.\n";
    let fr = "### Functional Requirements\n- **FR-001**: @fact:REAL MUST work [NEEDS CLARIFICATION: how?]\n";
    for (text, losers, winner) in [
        (format!("{aliases}{fr}"), [1, 2], 4),
        (format!("{fr}{aliases}"), [3, 4], 2),
    ] {
        let result = lower(&[
            ("specs/001-one/spec.md", &text),
            ("specs/002-two/spec.md", fr),
        ]);
        assert_eq!(result.diagnostics.len(), 2, "{:?}", result.diagnostics);
        for (d, loser) in result.diagnostics.iter().zip(losers) {
            assert_eq!(
                (d.severity, d.code, d.start_line),
                (Severity::Error, "duplicate-key", Some(loser))
            );
            assert!(d.message.contains(&format!("line {winner}")));
        }
        for (spec, at) in result.documents.iter().zip([winner, 2]) {
            assert_eq!(spec.units.len(), 1);
            assert_eq!(
                (spec.units[0].id.as_str(), spec.units[0].start_line),
                ("FR-001", at)
            );
            assert_eq!(origins(spec), [("REAL", at, at)]);
        }
        assert!(
            result
                .changes
                .iter()
                .all(|c| c.questions[0].about.id.as_deref() == Some("FR-001"))
        );
    }
    let wrong = lower(&[(
        "specs/001-one/spec.md",
        "## Assumptions {#Bad}\n### Key Entities {#Key_Entities kind=req}\n### Edge Cases {#Edge_Cases key=\"No\"}\n### User Story 1 - Work (Priority: P1) {#US2}",
    )]);
    assert_eq!(
        wrong
            .diagnostics
            .iter()
            .filter(|d| d.code == "invalid-key")
            .map(|d| d.start_line)
            .collect::<Vec<_>>(),
        [Some(1), Some(2), Some(3), Some(4)]
    );
    assert_eq!(
        wrong.documents[0]
            .units
            .iter()
            .map(|u| u.id.as_str())
            .collect::<Vec<_>>(),
        ["Assumptions", "Key_Entities", "Edge_Cases", "US1"]
    );
}
