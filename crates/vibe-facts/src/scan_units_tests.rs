//! Units ride the source scan on every route (PROP-078 ##KINDED-SECTIONS-READ-XML-DIRECTLY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#KINDED-SECTIONS-READ-XML-DIRECTLY");

use crate::scan_tests::{spec_rel, write_spec};
use crate::{
    AuthoredSourceObservation, AuthoredUnit, SourceKind, UnitSpace, address_prefix,
    observe_authored_source,
};
use std::path::Path;
use vibe_specdoc::UnitKind;

const DOC: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"doc\">Doc</title>\n",
    "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <p>The system SHALL end an idle session.</p>\n",
    "    <Kept title=\"Kept\" kind=\"scenario\">\n",
    "      <p>WHEN a request arrives THEN the session stays open.</p>\n",
    "    </Kept>\n",
    "  </Idle>\n",
    "</spec>\n",
);

const OPEN_PAYLOAD: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Opened title=\"Opened\" kind=\"req\">\n",
    "    <p>The system SHALL keep a session open.</p>\n",
    "  </Opened>\n",
    "</spec>\n",
);

const CLOSED_PAYLOAD: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Folded title=\"Folded\" kind=\"req\">\n",
    "    <p>The system SHALL fold a session.</p>\n",
    "  </Folded>\n",
    "</spec>\n",
);

const NOTES: &str = "# Notes {#notes}\n\n## Plain {#plain}\n\nText.\n";
const OPEN: &str = "chg-0123456789abcdef0123456789abcdef";
const CLOSED: &str = "chg-ffffffffffffffffffffffffffffffff";

fn units(root: &Path, coordinate: &str, kind: SourceKind) -> Vec<AuthoredUnit> {
    match observe_authored_source(root, coordinate, kind).unwrap() {
        AuthoredSourceObservation::Available { units, .. } => units,
        AuthoredSourceObservation::Invalid { issue, .. } => panic!("{}", issue.message),
    }
}

fn find<'a>(
    units: &'a [AuthoredUnit],
    coordinate: &str,
    document: &str,
    id: &str,
) -> &'a AuthoredUnit {
    let address = format!("{}{id}", address_prefix(coordinate, document).unwrap());
    units
        .iter()
        .find(|unit| unit.address == address)
        .unwrap_or_else(|| panic!("missing unit {address}"))
}

#[test]
fn the_legacy_scan_carries_units_with_their_space() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coordinate = "org.example/demo";
    write_spec(
        root,
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='demo'\nversion='0.1.0'\n",
    );
    let doc = spec_rel("common/DOC.xml");
    let open = spec_rel(&format!("changes/{OPEN}/payload/op-1.xml"));
    let closed = spec_rel(&format!("changes/{CLOSED}/payload/op-1.xml"));
    let notes = spec_rel("common/NOTES.md");
    write_spec(root, &doc, DOC);
    write_spec(root, &open, OPEN_PAYLOAD);
    write_spec(root, &closed, CLOSED_PAYLOAD);
    write_spec(
        root,
        &spec_rel(&format!("changes/{CLOSED}/closure.toml")),
        "schema = 1\n",
    );
    write_spec(root, &notes, NOTES);
    let observed = units(root, coordinate, SourceKind::Host);
    assert!(
        observed
            .windows(2)
            .all(|pair| pair[0].address <= pair[1].address)
    );
    let idle = find(&observed, coordinate, &doc, "Idle");
    assert_eq!(idle.kind, Some(UnitKind::Req));
    assert_eq!(idle.space, UnitSpace::Baseline);
    assert_eq!(
        find(&observed, coordinate, &doc, "Kept").parent.as_ref(),
        Some(&idle.address)
    );
    assert_eq!(
        find(&observed, coordinate, &open, "Opened").space,
        UnitSpace::Change
    );
    assert_eq!(
        find(&observed, coordinate, &closed, "Folded").space,
        UnitSpace::Closed
    );
    let plain = find(&observed, coordinate, &notes, "plain");
    assert_eq!(plain.kind, None);
    assert_eq!(plain.space, UnitSpace::Baseline);
}

