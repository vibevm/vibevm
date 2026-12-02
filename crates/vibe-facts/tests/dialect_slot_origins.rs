//! A slot's lowered trees give their units the space and origin of their
//! LOWERED.toml (PROP-081 #UNITS-FROM-DIALECT-SOURCES, #LOWERED-MANIFEST).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES");

use std::fs;
use std::path::Path;

use vibe_dialect::diagnostic::LOWERED_STALE;
use vibe_dialect::{Diagnostic, Severity, SourceFile, SourceTree, recipe, render_tree};
use vibe_facts::{
    AuthoredSourceObservation, AuthoredUnit, DialectOrigin, SourceKind, UnitSpace,
    observe_authored_source,
};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const MANIFEST: &str = "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

const TREE: &str = "vibevm/vibespecs/openspec/LOWERED.toml";
const SCENARIO: &str =
    "spec://org.acme/session-policy/openspec/session#Idle_timeout-s-Active_session_is_kept";

fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A slot as materialisation leaves it: the dialect file and the lowered tree
/// that `render_tree` gives for it.
fn slot() -> tempfile::TempDir {
    let slot = tempfile::tempdir().unwrap();
    write(slot.path(), "vibe.toml", MANIFEST.as_bytes());
    write(
        slot.path(),
        "openspec/specs/session/spec.md",
        SPEC.as_bytes(),
    );
    let input = SourceTree {
        files: vec![SourceFile {
            path: "specs/session/spec.md".into(),
            bytes: SPEC.as_bytes().to_vec(),
        }],
    };
    let recipe = recipe("openspec", "2.2").unwrap();
    let lowered = recipe.lower(&input);
    for file in render_tree(recipe.id(), "openspec", &input, &lowered) {
        write(
            slot.path(),
            &format!("vibevm/vibespecs/openspec/{}", file.path),
            &file.bytes,
        );
    }
    slot
}

fn edit_tree(slot: &Path, from: &str, to: &str) {
    let path = slot.join(TREE);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{text}");
    fs::write(path, text.replace(from, to)).unwrap();
}

fn observe(slot: &Path) -> (Vec<AuthoredUnit>, Vec<Diagnostic>, Vec<String>) {
    match observe_authored_source(slot, "org.acme/session-policy", SourceKind::Package).unwrap() {
        AuthoredSourceObservation::Available {
            units,
            diagnostics,
            documents,
            ..
        } => (
            units,
            diagnostics,
            documents.into_iter().map(|witness| witness.path).collect(),
        ),
        other => panic!("{other:?}"),
    }
}

fn unit<'a>(units: &'a [AuthoredUnit], address: &str) -> &'a AuthoredUnit {
    units
        .iter()
        .find(|unit| unit.address == address)
        .unwrap_or_else(|| panic!("{address}"))
}

#[test]
fn a_slot_tree_gives_its_units_their_origin_and_is_witnessed() {
    let slot = slot();
    let (units, diagnostics, witnessed) = observe(slot.path());
    let scenario = unit(&units, SCENARIO);
    assert_eq!(
        scenario.origin,
        Some(DialectOrigin {
            dialect: "openspec".into(),
            edition: "2.2".into(),
            file: "openspec/specs/session/spec.md".into(),
            start_line: 13,
            end_line: 16,
        })
    );
    assert_eq!(scenario.space, UnitSpace::Baseline);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(witnessed.iter().any(|path| path == TREE), "{witnessed:?}");
}

#[test]
fn the_space_of_a_slot_unit_is_the_space_of_its_document_row() {
    let slot = slot();
    edit_tree(
        slot.path(),
        "space = \"baseline\"",
        "space = \"change\"\nchange = \"add-remember-me\"",
    );
    let (units, diagnostics, _) = observe(slot.path());
    assert_eq!(unit(&units, SCENARIO).space, UnitSpace::Change);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn a_tree_of_another_recipe_is_read_as_it_is_with_one_warning() {
    let slot = slot();
    let current = recipe("openspec", "2.2").unwrap().id().to_string();
    edit_tree(
        slot.path(),
        &format!("recipe = \"{current}\""),
        "recipe = \"openspec/2.2#99\"",
    );
    let (units, diagnostics, _) = observe(slot.path());
    assert_eq!(
        diagnostics,
        vec![Diagnostic {
            severity: Severity::Warning,
            code: LOWERED_STALE,
            message: "the lowered tree `openspec` of `org.acme/session-policy` was produced by `openspec/2.2#99`; run `vibe install` to derive it again".to_string(),
            file: None,
            start_line: None,
            end_line: None,
            address: None,
            fix: None,
        }]
    );
    assert!(unit(&units, SCENARIO).origin.is_some());
}
