//! The `unit_links` cell: link-missing and link-void findings (PROP-078 ##UNITS-REPORT-RELATION-STATE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

use std::fs;
use std::path::Path;

use super::UnitLinksCheck;
use crate::test_support::opts;
use crate::{Check, CheckId, CheckReport, Severity};

const SESSION: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Remember title=\"Remember\" kind=\"req\" key=\"Remember me\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Removed\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo#Rule\"/>\n",
    "    <p>The system SHALL remember a session.</p>\n",
    "  </Remember>\n",
    "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
    "    <p>The system SHALL keep a session live.</p>\n",
    "  </Live>\n",
    "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
    "    <status stage=\"spec\" state=\"void\" ref=\"#Live\"/>\n",
    "  </Renamed>\n",
    "  <Removed title=\"Removed\" key=\"Removed\">\n",
    "    <status stage=\"spec\" state=\"void\"/>\n",
    "  </Removed>\n",
    "</spec>\n",
);

fn write(root: &Path, manifest: &str, session: Option<&str>) {
    fs::write(root.join("vibe.toml"), manifest).unwrap();
    if let Some(text) = session {
        let path = root
            .join(vibe_core::layout::current_specs_root())
            .join("common/SESSION.xml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

const GROUPED: &str = "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n";
const UNGROUPED: &str = "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n";
const A: &str = "spec://org.example/demo/common/SESSION#";

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED"
)]
fn missing_and_void_relations_are_findings() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), GROUPED, Some(SESSION));
    let mut report = CheckReport::default();
    UnitLinksCheck.run(root.path(), &opts(), &mut report);
    assert_link_findings(&report, "common/SESSION.xml");
}

fn assert_link_findings(report: &CheckReport, source: &str) {
    let expected = [
        (
            Severity::Warning,
            format!(
                "link-void: unit `{A}Remember` has a `refines` relation to `{A}Renamed`, which is a tombstone; its heir is `{A}Live`"
            ),
        ),
        (
            Severity::Warning,
            format!(
                "link-void: unit `{A}Remember` has a `references` relation to `{A}Removed`, which is a tombstone without an heir"
            ),
        ),
        (
            Severity::Error,
            format!(
                "link-missing: unit `{A}Remember` has a `references` relation to `{A}Absent`, which resolves to no unit and no fact"
            ),
        ),
    ];
    assert_eq!(report.findings.len(), expected.len());
    let document = vibe_core::layout::current_specs_root().join(source);
    for (finding, (severity, message)) in report.findings.iter().zip(expected) {
        assert_eq!(finding.check, CheckId::UnitLinks);
        assert_eq!(finding.path.as_ref(), Some(&document));
        assert_eq!(finding.line, None);
        assert!(finding.fix.is_none());
        assert_eq!(finding.severity, severity);
        assert_eq!(finding.message, message);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#UNIT-LINKS-PARITY")]
fn specdoc5_link_check_twins() {
    let xml_root = tempfile::tempdir().unwrap();
    write(xml_root.path(), GROUPED, Some(SESSION));
    let mut xml_report = CheckReport::default();
    UnitLinksCheck.run(xml_root.path(), &opts(), &mut xml_report);
    assert_link_findings(&xml_report, "common/SESSION.xml");

    let md_root = tempfile::tempdir().unwrap();
    write(md_root.path(), GROUPED, None);
    let markdown = vibe_specdoc::to_markdown(&vibe_specdoc::from_xml(SESSION).unwrap());
    for expected in [
        "@status:spec/void ref=\"#Live\"",
        "@status:spec/void",
        "@relates:references spec://org.example/demo/common/SESSION#Absent",
    ] {
        assert!(
            markdown.lines().any(|line| line == expected),
            "missing line: {expected}"
        );
    }
    let path = md_root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("common/SESSION.md");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, markdown).unwrap();
    let mut md_report = CheckReport::default();
    UnitLinksCheck.run(md_root.path(), &opts(), &mut md_report);
    assert_link_findings(&md_report, "common/SESSION.md");
}

#[test]
fn a_tree_without_addressable_units_is_silent() {
    let root = tempfile::tempdir().unwrap();
    let mut report = CheckReport::default();
    UnitLinksCheck.run(root.path(), &opts(), &mut report);
    assert!(report.findings.is_empty());
    write(root.path(), UNGROUPED, Some(SESSION));
    UnitLinksCheck.run(root.path(), &opts(), &mut report);
    assert!(report.findings.is_empty());
}