#[test]
fn specdoc5_legacy_xml_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coordinate = "org.example/demo";
    write_spec(
        root,
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='demo'\nversion='0.1.0'\n",
    );
    let doc = spec_rel("common/DOC.xml");
    let prefix = address_prefix(coordinate, &doc).unwrap();
    let idle = format!("{prefix}Idle");
    let kept = format!("{prefix}Kept");
    let fake_heading = DOC.replace("The system SHALL end an idle session.", "## Fake {#Fake}");
    for xml in [DOC, &fake_heading] {
        write_spec(root, &doc, xml);
        let (facts, units) =
            match observe_authored_source(root, coordinate, SourceKind::Host).unwrap() {
                AuthoredSourceObservation::Available { facts, units, .. } => (facts, units),
                AuthoredSourceObservation::Invalid { issue, .. } => panic!("{issue:?}"),
            };
        let [row] = facts.as_slice() else {
            panic!("unexpected facts: {facts:?}")
        };
        assert_eq!(row.address, idle);
        let [parent, child] = units.as_slice() else {
            panic!("unexpected units: {units:?}")
        };
        assert_eq!(parent.address, idle);
        assert_eq!(parent.kind, Some(UnitKind::Req));
        let native = vibe_specdoc::from_xml(xml).unwrap();
        assert_eq!(
            parent.digest,
            vibe_specdoc::unit_digest(&native.sections[0])
        );
        assert_eq!(child.address, kept);
        assert_eq!(child.parent.as_ref(), Some(&idle));
    }
}

#[test]
fn specdoc5_report_first_label() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coordinate = "org.example/demo";
    write_spec(
        root,
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='demo'\nversion='0.1.0'\n",
    );
    let doc = spec_rel("common/DOC.xml");
    write_spec(
        root,
        &doc,
        r#"<spec xmlns="https://vibevm.org/spec/1">
  <A title="A" kind="req" label="a:b c:d a:b"/>
  <B title="B" kind="req"/>
</spec>"#,
    );
    let observed = units(root, coordinate, SourceKind::Host);
    assert_eq!(
        find(&observed, coordinate, &doc, "A").label.as_deref(),
        Some("a:b")
    );
    assert_eq!(find(&observed, coordinate, &doc, "B").label, None);
}

#[test]
fn the_declared_host_scan_carries_units() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let doc = "spec/DOC.xml";
    let coordinate = "org.example/demo";
    write_spec(
        root,
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='demo'\nversion='1.0.0'\n[[project.sources]]\nfile='spec/DOC.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n",
    );
    write_spec(root, doc, DOC);
    let observed = units(root, coordinate, SourceKind::Host);
    assert_eq!(observed.len(), 2);
    for id in ["Idle", "Kept"] {
        assert_eq!(
            find(&observed, coordinate, doc, id).space,
            UnitSpace::Baseline
        );
    }
}

#[test]
fn the_declared_package_scan_carries_units_with_their_space() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coordinate = "org.example/pkg";
    let doc = spec_rel("common/DOC.xml");
    let folded = spec_rel(&format!("changes/{CLOSED}/payload/op-1.xml"));
    write_spec(
        root,
        "vibe.toml",
        &format!(
            "[package]\ngroup='org.example'\nname='pkg'\nversion='1.0.0'\nkind='flow'\n[[package.sources]]\nfile='{doc}'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n[[package.sources]]\nfile='{folded}'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n"
        ),
    );
    write_spec(root, &doc, DOC);
    write_spec(root, &folded, CLOSED_PAYLOAD);
    write_spec(
        root,
        &spec_rel(&format!("changes/{CLOSED}/closure.toml")),
        "schema = 1\n",
    );
    let observed = units(root, coordinate, SourceKind::Package);
    assert_eq!(
        find(&observed, coordinate, &doc, "Idle").space,
        UnitSpace::Baseline
    );
    assert_eq!(
        find(&observed, coordinate, &folded, "Folded").space,
        UnitSpace::Closed
    );
}
