//! A polyglot package declares min_vibe_version (PROP-081 #POLYGLOT-PACKAGES-DECLARE-MIN-VERSION).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION"
);

use std::fs;
use std::path::Path;

use vibe_check::{CheckId, CheckOptions, Finding, Severity, check_project};

const MESSAGE: &str = "this package uses dialect sources or unit attributes but declares no [compatibility] min_vibe_version; released vibe versions before the first polyglot release refuse it";
const PACKAGE: &str =
    "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n";
const DIALECT_ROW: &str = "\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

fn findings(manifest: &str, xml: Option<&str>) -> Vec<Finding> {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("vibe.toml"), manifest).unwrap();
    if let Some(xml) = xml {
        let file = root.path().join("vibevm/vibespecs/common/A.xml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, xml).unwrap();
    }
    let opts = CheckOptions {
        now_unix_utc: Some(1_750_000_000),
        ..Default::default()
    };
    check_project(root.path(), &opts)
        .findings
        .into_iter()
        .filter(|finding| finding.check == CheckId::ManifestValidity && finding.message == MESSAGE)
        .collect()
}

fn kinded() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">A</title>\n  <section id=\"Idle\" title=\"Idle\" kind=\"req\">\n    <p>The system SHALL end a session.</p>\n  </section>\n</spec>\n"
}

#[test]
fn a_package_with_a_dialect_row_and_no_min_version_is_warned() {
    let found = findings(&format!("{PACKAGE}{DIALECT_ROW}"), None);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(found[0].path.as_deref(), Some(Path::new("vibe.toml")));
    assert_eq!(
        found[0].field.as_deref(),
        Some("compatibility.min_vibe_version")
    );
    assert_eq!(
        found[0].fix.as_deref(),
        Some(
            "set [compatibility] min_vibe_version to the first vibe release that reads these constructs"
        )
    );
    let declared =
        format!("{PACKAGE}{DIALECT_ROW}\n[compatibility]\nmin_vibe_version = '1.0.14'\n");
    assert!(findings(&declared, None).is_empty());
}

#[test]
fn unit_attributes_in_a_spec_document_count_like_a_dialect_row() {
    assert_eq!(findings(PACKAGE, Some(kinded())).len(), 1);
    let plain = kinded().replace(" kind=\"req\"", "");
    assert!(findings(PACKAGE, Some(&plain)).is_empty());
}

#[test]
fn a_project_is_never_warned() {
    let project = format!(
        "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{}",
        DIALECT_ROW.replace("[[package.sources]]", "[[project.sources]]")
    );
    assert!(findings(&project, Some(kinded())).is_empty());
}
