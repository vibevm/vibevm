//! Relation states of the units report: resolved, missing, void with the
//! heir (PROP-078 ##UNITS-REPORT-RELATION-STATE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

use std::fs;
use std::path::{Path, PathBuf};

use crate::tests_query::{project, write_lock};
use crate::units::{UnitRelation, UnitsContext, UnitsQuery, units_query};

const SESSION: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Remember title=\"Remember\" kind=\"req\" key=\"Remember me\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Removed\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
    "    <relates verb=\"supersedes\" ref=\"spec://org.example/demo/common/SESSION#OLD-LIMIT\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Idle_timeout\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Session_timeout\"/>\n",
    "    <p>The system SHALL remember a session.</p>\n",
    "  </Remember>\n",
    "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
    "    <p>The system SHALL keep a session live.</p>\n",
    "  </Live>\n",
    "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
    "    <status stage=\"spec\" state=\"void\" ref=\"#Live\"/>\n",
    "  </Renamed>\n",
    "  <Removed title=\"Removed\" key=\"Removed\">\n",
    "    <status stage=\"spec\" state=\"void\" comment=\"No longer needed.\"/>\n",
    "  </Removed>\n",
    "  <Notes title=\"Notes\">\n",
    "    <p><OLD-LIMIT fact=\"true\" status=\"spec/void\" ref=\"spec://org.example/demo/common/SESSION#Live\">Thirty minutes.</OLD-LIMIT></p>\n",
    "  </Notes>\n",
    "</spec>\n",
);

const POLICY: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"policy\">Policy</title>\n",
    "  <Session_timeout title=\"Session timeout\" kind=\"req\" key=\"Session timeout\">\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "  </Session_timeout>\n",
    "  <Idle_timeout title=\"Idle timeout\" key=\"Idle timeout\">\n",
    "    <status stage=\"spec\" state=\"void\" ref=\"#Session_timeout\"/>\n",
    "  </Idle_timeout>\n",
    "</spec>\n",
);

const HOST: &str = "spec://org.example/demo/common/SESSION#";
const PKG: &str = "spec://org.example/pkg/common/POLICY#";

fn write(base: &Path, rel: &str, body: &str) {
    let path = base.join(vibe_core::layout::current_specs_root()).join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn slot(root: &Path) -> PathBuf {
    let group = vibe_core::Group::parse("org.example").unwrap();
    vibe_workspace::vibedeps::slot_abs_path(root, &group, "pkg", &"1.0.0".parse().unwrap())
}

fn context(root: &Path) -> UnitsContext {
    UnitsContext {
        selected_root: root.to_path_buf(),
        observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
        materialized_format: None,
    }
}

fn relation(verb: &str, target: String, state: &str, heir: Option<String>) -> UnitRelation {
    UnitRelation {
        verb: verb.to_string(),
        target,
        state: state.to_string(),
        heir,
    }
}

fn fixture() -> tempfile::TempDir {
    let root = project("# Rules\n\n@fact:A a.\n");
    write(root.path(), "common/SESSION.xml", SESSION);
    write_lock(root.path(), false);
    write(&slot(root.path()), "common/POLICY.xml", POLICY);
    root
}

fn relations_of_remember(root: &Path) -> Vec<UnitRelation> {
    let report = units_query(&UnitsQuery::default(), &context(root)).unwrap();
    report
        .units
        .into_iter()
        .find(|unit| unit.address == format!("{HOST}Remember"))
        .expect("the unit Remember is listed")
        .relations
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
fn a_relation_to_a_tombstone_is_void_with_its_heir() {
    assert_eq!(
        relations_of_remember(fixture().path()),
        [
            relation("refines", format!("{HOST}Live"), "resolved", None),
            relation(
                "refines",
                format!("{HOST}Renamed"),
                "void",
                Some(format!("{HOST}Live"))
            ),
            relation("references", format!("{HOST}Removed"), "void", None),
            relation("references", format!("{HOST}Absent"), "missing", None),
            relation(
                "supersedes",
                format!("{HOST}OLD-LIMIT"),
                "void",
                Some(format!("{HOST}Live"))
            ),
            relation(
                "refines",
                format!("{PKG}Idle_timeout"),
                "void",
                Some(format!("{PKG}Session_timeout"))
            ),
            relation("refines", format!("{PKG}Session_timeout"), "resolved", None),
        ]
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
fn only_a_void_relation_with_a_ref_carries_heir() {
    let rows = serde_json::to_value(relations_of_remember(fixture().path())).unwrap();
    assert_eq!(rows[1]["heir"], format!("{HOST}Live"));
    assert_eq!(rows[4]["heir"], format!("{HOST}Live"));
    assert_eq!(rows[5]["heir"], format!("{PKG}Session_timeout"));
    for i in [0, 2, 3, 6] {
        assert!(rows[i].get("heir").is_none());
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
fn the_targets_of_an_unavailable_package_are_missing() {
    let root = fixture();
    let available = relations_of_remember(root.path());
    fs::remove_dir_all(slot(root.path())).unwrap();
    let missing = relations_of_remember(root.path());
    assert_eq!(missing[..5], available[..5]);
    assert_eq!(
        missing[5..],
        [
            relation("refines", format!("{PKG}Idle_timeout"), "missing", None),
            relation("refines", format!("{PKG}Session_timeout"), "missing", None),
        ]
    );
}
