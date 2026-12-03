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
    findings_at(manifest, "common/A.xml", xml)
}

fn findings_at(manifest: &str, file: &str, body: Option<&str>) -> Vec<Finding> {
    let root = tempfile::tempdir().unwrap();
    if let Some(body) = body {
        let file = root.path().join("vibevm/vibespecs").join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }
    check_at(root.path(), manifest)
}

fn check_at(root: &Path, manifest: &str) -> Vec<Finding> {
    fs::write(root.join("vibe.toml"), manifest).unwrap();
    let opts = CheckOptions {
        now_unix_utc: Some(1_750_000_000),
        ..Default::default()
    };
    check_project(root, &opts)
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
    assert_warning(&found);
    let declared =
        format!("{PACKAGE}{DIALECT_ROW}\n[compatibility]\nmin_vibe_version = '1.0.14'\n");
    assert!(findings(&declared, None).is_empty());
}

fn assert_warning(found: &[Finding]) {
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].message, MESSAGE);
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
}

#[test]
fn specdoc5_package_min_version() {
    let file = "common/A.md";
    for body in [
        "## R {#R label=\"a:b\"}\n",
        "## R {#R}\n@relates:serves spec://org.acme/session-policy/common/A#R\n",
    ] {
        assert_warning(&findings_at(PACKAGE, file, Some(body)));
        let compatible = format!("{PACKAGE}\n[compatibility]\nmin_vibe_version = '1.0.14'\n");
        assert!(findings_at(&compatible, file, Some(body)).is_empty());
    }
    for body in [
        "## R {#R}\n",
        "## R {#R kind=req}\n## Bad {#B kind=unknown}\n",
    ] {
        assert!(findings_at(PACKAGE, file, Some(body)).is_empty());
    }
}

#[test]
fn specdoc5_package_min_version_uses_selected_media() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("vibevm/vibespecs");
    fs::create_dir_all(dir.join("common")).unwrap();
    let body = "## R {#R kind=req}\n";
    for path in ["common/native.data", "common/example.md", "decoy.md"] {
        fs::write(dir.join(path), body).unwrap();
    }
    let native = "\n[[package.sources]]\ndirectory='vibevm/vibespecs/common'\nmedia='text/markdown'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n";
    let ordinary = "\n[[package.sources]]\nfile='vibevm/vibespecs/common/example.md'\nmedia='text/markdown'\ninterpretation='commonmark'\nrole='documentation'\nloading='scan'\n";
    let mixed = format!("{PACKAGE}{native}{ordinary}");
    assert_warning(&check_at(root.path(), &mixed));
    assert!(check_at(root.path(), &format!("{PACKAGE}{ordinary}")).is_empty());
    assert!(check_at(root.path(), &format!("{PACKAGE}sources=[]\n")).is_empty());
    fs::write(dir.join("common/native.data"), "## R {#R}\n").unwrap();
    assert!(check_at(root.path(), &mixed).is_empty());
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
