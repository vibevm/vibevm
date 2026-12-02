//! The recipe speckit/1.4 is registered, finds the features of a source tree
//! and reports the files of its area it does not lower (PROP-083 section 2).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#FEATURE-DISCOVERY");

use vibe_dialect::{
    AreaPath, Diagnostic, Lowered, RecipeId, Severity, SourceFile, SourceTree, Space, area, recipe,
    recipes,
};

const TREE: &[(&str, &[u8])] = &[
    ("README.md", b"# Project\n"),
    ("src/main.rs", b"fn main() {}\n"),
    (
        ".specify/feature.json",
        b"{\"feature_directory\": \"specs/010-b\"}\n",
    ),
    (".specify/init-options.json", b"{}\n"),
    (
        ".specify/memory/constitution.md",
        b"\xff\xfe# Constitution\n",
    ),
    ("specs/README.md", b"# Specs\n"),
    ("specs/010-b/spec.md", b"# Feature Specification: B\n"),
    ("specs/002-a/plan.md", b"# Plan\n"),
    ("specs/002-a/Plan.md", b"# Plan\n"),
    ("specs/002-a/contracts/api.yaml", b"openapi: 3.0.0\n"),
    ("specs/002-a/notes.md", b"\xc3\x28\n"),
    ("specs/002-a/_draft.md", b"# Draft\n"),
    ("specs/002-a/PROP-001-x.md", b"# X\n"),
    ("specs/003-c/openapi.yaml", b"x: 1\n"),
    ("specs/caf\u{e9}/spec.md", b"# Cafe\n"),
    ("specs/.hidden/spec.md", b"# Hidden\n"),
];

fn lower(files: &[(&str, &[u8])]) -> Lowered {
    let tree = SourceTree {
        files: files
            .iter()
            .map(|(path, bytes)| SourceFile {
                path: (*path).to_string(),
                bytes: bytes.to_vec(),
            })
            .collect(),
    };
    recipe("speckit", "1.4")
        .expect("speckit/1.4 is registered")
        .lower(&tree)
}

fn reported(severity: Severity, file: &str, message: &str) -> Diagnostic {
    Diagnostic {
        severity,
        code: "unsupported-construct",
        message: message.to_string(),
        file: Some(file.to_string()),
        start_line: None,
        end_line: None,
        address: None,
        fix: None,
    }
}

#[test]
fn speckit_1_4_is_registered_with_its_area() {
    let speckit = recipe("speckit", "1.4").expect("speckit/1.4 is registered");
    let id = RecipeId {
        dialect: "speckit",
        edition: "1.4",
        revision: 1,
    };
    assert_eq!(speckit.id(), id);
    assert_eq!(speckit.id().to_string(), "speckit/1.4#1");
    assert!(recipes().contains(&id));
    assert_eq!(
        area("speckit", "1.4"),
        Some(
            &[
                AreaPath::Under("specs"),
                AreaPath::File(".specify/memory/constitution.md")
            ][..]
        )
    );
    assert!(recipe("speckit", "1.4.0").is_none());
    assert_eq!(lower(&[]), Lowered::default());
}

#[test]
fn every_feature_with_a_valid_name_gives_one_change() {
    let lowered = lower(TREE);
    let changes: Vec<(&str, Space, &str)> = lowered
        .changes
        .iter()
        .map(|change| {
            (
                change.name.as_str(),
                change.space,
                change.directory.as_str(),
            )
        })
        .collect();
    assert_eq!(
        changes,
        vec![
            ("002-a", Space::Change, "specs/002-a"),
            ("003-c", Space::Change, "specs/003-c"),
            ("010-b", Space::Change, "specs/010-b"),
        ]
    );
    assert!(lowered.changes.iter().all(|change| change.roles.is_empty()));
}

#[test]
fn files_of_the_area_that_are_not_lowered_are_reported() {
    assert_eq!(
        lower(TREE).diagnostics,
        vec![
            reported(
                Severity::Error,
                ".specify/memory/constitution.md",
                "file `.specify/memory/constitution.md` is not valid UTF-8; it is not lowered"
            ),
            reported(
                Severity::Info,
                "specs/.hidden/spec.md",
                "file `specs/.hidden/spec.md` lies in `specs/.hidden`, whose name is outside `[0-9A-Za-z][0-9A-Za-z_-]*`; it is not lowered"
            ),
            reported(
                Severity::Warning,
                "specs/002-a/PROP-001-x.md",
                "file `specs/002-a/PROP-001-x.md` gives the document path `002-a/PROP-001-x`, which PROP-079 does not admit; it is not lowered"
            ),
            reported(
                Severity::Warning,
                "specs/002-a/_draft.md",
                "file `specs/002-a/_draft.md` gives the document path `002-a/_draft`, which PROP-079 does not admit; it is not lowered"
            ),
            reported(
                Severity::Info,
                "specs/002-a/contracts/api.yaml",
                "file `specs/002-a/contracts/api.yaml` is not Markdown; it is not lowered"
            ),
            reported(
                Severity::Error,
                "specs/002-a/notes.md",
                "file `specs/002-a/notes.md` is not valid UTF-8; it is not lowered"
            ),
            reported(
                Severity::Error,
                "specs/002-a/plan.md",
                "file `specs/002-a/plan.md` gives the document path `002-a/plan`, which equals `002-a/Plan` of file `specs/002-a/Plan.md` when letter case is ignored; it is not lowered"
            ),
            reported(
                Severity::Info,
                "specs/003-c/openapi.yaml",
                "file `specs/003-c/openapi.yaml` is not Markdown; it is not lowered"
            ),
            reported(
                Severity::Info,
                "specs/README.md",
                "file `specs/README.md` lies directly in `specs/` and belongs to no feature; it is not lowered"
            ),
            reported(
                Severity::Info,
                "specs/caf\u{e9}/spec.md",
                "file `specs/caf\u{e9}/spec.md` lies in `specs/caf\u{e9}`, whose name is outside `[0-9A-Za-z][0-9A-Za-z_-]*`; it is not lowered"
            ),
        ]
    );
}

#[test]
fn lowering_does_not_depend_on_the_order_of_the_files() {
    let mut reversed: Vec<(&str, &[u8])> = TREE.to_vec();
    reversed.reverse();
    assert_eq!(lower(TREE), lower(&reversed));
}
