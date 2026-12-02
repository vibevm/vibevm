//! The recipe contract, the area of an edition, the source tree and the registry (PROP-081 §1, §2).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT");

use vibe_core::manifest::change::{ChangeDocumentRole, OperationClass};
use vibe_dialect::{
    AreaPath, LoweredChange, LoweredOperation, LoweredQuestion, LoweredWorkItem, QuestionState,
    RecipeId, RoleFile, SourceFile, Space, UnitRef, area, in_area, may_enter, recipe, recipes,
    source_tree,
};

const OPENSPEC_AREA: &[AreaPath] = &[AreaPath::All];
const SPECKIT_AREA: &[AreaPath] = &[
    AreaPath::Under("specs"),
    AreaPath::File(".specify/memory/constitution.md"),
];

fn file(path: &str) -> SourceFile {
    SourceFile {
        path: path.to_string(),
        bytes: path.as_bytes().to_vec(),
    }
}

#[test]
fn recipe_ids_and_spaces_spell_their_wire_forms() {
    let id = RecipeId {
        dialect: "openspec",
        edition: "2.2",
        revision: 1,
    };
    assert_eq!(id.to_string(), "openspec/2.2#1");
    assert_eq!(
        [Space::Baseline, Space::Change, Space::Closed].map(Space::as_str),
        ["baseline", "change", "closed"]
    );
}

#[test]
fn the_area_decides_which_paths_a_walk_reads() {
    for (path, expected) in [
        ("specs/session/spec.md", true),
        ("README.md", true),
        ("x/node_modules/y.md", true),
        ("vibevm/vibespecs/a.xml", false),
        ("node_modules/a/b.md", false),
        ("target/x.md", false),
        (".vibe/x", false),
        ("a/.git/config", false),
    ] {
        assert_eq!(in_area(OPENSPEC_AREA, path), expected, "{path}");
    }
    for (path, expected) in [
        ("specs/007-x/spec.md", true),
        (".specify/memory/constitution.md", true),
        (".specify/memory/other.md", false),
        ("README.md", false),
        ("src/main.rs", false),
    ] {
        assert_eq!(in_area(SPECKIT_AREA, path), expected, "{path}");
    }
    for (directory, expected) in [
        ("specs", true),
        ("specs/007-x", true),
        (".specify", true),
        (".specify/memory", true),
        (".specify/templates", false),
        ("src", false),
        ("vibevm", false),
        (".git", false),
        ("specs/.git", false),
    ] {
        assert_eq!(may_enter(SPECKIT_AREA, directory), expected, "{directory}");
    }
    for (directory, expected) in [
        ("a/b", true),
        ("x/target", true),
        ("vibevm", false),
        ("target", false),
        ("a/.git", false),
    ] {
        assert_eq!(may_enter(OPENSPEC_AREA, directory), expected, "{directory}");
    }
}

#[test]
fn source_tree_keeps_the_area_files_of_the_declared_directory_sorted() {
    let rows: Vec<vibe_core::manifest::SourceDescriptor> = vec![
        serde_json::from_value(serde_json::json!({
            "directory": "vibevm/vibespecs", "media": "text/markdown",
            "interpretation": "dialect", "role": "spec", "loading": "scan",
            "dialect": "openspec", "edition": "2.2", "mount": "openspec"
        }))
        .unwrap(),
    ];
    let tree = source_tree(
        "vibevm/vibespecs",
        OPENSPEC_AREA,
        &rows,
        vec![
            file("vibevm/vibespecs/openspec/session.xml"),
            file("vibevm/vibespecs/specs/b/spec.md"),
            file("vibevm/vibespecs/specs/a/spec.md"),
            file("vibevm/vibespecs/specs/a/spec.md"),
            file("vibevm/vibespecs/boot/STATIC.xml"),
            file("README.md"),
        ],
    );
    let paths: Vec<&str> = tree.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["specs/a/spec.md", "specs/b/spec.md"]);
    assert_eq!(
        tree.files[0].bytes,
        b"vibevm/vibespecs/specs/a/spec.md".to_vec()
    );
    let root = source_tree(
        ".",
        SPECKIT_AREA,
        &[],
        vec![
            file("specs/007-x/spec.md"),
            file(".specify/memory/constitution.md"),
            file("src/main.rs"),
            file("vibevm/vibespecs/speckit/LOWERED.toml"),
        ],
    );
    let paths: Vec<&str> = root.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [".specify/memory/constitution.md", "specs/007-x/spec.md"]
    );
}

#[test]
fn the_registry_answers_only_for_its_editions() {
    assert!(recipe("openspec", "9.9").is_none());
    assert!(recipe("unknown", "1.0").is_none());
    assert!(area("unknown", "1.0").is_none());
    let ids = recipes();
    let mut sorted = ids.clone();
    sorted.sort_by(|a, b| (a.dialect, a.edition).cmp(&(b.dialect, b.edition)));
    assert_eq!(ids, sorted);
    for id in ids {
        assert_eq!(
            recipe(id.dialect, id.edition).map(|found| found.id()),
            Some(id)
        );
        assert!(area(id.dialect, id.edition).is_some());
    }
}

#[test]
fn a_lowered_change_carries_every_change_type() {
    let about = UnitRef {
        document: "example/doc".to_string(),
        id: Some("Unit".to_string()),
    };
    let change = LoweredChange {
        name: "example-change".to_string(),
        space: Space::Change,
        directory: "changes/example-change".to_string(),
        operations: vec![LoweredOperation {
            id: "op-1".to_string(),
            class: OperationClass::Add,
            document: "example/doc".to_string(),
            target: "Unit".to_string(),
            parent: None,
            base: Some("absent".to_string()),
            to_key: None,
            reason: None,
            heir: None,
            payload: Some(vibe_specdoc::doc::Section::default()),
            source: "changes/example-change/doc.md".to_string(),
            start_line: 1,
            end_line: 2,
        }],
        questions: vec![LoweredQuestion {
            id: "q-1".to_string(),
            text: "Which limit?".to_string(),
            state: QuestionState::Open,
            answer: None,
            session: None,
            about: about.clone(),
            source: "changes/example-change/doc.md".to_string(),
            line: 3,
        }],
        work_items: vec![LoweredWorkItem {
            id: "work-t001".to_string(),
            group: None,
            parallel: false,
            serves: vec![about],
            checked: false,
            source: "changes/example-change/tasks.md".to_string(),
            line: 1,
        }],
        roles: vec![RoleFile {
            path: "changes/example-change/proposal.md".to_string(),
            role: ChangeDocumentRole::Intent,
        }],
    };
    assert_eq!(change.clone(), change);
    assert_eq!(change.operations[0].class, OperationClass::Add);
    assert_ne!(QuestionState::Open, QuestionState::Answered);
}
