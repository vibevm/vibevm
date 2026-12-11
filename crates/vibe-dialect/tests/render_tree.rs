//! The files of a lowered tree (PROP-081 #LOWERED-TREE, #LOWERED-MANIFEST).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE");

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};
use vibe_dialect::{
    Lowered, LoweredDocument, LoweredManifest, RecipeId, SourceFile, SourceTree, Space, UnitOrigin,
    render_tree,
};
use vibe_specdoc::doc::{Section, SpecDoc};

const ID: RecipeId = RecipeId {
    dialect: "example",
    edition: "1.0",
    revision: 3,
};

fn doc(id: &str) -> SpecDoc {
    SpecDoc {
        sections: vec![Section {
            id: Some(id.to_string()),
            title: id.to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn document(path: &str, source: &str, unit: &str, attrs: &[(&str, &str)]) -> LoweredDocument {
    LoweredDocument {
        fact_origins: Vec::new(),
        path: path.to_string(),
        space: Space::Baseline,
        change: None,
        source: source.to_string(),
        doc: doc(unit),
        units: vec![UnitOrigin {
            id: unit.to_string(),
            start_line: 1,
            end_line: 2,
            attrs: attrs
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect::<BTreeMap<_, _>>(),
        }],
    }
}

fn input() -> SourceTree {
    SourceTree {
        files: vec![
            SourceFile {
                path: "specs/a/spec.md".to_string(),
                bytes: b"# A\n".to_vec(),
            },
            SourceFile {
                path: "specs/b/spec.md".to_string(),
                bytes: b"# B\n".to_vec(),
            },
        ],
    }
}

fn lowered() -> Lowered {
    Lowered {
        documents: vec![
            document("b", "specs/b/spec.md", "Second", &[]),
            document("a/x", "specs/a/spec.md", "First", &[("priority", "P1")]),
        ],
        changes: Vec::new(),
        diagnostics: Vec::new(),
    }
}

fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{:x}", Sha256::digest(bytes))
}

#[test]
fn the_tree_holds_the_manifest_and_one_xml_file_per_document() {
    let files = render_tree(ID, "openspec", &input(), &lowered());
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["LOWERED.toml", "a/x.xml", "b.xml"]);
    assert_eq!(
        files[1].bytes,
        vibe_specdoc::to_xml(&doc("First")).into_bytes()
    );
    assert_eq!(
        files[2].bytes,
        vibe_specdoc::to_xml(&doc("Second")).into_bytes()
    );
    let manifest = LoweredManifest::parse(std::str::from_utf8(&files[0].bytes).unwrap()).unwrap();
    assert_eq!(manifest.recipe, "example/1.0#3");
    assert_eq!(manifest.converter_recipe, vibe_specdoc::CONVERTER_RECIPE);
    assert_eq!(manifest.source_directory, "openspec");
    let documents: Vec<(&str, &str)> = manifest
        .documents
        .iter()
        .map(|d| (d.path.as_str(), d.source.as_str()))
        .collect();
    assert_eq!(
        documents,
        [("a/x", "specs/a/spec.md"), ("b", "specs/b/spec.md")]
    );
    assert_eq!(manifest.documents[0].source_sha256, sha256(b"# A\n"));
    assert_eq!(manifest.documents[0].output_sha256, sha256(&files[1].bytes));
    assert_eq!(manifest.documents[1].output_sha256, sha256(&files[2].bytes));
}

#[test]
fn attrs_stay_in_the_manifest_and_out_of_the_document() {
    let files = render_tree(ID, "openspec", &input(), &lowered());
    let manifest = String::from_utf8(files[0].bytes.clone()).unwrap();
    assert!(
        manifest.contains("attrs = { priority = \"P1\" }\n"),
        "{manifest}"
    );
    assert!(
        !String::from_utf8(files[1].bytes.clone())
            .unwrap()
            .contains("priority")
    );
}

#[test]
fn two_renderings_are_byte_identical_and_an_empty_lowering_has_only_the_manifest() {
    assert_eq!(
        render_tree(ID, "openspec", &input(), &lowered()),
        render_tree(ID, "openspec", &input(), &lowered())
    );
    let empty = render_tree(ID, ".", &SourceTree::default(), &Lowered::default());
    assert_eq!(empty.len(), 1);
    assert_eq!(
        String::from_utf8(empty[0].bytes.clone()).unwrap(),
        format!(
            "schema = 1\nrecipe = \"example/1.0#3\"\nconverter_recipe = \"{}\"\nsource_directory = \".\"\n",
            vibe_specdoc::CONVERTER_RECIPE
        )
    );
}
