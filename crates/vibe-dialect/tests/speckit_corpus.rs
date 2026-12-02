//! The conformance corpus of the edition speckit/1.4 (PROP-083 section 12):
//! every case lowers its `input/` tree and renders exactly its
//! `expected/lowered/` files, reports exactly `expected/diagnostics.json`,
//! and its documents read back equal. No case has `upstream/`, because no
//! program of Spec Kit reads these files.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#CONFORMANCE-CASES");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use vibe_dialect::tree::render_tree;
use vibe_dialect::{Lowered, QuestionState, SourceFile, SourceTree, recipe};

/// The cases this file checks, in byte order.
const CASES: [&str; 6] = [
    "continuation-lines",
    "fenced-decoy",
    "task-story-label",
    "two-features-same-fr",
    "two-stories",
    "unfilled-template",
];

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/speckit/1.4")
}

/// Every regular file below `root`, by its path relative to `root` with `/`.
fn files_below(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).expect("a readable corpus directory") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative: Vec<String> = path
                .strip_prefix(root)
                .expect("a path below the root")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            found.insert(
                relative.join("/"),
                fs::read(&path).expect("a readable corpus file"),
            );
        }
    }
    found
}

/// Lower one case and assert the three things of PROP-081 #CORPUS-TESTS.
fn check_case(name: &str) -> Lowered {
    let case = corpus().join(name);
    let tree = SourceTree {
        files: files_below(&case.join("input"))
            .into_iter()
            .map(|(path, bytes)| SourceFile { path, bytes })
            .collect(),
    };
    let speckit = recipe("speckit", "1.4").expect("speckit/1.4 is registered");
    let lowered = speckit.lower(&tree);
    let rendered: BTreeMap<String, Vec<u8>> = render_tree(speckit.id(), "input", &tree, &lowered)
        .into_iter()
        .map(|file| (file.path, file.bytes))
        .collect();
    let expected = files_below(&case.join("expected/lowered"));
    assert_eq!(
        rendered.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "{name}: the rendered paths"
    );
    for (path, bytes) in &expected {
        assert_eq!(
            String::from_utf8_lossy(&rendered[path]),
            String::from_utf8_lossy(bytes),
            "{name}: {path}"
        );
    }
    let diagnostics = serde_json::to_value(&lowered.diagnostics).expect("diagnostics serialise");
    let text =
        fs::read_to_string(case.join("expected/diagnostics.json")).expect("diagnostics.json");
    let wanted: serde_json::Value = serde_json::from_str(&text).expect("diagnostics.json is JSON");
    assert_eq!(diagnostics, wanted, "{name}: diagnostics");
    for document in &lowered.documents {
        let written = vibe_specdoc::to_xml(&document.doc);
        assert_eq!(
            vibe_specdoc::from_xml(&written).expect("lowered XML reads back"),
            document.doc,
            "{name}: {}",
            document.path
        );
    }
    lowered
}

/// The address a caller builds with the coordinate `org.acme/shop` and the mount `speckit`.
fn address(document: &str, id: &str) -> String {
    format!("spec://org.acme/shop/speckit/{document}#{id}")
}

#[test]
fn the_corpus_holds_the_named_cases_without_upstream() {
    let mut found: Vec<String> = fs::read_dir(corpus())
        .expect("the corpus directory")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    assert_eq!(found, CASES);
    for case in CASES {
        assert!(
            !corpus().join(case).join("upstream").exists(),
            "{case} has no upstream/"
        );
    }
}

#[test]
fn two_stories() {
    let lowered = check_case("two-stories");
    assert_eq!(lowered.documents.len(), 1);
    assert_eq!(lowered.changes.len(), 1);
    assert_eq!(lowered.changes[0].name, "001-sign-in");
    assert!(lowered.changes[0].questions.is_empty());
    assert!(lowered.changes[0].work_items.is_empty());
}

