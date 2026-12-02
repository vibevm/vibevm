//! The standard processes of PROP-084 as data: native, spec-driven and core.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-IS-EDITION-DATA");

use std::borrow::Cow;
use vibe_core::manifest::change::{ChangeDocument, ChangeDocumentRole};
use vibe_dialect::{Artifact, FilePattern, Process, edition_process, native_process};

type Shape<'a> = Vec<(&'a str, Vec<FilePattern>, Vec<&'a str>)>;

fn shape(process: &Process) -> Shape<'_> {
    process
        .artifacts
        .iter()
        .map(|artifact| {
            (
                artifact.id.as_ref(),
                artifact.patterns.clone(),
                artifact.needs.iter().map(|id| id.as_ref()).collect(),
            )
        })
        .collect()
}

fn literal(path: &str) -> FilePattern {
    FilePattern::Literal(path.to_string())
}

fn document(role: ChangeDocumentRole, path: &str) -> ChangeDocument {
    ChangeDocument {
        role,
        path: path.to_string(),
        normative: true,
        input: true,
    }
}

fn documents() -> Vec<ChangeDocument> {
    vec![
        document(ChangeDocumentRole::Intent, "intent.md"),
        document(ChangeDocumentRole::Acceptance, "acceptance.md"),
        document(ChangeDocumentRole::Refinement, "design.md"),
        document(ChangeDocumentRole::Work, "work/a.toml"),
        document(ChangeDocumentRole::Work, "work/b.toml"),
        document(ChangeDocumentRole::Closure, "closure.md"),
    ]
}

#[test]
fn spec_driven_and_core_are_the_edition_processes() {
    let openspec = edition_process("openspec", "2.2").unwrap();
    assert_eq!(openspec.name, "spec-driven");
    assert_eq!(
        shape(&openspec),
        vec![
            ("proposal", vec![literal("proposal.md")], vec![]),
            (
                "specs",
                vec![FilePattern::Tree {
                    directory: "specs".into(),
                    extension: "md".into()
                }],
                vec!["proposal"]
            ),
            ("design", vec![literal("design.md")], vec!["proposal"]),
            ("tasks", vec![literal("tasks.md")], vec!["specs", "design"]),
        ]
    );
    let speckit = edition_process("speckit", "1.4").unwrap();
    assert_eq!(speckit.name, "core");
    assert_eq!(
        shape(&speckit),
        vec![
            ("spec", vec![literal("spec.md")], vec![]),
            ("plan", vec![literal("plan.md")], vec!["spec"]),
            ("tasks", vec![literal("tasks.md")], vec!["plan"]),
        ]
    );
    for (dialect, edition) in [("openspec", "9.9"), ("speckit", "1.5"), ("native", "1.0")] {
        assert_eq!(edition_process(dialect, edition), None);
    }
}

#[test]
fn the_native_process_takes_its_patterns_from_the_roles() {
    let native = native_process(&documents());
    assert_eq!(native.name, "native");
    assert_eq!(
        shape(&native),
        vec![
            ("intent", vec![literal("intent.md")], vec![]),
            ("acceptance", vec![literal("acceptance.md")], vec![]),
            (
                "delta",
                vec![literal("delta.toml")],
                vec!["intent", "acceptance"]
            ),
            (
                "work",
                vec![literal("work/a.toml"), literal("work/b.toml")],
                vec!["intent", "acceptance"]
            ),
        ]
    );
    assert_eq!(
        shape(&native_process(&[])),
        vec![
            ("intent", vec![], vec![]),
            ("acceptance", vec![], vec![]),
            (
                "delta",
                vec![literal("delta.toml")],
                vec!["intent", "acceptance"]
            ),
            ("work", vec![], vec!["intent", "acceptance"]),
        ]
    );
}

#[test]
fn patterns_match_a_literal_path_or_files_below_a_directory() {
    let specs = FilePattern::Tree {
        directory: "specs".into(),
        extension: "md".into(),
    };
    for path in [
        "specs/session/spec.md",
        "specs/session.md",
        "specs/a/b/c.md",
    ] {
        assert!(specs.matches(path), "should match {path}");
    }
    for path in [
        "specs/x.txt",
        "specs",
        "specs/",
        "spec.md",
        "specs/.hidden/x.md",
        "specs/.x.md",
        "other/specs/x.md",
        "specsx/a.md",
    ] {
        assert!(!specs.matches(path), "should not match {path}");
    }
    let proposal = literal("proposal.md");
    assert!(proposal.matches("proposal.md"));
    assert!(!proposal.matches("specs/proposal.md"));
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA")]
fn process_ids_distinguish_owned_from_borrowed() {
    let name = String::from("draft");
    let id = String::from("text");
    let authored = Process {
        name: Cow::Owned(name),
        gates: vec![],
        artifacts: vec![Artifact {
            id: Cow::Owned(id),
            patterns: vec![literal("text.md")],
            needs: vec![],
        }],
    };
    assert!(matches!(authored.name, Cow::Owned(_)));
    assert!(matches!(authored.artifacts[0].id, Cow::Owned(_)));

    let native = native_process(&[]);
    assert!(matches!(native.name, Cow::Borrowed("native")));
    assert!(matches!(native.artifacts[0].id, Cow::Borrowed("intent")));
    assert!(matches!(
        native.artifacts[2].needs[0],
        Cow::Borrowed("intent")
    ));
}

#[test]
fn every_process_is_an_acyclic_list() {
    for process in [
        edition_process("openspec", "2.2").unwrap(),
        edition_process("speckit", "1.4").unwrap(),
        native_process(&documents()),
    ] {
        let mut earlier = std::collections::BTreeSet::new();
        for artifact in process.artifacts {
            for id in artifact.needs {
                assert!(
                    earlier.contains(&id),
                    "{}: {} needs {id} before it is defined",
                    process.name,
                    artifact.id
                );
            }
            assert!(
                earlier.insert(artifact.id.clone()),
                "{}: duplicate {}",
                process.name,
                artifact.id
            );
        }
    }
}
