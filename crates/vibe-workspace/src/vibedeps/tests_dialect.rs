//! A dialect row lowers into the slot on every materialisation route (PROP-081 §6).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING");

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use vibe_core::manifest::SpecFormat;
use vibe_core::{ContentHash, Group};
use vibe_dialect::{SourceFile, SourceTree};

use super::*;

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const DIALECT_ROW: &str = "\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

const NATIVE_ROW: &str = "\n[[package.sources]]\nfile = 'vibevm/vibespecs/common/A.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n";

fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A package source with the OpenSpec fixture; `extra` is appended to its manifest.
fn source(extra: &str) -> TempDir {
    let source = TempDir::new().unwrap();
    write(
        source.path(),
        "vibe.toml",
        format!("[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n{DIALECT_ROW}{extra}").as_bytes(),
    );
    write(
        source.path(),
        "openspec/specs/session/spec.md",
        SPEC.as_bytes(),
    );
    source
}

fn materialise(
    workspace: &Path,
    source: &Path,
    format: SpecFormat,
) -> Result<PathBuf, crate::WorkspaceError> {
    let group = Group::parse("org.acme").unwrap();
    let version = semver::Version::parse("1.0.0").unwrap();
    let hash = ContentHash::parse(
        "sha256:1111111111111111111111111111111111111111111111111111111111111111",
    )
    .unwrap();
    materialise_with_spec_format(
        workspace,
        &group,
        "session-policy",
        &version,
        source,
        CopyMode::Copy,
        format,
        &hash,
    )?;
    Ok(slot_abs_path(workspace, &group, "session-policy", &version))
}

fn derived() -> Vec<vibe_dialect::RenderedFile> {
    let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap();
    let tree = SourceTree {
        files: vec![SourceFile {
            path: "specs/session/spec.md".to_string(),
            bytes: SPEC.as_bytes().to_vec(),
        }],
    };
    vibe_dialect::render_tree(recipe.id(), "openspec", &tree, &recipe.lower(&tree))
}

/// (path, source, disposition) of every record row.
fn rows(slot: &Path) -> Vec<(String, Option<String>, Option<SlotFileDisposition>)> {
    read_slot_record(slot)
        .unwrap()
        .files
        .into_iter()
        .map(|row| (row.path, row.source, row.disposition))
        .collect()
}

fn lowered_rows() -> Vec<(String, Option<String>, Option<SlotFileDisposition>)> {
    vec![
        (
            "vibevm/vibespecs/openspec/LOWERED.toml".into(),
            Some("openspec".into()),
            Some(SlotFileDisposition::Converted),
        ),
        (
            "vibevm/vibespecs/openspec/session.xml".into(),
            Some("openspec/specs/session/spec.md".into()),
            Some(SlotFileDisposition::Converted),
        ),
    ]
}

fn assert_tree(slot: &Path) {
    let derived = derived();
    assert_eq!(
        fs::read(slot.join("vibevm/vibespecs/openspec/LOWERED.toml")).unwrap(),
        derived[0].bytes
    );
    assert_eq!(
        fs::read(slot.join("vibevm/vibespecs/openspec/session.xml")).unwrap(),
        derived[1].bytes
    );
    assert_eq!(
        fs::read(slot.join("openspec/specs/session/spec.md")).unwrap(),
        SPEC.as_bytes()
    );
}

#[test]
fn a_mixed_slot_holds_the_lowered_tree_and_its_rows() {
    let workspace = TempDir::new().unwrap();
    let source = source("");
    let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
    assert_tree(&slot);
    // Record rows are sorted by path; `vibe.toml` sorts before `vibevm/…`.
    let mut expected = vec![("openspec/specs/session/spec.md".to_string(), None, None)];
    expected.push(("vibe.toml".to_string(), None, None));
    expected.extend(lowered_rows());
    assert_eq!(rows(&slot), expected);
}

#[test]
fn an_xml_slot_records_the_lowered_tree_as_converted_rows() {
    let workspace = TempDir::new().unwrap();
    let source = source("");
    let slot = materialise(workspace.path(), source.path(), SpecFormat::Xml).unwrap();
    assert_tree(&slot);
    let actual = rows(&slot);
    assert!(actual.contains(&(
        "openspec/specs/session/spec.md".to_string(),
        Some("openspec/specs/session/spec.md".to_string()),
        Some(SlotFileDisposition::Copied)
    )));
    for row in lowered_rows() {
        assert!(actual.contains(&row), "{row:?}");
    }
}

#[test]
fn a_declared_package_lowers_beside_its_native_sources() {
    let workspace = TempDir::new().unwrap();
    let source = source(NATIVE_ROW);
    write(
        source.path(),
        "vibevm/vibespecs/common/A.xml",
        b"<spec xmlns=\"https://vibevm.org/spec/1\"/>\n",
    );
    let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
    assert_tree(&slot);
    assert!(slot.join("vibevm/vibespecs/common/A.xml").is_file());
    let actual = rows(&slot);
    for row in lowered_rows() {
        assert!(actual.contains(&row), "{row:?}");
    }
    assert!(actual.contains(&("vibevm/vibespecs/common/A.xml".to_string(), None, None)));
}

