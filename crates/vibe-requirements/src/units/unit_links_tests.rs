//! The project's own relations with their states, for `vibe check` (PROP-078 ##UNITS-REPORT-RELATION-STATE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

use std::fs;
use std::path::{Path, PathBuf};

use crate::tests_query::{project, write_lock};
use crate::units::{UnitLink, UnitsQueryError, unit_links};

const SESSION: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Remember title=\"Remember\" kind=\"req\" key=\"Remember me\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Session_timeout\"/>\n",
    "    <p>The system SHALL remember a session.</p>\n",
    "  </Remember>\n",
    "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
    "    <p>The system SHALL keep a session live.</p>\n",
    "  </Live>\n",
    "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
    "    <status stage=\"spec\" state=\"void\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
    "  </Renamed>\n",
    "</spec>\n",
);

const OPENED: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Opened title=\"Opened\">\n",
    "    <relates verb=\"serves\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
    "    <p>Plain text of an open change.</p>\n",
    "  </Opened>\n",
    "</spec>\n",
);

const FOLDED: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Folded title=\"Folded\" kind=\"req\">\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
    "    <p>The system SHALL fold a session.</p>\n",
    "  </Folded>\n",
    "</spec>\n",
);

const POLICY: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Session_timeout title=\"Session timeout\" kind=\"req\" key=\"Session timeout\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Gone\"/>\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "  </Session_timeout>\n",
    "</spec>\n",
);

const HOST: &str = "spec://org.example/demo/common/SESSION#";
const OPEN: &str = "chg-0123456789abcdef0123456789abcdef";
const CLOSED: &str = "chg-ffffffffffffffffffffffffffffffff";

fn write(base: &Path, rel: &str, body: &str) {
    let path = base.join(vibe_core::layout::current_specs_root()).join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn slot(root: &Path) -> PathBuf {
    let group = vibe_core::Group::parse("org.example").unwrap();
    vibe_workspace::vibedeps::slot_abs_path(root, &group, "pkg", &"1.0.0".parse().unwrap())
}

fn document(rel: &str) -> String {
    vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(rel))
}

fn link(
    unit: String,
    rel: &str,
    verb: &'static str,
    target: String,
    state: &'static str,
    heir: Option<String>,
) -> UnitLink {
    UnitLink {
        unit,
        document: document(rel),
        line: None,
        verb,
        target,
        state,
        heir,
    }
}

const OPENSPEC_MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.example\"\n",
    "name = \"demo\"\n",
    "version = \"0.1.0\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \"openspec\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"openspec\"\n",
    "edition = \"2.2\"\n",
    "mount = \"openspec\"\n",
);

/// A capability spec whose requirement (header on line 9) states one relation.
const CAPABILITY: &str = concat!(
    "# Session\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sessions keep a user signed in between requests and end when the user is away.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 15 minutes without activity.\n",
    "**References**: spec://org.example/demo/common/SESSION#Gone\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 15 minutes\n",
    "- **THEN** the session is closed\n",
);

fn fixture() -> tempfile::TempDir {
    let root = project("# Rules\n\n@fact:A a.\n");
    write(root.path(), "common/SESSION.xml", SESSION);
    write(
        root.path(),
        &format!("changes/{OPEN}/payload/op-1.xml"),
        OPENED,
    );
    write(
        root.path(),
        &format!("changes/{CLOSED}/payload/op-1.xml"),
        FOLDED,
    );
    write(
        root.path(),
        &format!("changes/{CLOSED}/closure.toml"),
        "schema = 1\n",
    );
    write_lock(root.path(), false);
    write(&slot(root.path()), "common/POLICY.xml", POLICY);
    root
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
fn the_project_relations_come_with_their_states() {
    assert_eq!(
        unit_links(fixture().path(), None).unwrap(),
        vec![
            link(
                format!("spec://org.example/demo/changes/{OPEN}/payload/op-1#Opened"),
                &format!("changes/{OPEN}/payload/op-1.xml"),
                "serves",
                format!("{HOST}Renamed"),
                "void",
                Some(format!("{HOST}Live"))
            ),
            link(
                format!("{HOST}Remember"),
                "common/SESSION.xml",
                "refines",
                format!("{HOST}Live"),
                "resolved",
                None
            ),
            link(
                format!("{HOST}Remember"),
                "common/SESSION.xml",
                "refines",
                format!("{HOST}Renamed"),
                "void",
                Some(format!("{HOST}Live"))
            ),
            link(
                format!("{HOST}Remember"),
                "common/SESSION.xml",
                "references",
                format!("{HOST}Absent"),
                "missing",
                None
            ),
            link(
                format!("{HOST}Remember"),
                "common/SESSION.xml",
                "refines",
                "spec://org.example/pkg/common/POLICY#Session_timeout".to_string(),
                "resolved",
                None
            ),
        ]
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
fn a_dialect_unit_is_shown_at_its_file_and_first_line() {
    let root = project("# Rules\n\n@fact:A a.\n");
    fs::write(root.path().join("vibe.toml"), OPENSPEC_MANIFEST).unwrap();
    let file = "openspec/specs/session/spec.md";
    let path = root.path().join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, CAPABILITY).unwrap();
    assert_eq!(
        unit_links(root.path(), None).unwrap(),
        vec![UnitLink {
            unit: "spec://org.example/demo/openspec/session#Idle_timeout".into(),
            document: file.into(),
            line: Some(9),
            verb: "references",
            target: format!("{HOST}Gone"),
            state: "missing",
            heir: None,
        }]
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
)]
fn a_project_without_a_group_is_refused() {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    )
    .unwrap();
    assert!(matches!(
        unit_links(root.path(), None),
        Err(UnitsQueryError::Query(_))
    ));
}
