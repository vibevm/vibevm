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

const COORDINATE: &str = "org.example/demo";
const PREFIX: &str = "spec://org.example/demo/common/DOC#";
const TWIN_MD: &str = r#"## Rule {#R kind=req key="Rule" label="a:b" label="c:d"}
@status:spec/done
@relates:refines spec://org.example/demo/common/DOC#P

@fact:F A clause.

### Example {#S kind=scenario}

## Principle {#P kind=principle}
"#;

// None selects the legacy host; either declared route includes the same
// native-looking CommonMark decoy. All three read fresh, single-form roots.
const ROUTES: [Option<SourceKind>; 3] = [None, Some(SourceKind::Host), Some(SourceKind::Package)];

fn observe_twin(
    route: Option<SourceKind>,
    extension: &str,
    text: &str,
) -> (Vec<crate::AuthoredFact>, Vec<AuthoredUnit>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let doc = spec_rel(&format!("common/DOC.{extension}"));
    let table = if route == Some(SourceKind::Package) {
        "package"
    } else {
        "project"
    };
    let mut manifest = format!("[{table}]\ngroup='org.example'\nname='demo'\nversion='1.0.0'\n");
    if table == "package" {
        manifest.push_str("kind='flow'\n");
    }
    let mut witnesses = vec![crate::SourceFileWitness::of(&doc, text.as_bytes())];
    if route.is_some() {
        let decoy = spec_rel("common/NOTES.md");
        let media = if extension == "xml" {
            "application/xml"
        } else {
            "text/markdown"
        };
        for (path, media, interpretation, role) in [
            (&doc, media, "vibe-spec", "spec"),
            (&decoy, "text/markdown", "commonmark", "documentation"),
        ] {
            manifest.push_str(&format!("[[{table}.sources]]\nfile='{path}'\nmedia='{media}'\ninterpretation='{interpretation}'\nrole='{role}'\nloading='explicit'\n"));
        }
        write_spec(root, &decoy, TWIN_MD);
        witnesses.push(crate::SourceFileWitness::of(decoy, TWIN_MD.as_bytes()));
    }
    write_spec(root, "vibe.toml", &manifest);
    write_spec(root, &doc, text);
    match observe_authored_source(root, COORDINATE, route.unwrap_or(SourceKind::Host)).unwrap() {
        AuthoredSourceObservation::Available {
            facts,
            units,
            documents,
            diagnostics,
        } => {
            assert_eq!(documents, witnesses, "{route:?} {doc}");
            assert!(diagnostics.is_empty());
            assert!(
                units
                    .iter()
                    .all(|u| u.document == doc && u.origin.is_none())
            );
            (facts, units)
        }
        AuthoredSourceObservation::Invalid { issue, .. } => panic!("{route:?} {doc}: {issue:?}"),
    }
}

#[test]
fn specdoc5_native_observation_twins() {
    let model = vibe_specdoc::from_markdown(TWIN_MD).unwrap();
    let xml = vibe_specdoc::to_xml(&model);
    let rule = &model.sections[0];
    for route in ROUTES {
        for (ext, text) in [("md", TWIN_MD), ("xml", xml.as_str())] {
            let (facts, units) = observe_twin(route, ext, text);
            let expected = ["F", "P", "R"].map(|id| format!("{PREFIX}{id}"));
            assert_eq!(
                facts.iter().map(|f| &f.address).collect::<Vec<_>>(),
                expected.each_ref()
            );
            assert_eq!(facts[0].status, None);
            assert_eq!(facts[1].status, None);
            assert_eq!(
                facts[2].status,
                Some(crate::FactStatus::parse("spec/done").unwrap())
            );
            assert!(facts.iter().all(|f| f.requirements.is_none()));

            let expected = ["P", "R", "S"].map(|id| format!("{PREFIX}{id}"));
            assert_eq!(
                units.iter().map(|u| &u.address).collect::<Vec<_>>(),
                expected.each_ref()
            );
            let doc = spec_rel(&format!("common/DOC.{ext}"));
            for (id, kind, section) in [
                ("R", UnitKind::Req, rule),
                ("P", UnitKind::Principle, &model.sections[1]),
                ("S", UnitKind::Scenario, &rule.sections[0]),
            ] {
                let unit = find(&units, COORDINATE, &doc, id);
                assert_eq!(unit.kind, Some(kind));
                assert_eq!(unit.digest, vibe_specdoc::unit_digest(section));
                assert_eq!(unit.key.as_deref(), (id == "R").then_some("Rule"));
                assert_eq!(unit.label.as_deref(), (id == "R").then_some("a:b"));
                assert_eq!(unit.parent.as_ref(), (id == "S").then_some(&expected[1]));
                if id == "R" {
                    let [relation] = unit.relations.as_slice() else {
                        panic!("expected one refines relation")
                    };
                    assert_eq!(relation.verb.as_str(), "refines");
                    assert_eq!(relation.target, expected[0]);
                } else {
                    assert!(unit.relations.is_empty());
                }
            }
        }
    }
}

#[test]
fn specdoc5_native_observation_twins_literal_heading_and_xml_id() {
    let xml = r#"<spec xmlns="https://vibevm.org/spec/1"><R title="Rule" kind="req"><p>## Fake {#Fake}</p></R></spec>"#;
    let md = "## Rule {#R kind=req}\n\n\\## Fake {#Fake}\n";
    let digest = vibe_specdoc::unit_digest(&vibe_specdoc::from_xml(xml).unwrap().sections[0]);
    let generic =
        r#"<spec xmlns="https://vibevm.org/spec/1"><section id="R kind=req" title="Rule"/></spec>"#;
    let generic_digest =
        vibe_specdoc::unit_digest(&vibe_specdoc::from_xml(generic).unwrap().sections[0]);
    for route in ROUTES {
        for (ext, text) in [("md", md), ("xml", xml)] {
            let (facts, units) = observe_twin(route, ext, text);
            let [fact] = facts.as_slice() else {
                panic!("unexpected facts: {facts:?}")
            };
            let [unit] = units.as_slice() else {
                panic!("unexpected units: {units:?}")
            };
            assert_eq!(fact.address, format!("{PREFIX}R"));
            assert_eq!(unit.address, fact.address);
            assert_eq!(unit.kind, Some(UnitKind::Req));
            assert_eq!(unit.digest, digest);
        }
        let (facts, units) = observe_twin(route, "xml", generic);
        assert!(facts.is_empty());
        let [unit] = units.as_slice() else {
            panic!("unexpected units: {units:?}")
        };
        assert_eq!(unit.address, format!("{PREFIX}R kind=req"));
        assert_eq!(unit.kind, None);
        assert_eq!(unit.digest, generic_digest);
    }
}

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