#[test]
fn two_features_same_fr() {
    let lowered = check_case("two-features-same-fr");
    let addresses: Vec<String> = lowered
        .documents
        .iter()
        .flat_map(|document| {
            document
                .units
                .iter()
                .map(|unit| address(&document.path, &unit.id))
        })
        .collect();
    assert_eq!(
        addresses,
        vec![
            "spec://org.acme/shop/speckit/001-cart/spec#FR-001".to_string(),
            "spec://org.acme/shop/speckit/002-checkout/spec#FR-001".to_string(),
        ]
    );
    let changes: Vec<&str> = lowered
        .changes
        .iter()
        .map(|change| change.name.as_str())
        .collect();
    assert_eq!(changes, vec!["001-cart", "002-checkout"]);
}

#[test]
fn continuation_lines() {
    let lowered = check_case("continuation-lines");
    assert_eq!(lowered.documents.len(), 1);
}

#[test]
fn fenced_decoy() {
    let lowered = check_case("fenced-decoy");
    let units: Vec<&str> = lowered.documents[0]
        .units
        .iter()
        .map(|unit| unit.id.as_str())
        .collect();
    assert_eq!(units, vec!["FR-001"]);
    assert!(lowered.changes[0].questions.is_empty());
}

#[test]
fn task_story_label() {
    let lowered = check_case("task-story-label");
    let change = &lowered.changes[0];
    let items: Vec<_> = change
        .work_items
        .iter()
        .map(|item| {
            let serves: Vec<_> = item
                .serves
                .iter()
                .map(|unit| address(&unit.document, unit.id.as_deref().unwrap_or_default()))
                .collect();
            (
                item.id.as_str(),
                item.group.as_deref(),
                item.parallel,
                serves,
                item.checked,
                item.line,
            )
        })
        .collect();
    let phase_3 = Some("Phase 3: User Story 1 - Stay signed in (Priority: P1)");
    let phase_4 = Some("Phase 4: User Story 2 - Sign out everywhere (Priority: P2)");
    assert_eq!(
        items,
        vec![
            ("work-t001", None, false, vec![], false, 3),
            (
                "work-t010",
                phase_3,
                true,
                vec!["spec://org.acme/shop/speckit/005-remember/spec#US1".to_string()],
                false,
                7
            ),
            (
                "work-t011",
                phase_3,
                false,
                vec!["spec://org.acme/shop/speckit/005-remember/spec#US7".to_string()],
                false,
                8
            ),
            (
                "work-t012",
                phase_4,
                false,
                vec!["spec://org.acme/shop/speckit/005-remember/spec#US2".to_string()],
                true,
                12
            ),
        ]
    );
    assert!(
        change
            .work_items
            .iter()
            .all(|item| item.source == "specs/005-remember/tasks.md")
    );
    assert!(change.questions.is_empty());
}

#[test]
fn unfilled_template() {
    let lowered = check_case("unfilled-template");
    assert_eq!(lowered.documents.len(), 1);
    assert_eq!(lowered.changes.len(), 1);
    let change = &lowered.changes[0];
    assert_eq!(change.name, "001-template");
    let questions: Vec<_> = change
        .questions
        .iter()
        .map(|question| {
            let about = question
                .about
                .id
                .as_deref()
                .map(|id| address(&question.about.document, id));
            (
                question.id.as_str(),
                question.text.as_str(),
                question.state == QuestionState::Open,
                about,
                question.line,
            )
        })
        .collect();
    assert_eq!(
        questions,
        vec![
            (
                "q-1",
                "auth method not specified - email/password, SSO, OAuth?",
                true,
                Some("spec://org.acme/shop/speckit/001-template/spec#FR-006".to_string()),
                98,
            ),
            (
                "q-2",
                "retention period not specified",
                true,
                Some("spec://org.acme/shop/speckit/001-template/spec#FR-007".to_string()),
                99,
            ),
        ]
    );
    assert!(change.work_items.is_empty());
}
