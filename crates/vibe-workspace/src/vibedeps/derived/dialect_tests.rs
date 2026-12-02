//! The dialect step of slot materialisation (PROP-081 #SLOT-LOWERING, #CARRIED-MIRROR-UNTRUSTED).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING");

use std::collections::BTreeMap;
use std::path::Path;

use vibe_core::manifest::{Manifest, PackageMeta, SpecFormat};
use vibe_dialect::{SourceFile, SourceTree};

use super::dialect::{SlotLowering, lower_slot};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

fn package(directory: &str, edition: &str) -> PackageMeta {
    Manifest::parse_str(&format!(
        "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '{edition}'\nmount = 'openspec'\n"
    ))
    .unwrap()
    .package
    .unwrap()
}

/// The files `render_tree` gives for `SPEC` read from `specs/session/spec.md` of `directory`.
fn derived(directory: &str) -> Vec<vibe_dialect::RenderedFile> {
    let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap();
    let tree = SourceTree {
        files: vec![SourceFile {
            path: "specs/session/spec.md".to_string(),
            bytes: SPEC.as_bytes().to_vec(),
        }],
    };
    vibe_dialect::render_tree(recipe.id(), directory, &tree, &recipe.lower(&tree))
}

fn lower(
    package: &PackageMeta,
    format: SpecFormat,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<SlotLowering, crate::WorkspaceError> {
    let payload: Vec<String> = files.keys().cloned().collect();
    let read = |path: &str| {
        files
            .get(path)
            .cloned()
            .ok_or_else(|| crate::WorkspaceError::SpecMaterialization {
                path: path.into(),
                reason: "absent".to_string(),
            })
    };
    lower_slot(Path::new("/source"), package, format, &payload, &read)
}

fn payload(entries: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    entries
        .iter()
        .map(|(path, bytes)| (path.to_string(), bytes.to_vec()))
        .collect()
}

#[test]
fn lower_slot_renders_the_tree_of_each_dialect_row() {
    let files = payload(&[
        ("vibe.toml", b"manifest"),
        ("README.md", b"# Readme\n"),
        ("openspec/specs/session/spec.md", SPEC.as_bytes()),
    ]);
    let lowering = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files).unwrap();
    assert!(lowering.carried.is_empty());
    let rows: Vec<(&str, &str)> = lowering
        .outputs
        .iter()
        .map(|output| (output.path.as_str(), output.source.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("vibevm/vibespecs/openspec/LOWERED.toml", "openspec"),
            (
                "vibevm/vibespecs/openspec/session.xml",
                "openspec/specs/session/spec.md"
            ),
        ]
    );
    let expected = derived("openspec");
    assert_eq!(lowering.outputs[0].bytes, expected[0].bytes);
    assert_eq!(lowering.outputs[1].bytes, expected[1].bytes);
    let xml = String::from_utf8(lowering.outputs[1].bytes.clone()).unwrap();
    assert!(xml.contains("key=\"Idle timeout\""), "{xml}");
    let root = payload(&[
        ("vibe.toml", b"manifest"),
        ("specs/session/spec.md", SPEC.as_bytes()),
    ]);
    let at_root = lower(&package(".", "2.2"), SpecFormat::Xml, &root).unwrap();
    let sources: Vec<&str> = at_root
        .outputs
        .iter()
        .map(|output| output.source.as_str())
        .collect();
    assert_eq!(sources, ["vibe.toml", "specs/session/spec.md"]);
}

#[test]
fn a_carried_mirror_is_never_copied_and_a_current_one_must_match() {
    let derived = derived("openspec");
    let mut files = payload(&[
        ("vibe.toml", b"manifest"),
        ("openspec/specs/session/spec.md", SPEC.as_bytes()),
        ("vibevm/vibespecs/openspec/LOWERED.toml", &derived[0].bytes),
        ("vibevm/vibespecs/openspec/session.xml", &derived[1].bytes),
    ]);
    let lowering = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files).unwrap();
    assert_eq!(
        lowering
            .carried
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "vibevm/vibespecs/openspec/LOWERED.toml",
            "vibevm/vibespecs/openspec/session.xml"
        ]
    );
    files.insert(
        "vibevm/vibespecs/openspec/session.xml".to_string(),
        b"<spec/>".to_vec(),
    );
    let error = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("carried-mirror-mismatch: the package carries a lowered tree `vibevm/vibespecs/openspec` from the recipe `openspec/2.2#1` that differs from the tree this vibe derives, first at `vibevm/vibespecs/openspec/session.xml`; publish the package with a current mirror or without one"),
        "{error}"
    );
    let other = String::from_utf8(derived[0].bytes.clone())
        .unwrap()
        .replace("openspec/2.2#1", "openspec/2.2#99");
    files.insert(
        "vibevm/vibespecs/openspec/LOWERED.toml".to_string(),
        other.into_bytes(),
    );
    assert!(lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files).is_ok());
    files.remove("vibevm/vibespecs/openspec/LOWERED.toml");
    let error = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated"),
        "{error}"
    );
}

#[test]
fn an_unread_edition_and_a_markdown_slot_refuse() {
    let files = payload(&[("openspec/specs/session/spec.md", SPEC.as_bytes())]);
    let error = lower(&package("openspec", "9.9"), SpecFormat::Mixed, &files)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("unsupported-edition: the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read; `vibe dialect list` shows the editions it reads"),
        "{error}"
    );
    let error = lower(&package("openspec", "2.2"), SpecFormat::Markdown, &files)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("unsupported-target-format: the package `org.acme/session-policy` declares a dialect source, and a slot with spec_format = \"markdown\" cannot hold a lowered tree; use \"mixed\" or \"xml\""),
        "{error}"
    );
    let plain: PackageMeta = Manifest::parse_str(
        "[package]\nname = 'plain'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n",
    )
    .unwrap()
    .package
    .unwrap();
    let none = lower(&plain, SpecFormat::Markdown, &files).unwrap();
    assert!(none.carried.is_empty() && none.outputs.is_empty());
}
