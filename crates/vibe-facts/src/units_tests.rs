//! Units of one document and their native space (PROP-078 §3, §7).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DEFINITION");

use crate::scan_tests::spec_rel;
use crate::{AuthoredUnit, UnitSpace, assign_native_spaces, collect_units, native_unit_space};
use vibe_specdoc::doc::{Relation, RelationVerb, UnitKind};

const DOC: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"doc\">Doc</title>\n",
    "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\" label=\"openspec:requirement\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.acme/policy/common/SESSION#IDLE-LIMIT\"/>\n",
    "    <p>The system SHALL end an idle session.</p>\n",
    "    <Notes title=\"Notes\">\n",
    "      <Kept title=\"Kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
    "        <p>WHEN a request arrives THEN the session stays open.</p>\n",
    "      </Kept>\n",
    "    </Notes>\n",
    "  </Idle>\n",
    "  <section title=\"No id\">\n",
    "    <Least title=\"Least\" kind=\"principle\">\n",
    "      <p>Grant only what a task needs.</p>\n",
    "    </Least>\n",
    "  </section>\n",
    "</spec>\n",
);

const PREFIX: &str = "spec://org.example/demo/common/DOC#";
const CHANGE: &str = "chg-0123456789abcdef0123456789abcdef";

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DEFINITION")]
fn every_section_with_an_id_is_a_unit_with_its_nearest_kinded_parent() {
    let doc = vibe_specdoc::from_xml(DOC).unwrap();
    let document = "vibevm/vibespecs/common/DOC.xml";
    let units: Vec<AuthoredUnit> = collect_units(&doc, PREFIX, document);
    let idle = format!("{PREFIX}Idle");
    let expected = [
        (
            "Idle",
            Some(UnitKind::Req),
            Some("Idle timeout"),
            Some("openspec:requirement"),
            None,
        ),
        ("Notes", None, None, None, Some(idle.as_str())),
        (
            "Kept",
            Some(UnitKind::Scenario),
            Some("Active session is kept"),
            None,
            Some(idle.as_str()),
        ),
        ("Least", Some(UnitKind::Principle), None, None, None),
    ];
    assert_eq!(units.len(), expected.len());
    for (unit, (id, kind, key, label, parent)) in units.iter().zip(expected) {
        assert_eq!(unit.address, format!("{PREFIX}{id}"));
        assert_eq!(unit.kind, kind);
        assert_eq!(unit.key.as_deref(), key);
        assert_eq!(unit.label.as_deref(), label);
        assert_eq!(unit.parent.as_deref(), parent);
        assert_eq!(unit.space, UnitSpace::Baseline);
        assert_eq!(unit.document, document);
    }
    assert_eq!(
        units[0].relations,
        [Relation {
            verb: RelationVerb::Refines,
            target: "spec://org.acme/policy/common/SESSION#IDLE-LIMIT".into()
        }]
    );
    assert!(units[1..].iter().all(|u| u.relations.is_empty()));
    assert_eq!(units[0].digest, vibe_specdoc::unit_digest(&doc.sections[0]));
    assert_eq!(
        units[2].digest,
        vibe_specdoc::unit_digest(&doc.sections[0].sections[0].sections[0])
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#NATIVE-UNIT-SPACE")]
fn the_native_space_follows_the_changes_directory() {
    let in_change = spec_rel(&format!("changes/{CHANGE}/payload/op-1.xml"));
    let closure = spec_rel(&format!("changes/{CHANGE}/closure.toml"));
    for doc in [
        spec_rel("common/DOC.xml"),
        spec_rel("changes/README.xml"),
        "README.xml".into(),
    ] {
        assert_eq!(
            native_unit_space(&doc, |_| panic!("baseline documents have no closure path")),
            UnitSpace::Baseline
        );
    }
    assert_eq!(native_unit_space(&in_change, |_| false), UnitSpace::Change);
    assert_eq!(
        native_unit_space(&in_change, |path| path == closure),
        UnitSpace::Closed
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#NATIVE-UNIT-SPACE")]
fn assign_native_spaces_gives_every_unit_its_documents_space() {
    let in_change = spec_rel(&format!("changes/{CHANGE}/payload/op-1.xml"));
    let mut units = collect_units(&vibe_specdoc::from_xml(DOC).unwrap(), PREFIX, &in_change);
    assert_eq!(units.len(), 4);
    assign_native_spaces(&mut units, |_| false);
    assert!(units.iter().all(|u| u.space == UnitSpace::Change));
    assign_native_spaces(&mut units, |_| true);
    assert!(units.iter().all(|u| u.space == UnitSpace::Closed));
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-SPACES")]
fn space_spellings_are_closed() {
    assert_eq!(
        UnitSpace::ALL
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>(),
        ["baseline", "change", "closed"]
    );
    for &space in UnitSpace::ALL {
        assert_eq!(UnitSpace::parse(space.as_str()), Some(space));
    }
    assert_eq!(UnitSpace::parse("Baseline"), None);
}
