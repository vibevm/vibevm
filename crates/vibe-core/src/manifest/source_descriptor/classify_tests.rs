//! Dialect rows classify no file (PROP-081 #DIALECT-ROW-DOES-NOT-CLASSIFY, #MOUNT-IS-NOT-A-SOURCE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY");

use super::*;

const PACKAGE: &str = "name = 'demo'\ngroup = 'org.example'\nkind = 'flow'\nversion = '1.1.0'\n";

fn dialect_toml(directory: &str, mount: &str) -> String {
    format!(
        "[[sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = '{mount}'\n"
    )
}

fn row_toml(directory: &str, media: &str, interpretation: &str, role: &str) -> String {
    format!(
        "[[sources]]\ndirectory = '{directory}'\nmedia = '{media}'\ninterpretation = '{interpretation}'\nrole = '{role}'\nloading = 'scan'\n"
    )
}

fn package(rows: &str) -> PackageMeta {
    toml::from_str(&format!("{PACKAGE}{rows}")).unwrap()
}

#[test]
fn select_source_rows_skips_dialect_rows() {
    let meta = package(&format!(
        "{}{}",
        dialect_toml("openspec", "openspec"),
        row_toml("openspec", "text/markdown", "commonmark", "documentation")
    ));
    assert!(matches!(
        meta.select_source("openspec/specs/session/spec.md").unwrap(),
        SelectedSource::Descriptor { declaration_index: 1, descriptor, .. }
            if descriptor.interpretation() == SourceInterpretation::Commonmark
    ));
    let only = package(&dialect_toml(".", "speckit"));
    for file in [
        "specs/007-x/spec.md",
        "README.md",
        "vibevm/vibespecs/common/A.xml",
    ] {
        assert!(
            matches!(
                only.select_source(file).unwrap(),
                SelectedSource::Unclassified { .. }
            ),
            "{file}"
        );
    }
}

#[test]
fn a_file_of_a_mount_directory_is_unclassified() {
    let meta = package(&format!(
        "{}{}",
        row_toml("vibevm/vibespecs", "application/xml", "vibe-spec", "spec"),
        dialect_toml("openspec", "openspec")
    ));
    for file in [
        "vibevm/vibespecs/openspec/session.xml",
        "vibevm/vibespecs/openspec/LOWERED.toml",
    ] {
        assert!(
            matches!(
                meta.select_source(file).unwrap(),
                SelectedSource::Unclassified { .. }
            ),
            "{file}"
        );
    }
    for file in [
        "vibevm/vibespecs/common/A.xml",
        "vibevm/vibespecs/openspec-old/A.xml",
    ] {
        assert!(
            matches!(
                meta.select_source(file).unwrap(),
                SelectedSource::Descriptor {
                    declaration_index: 0,
                    ..
                }
            ),
            "{file}"
        );
    }
    let rows = meta.sources.as_deref().unwrap();
    assert!(in_mount_directory(rows, "vibevm/vibespecs/openspec"));
    assert!(in_mount_directory(
        rows,
        "vibevm/vibespecs/openspec/a/b.xml"
    ));
    assert!(!in_mount_directory(
        rows,
        "vibevm/vibespecs/openspec-old/a.xml"
    ));
}

#[test]
fn dialect_rows_alone_keep_the_legacy_package_policy() {
    assert!(!package(&dialect_toml("openspec", "openspec")).has_explicit_source_policy());
    assert!(
        package(&format!(
            "{}{}",
            dialect_toml("openspec", "openspec"),
            row_toml("docs", "application/octet-stream", "opaque", "resource")
        ))
        .has_explicit_source_policy()
    );
    assert!(package("sources = []\n").has_explicit_source_policy());
    assert!(
        package(&format!(
            "source_exports = []\n{}",
            dialect_toml("openspec", "openspec")
        ))
        .has_explicit_source_policy()
    );
    assert!(!package("").has_explicit_source_policy());
    assert!(sources_opt_in(&[]));
}

#[test]
fn dialect_rows_lists_the_rows_of_the_node_in_manifest_order() {
    let manifest = crate::manifest::Manifest::parse_str(&format!(
        "[package]\n{PACKAGE}{}{}{}",
        dialect_toml("openspec", "openspec").replace("[[sources]]", "[[package.sources]]"),
        row_toml("docs", "application/octet-stream", "opaque", "resource")
            .replace("[[sources]]", "[[package.sources]]"),
        dialect_toml(".", "speckit").replace("[[sources]]", "[[package.sources]]")
    ))
    .unwrap();
    let listed: Vec<(&str, &str)> = dialect_rows(&manifest)
        .iter()
        .map(|(row, source)| (row.selector().path(), source.mount.as_str()))
        .collect();
    assert_eq!(listed, vec![("openspec", "openspec"), (".", "speckit")]);
    let project = crate::manifest::Manifest::parse_str(&format!(
        "[project]\nname = 'demo'\nversion = '1.0.0'\n{}",
        dialect_toml("openspec", "openspec").replace("[[sources]]", "[[project.sources]]")
    ))
    .unwrap();
    assert_eq!(dialect_rows(&project).len(), 1);
}