#[test]
fn specdoc5_markdown_dialect_slot() {
    const A_XML: &str = "vibevm/vibespecs/common/A.xml";
    const A_MD: &str = "vibevm/vibespecs/common/A.md";
    const NATIVE: &str = r#"<spec xmlns="https://vibevm.org/spec/1"><A title="A" kind="req" label="a:b c:d"><status stage="spec" state="done"/><relates verb="serves" ref="spec://org.acme/session-policy/common/A#A"/></A></spec>"#;
    let pivot = vibe_specdoc::from_xml(NATIVE).unwrap();
    for extra in ["", NATIVE_ROW] {
        let source = source(extra);
        write(source.path(), A_XML, NATIVE.as_bytes());
        let xml_root = TempDir::new().unwrap();
        let md_root = TempDir::new().unwrap();
        let xml = materialise(xml_root.path(), source.path(), SpecFormat::Xml).unwrap();
        let md = materialise(md_root.path(), source.path(), SpecFormat::Markdown).unwrap();
        for slot in [&xml, &md] {
            assert_tree(slot);
            let actual = rows(slot);
            for row in lowered_rows() {
                assert!(actual.contains(&row), "{row:?}");
            }
            let dialect = "openspec/specs/session/spec.md";
            assert!(actual.contains(&(
                dialect.into(),
                Some(dialect.into()),
                Some(SlotFileDisposition::Copied)
            )));
            assert!(!slot.join("vibevm/vibespecs/openspec/session.md").exists());
        }
        let manifest = "vibevm/vibespecs/openspec/LOWERED.toml";
        for path in [manifest, "vibevm/vibespecs/openspec/session.xml"] {
            assert_eq!(
                fs::read(md.join(path)).unwrap(),
                fs::read(xml.join(path)).unwrap()
            );
        }
        assert!(
            fs::read_to_string(md.join(manifest))
                .unwrap()
                .lines()
                .any(|line| line == r#"converter_recipe = "specdoc/5""#)
        );
        assert!(rows(&md).contains(&(
            A_MD.into(),
            Some(A_XML.into()),
            Some(SlotFileDisposition::Converted)
        )));
        let markdown = fs::read_to_string(md.join(A_MD)).unwrap();
        assert_eq!(vibe_specdoc::from_markdown(&markdown).unwrap(), pivot);
        assert!(!md.join(A_XML).exists());
        assert_eq!(
            fs::read(source.path().join(A_XML)).unwrap(),
            NATIVE.as_bytes()
        );
        assert!(!source.path().join(A_MD).exists());
    }
}

#[test]
fn a_carried_mirror_is_never_copied() {
    let workspace = TempDir::new().unwrap();
    let source = source("");
    write(
        source.path(),
        "vibevm/vibespecs/openspec/LOWERED.toml",
        b"schema = 1\nrecipe = \"openspec/2.2#99\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \"openspec\"\n",
    );
    write(
        source.path(),
        "vibevm/vibespecs/openspec/stale.xml",
        b"<spec/>",
    );
    let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
    assert_tree(&slot);
    assert!(!slot.join("vibevm/vibespecs/openspec/stale.xml").exists());
    let other = TempDir::new().unwrap();
    let markdown = materialise(other.path(), source.path(), SpecFormat::Markdown).unwrap();
    assert_tree(&markdown);
    assert!(
        !markdown
            .join("vibevm/vibespecs/openspec/stale.xml")
            .exists()
    );
}

fn replace_in(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{text}");
    fs::write(path, text.replace(from, to)).unwrap();
}

#[test]
fn currency_follows_the_recipe_the_converter_and_the_directory() {
    let workspace = TempDir::new().unwrap();
    let source = source("");
    let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
    let tree = slot.join("vibevm/vibespecs/openspec/LOWERED.toml");
    let current = fs::read_to_string(&tree).unwrap();
    assert!(lowered_trees_are_current(&slot));
    assert!(format_is_current(&slot, SpecFormat::Mixed));
    let converter = format!("converter_recipe = \"{}\"", vibe_specdoc::CONVERTER_RECIPE);
    for (from, to) in [
        (
            "recipe = \"openspec/2.2#1\"",
            "recipe = \"openspec/2.2#99\"",
        ),
        (converter.as_str(), "converter_recipe = \"specdoc/0\""),
        (
            "source_directory = \"openspec\"",
            "source_directory = \"other\"",
        ),
    ] {
        replace_in(&tree, from, to);
        assert!(!lowered_trees_are_current(&slot), "{to}");
        assert!(!format_is_current(&slot, SpecFormat::Mixed), "{to}");
        fs::write(&tree, &current).unwrap();
    }
    assert!(lowered_trees_are_current(&slot));
    fs::remove_file(&tree).unwrap();
    assert!(!lowered_trees_are_current(&slot));
}

#[test]
fn currency_of_slots_without_a_readable_dialect_row() {
    let slot = TempDir::new().unwrap();
    assert!(lowered_trees_are_current(slot.path()));
    write(
        slot.path(),
        "vibe.toml",
        b"[package]\nname = 'plain'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n",
    );
    assert!(lowered_trees_are_current(slot.path()));
    write(slot.path(), "vibe.toml", b"[broken");
    assert!(!lowered_trees_are_current(slot.path()));
    let unread = format!(
        "[package]\nname = 'x'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n{}",
        DIALECT_ROW.replace("'2.2'", "'9.9'")
    );
    write(slot.path(), "vibe.toml", unread.as_bytes());
    assert!(!lowered_trees_are_current(slot.path()));
}
