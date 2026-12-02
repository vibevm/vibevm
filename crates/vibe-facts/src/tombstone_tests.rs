//! Tombstones of units and facts carry their heir (PROP-079 ##TOMBSTONE-IS-REPORTED-NOT-FOLLOWED).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED"
);

use crate::{Tombstone, authored_facts, collect_units};

const DOC: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"doc\">Doc</title>\n",
    "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
    "    <p>The system SHALL stay live.</p>\n",
    "  </Live>\n",
    "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
    "    <status stage=\"spec\" state=\"void\" ref=\"spec://org.example/demo/common/DOC#Live\"/>\n",
    "  </Renamed>\n",
    "  <Removed title=\"Removed\" key=\"Removed\">\n",
    "    <status stage=\"spec\" state=\"void\" comment=\"No longer needed.\"/>\n",
    "  </Removed>\n",
    "  <Moved title=\"Moved\" key=\"Moved\">\n",
    "    <status stage=\"spec\" state=\"void\" ref=\"#Live\"/>\n",
    "  </Moved>\n",
    "  <Done title=\"Done\" kind=\"req\" key=\"Done\">\n",
    "    <status stage=\"impl\" state=\"done\"/>\n",
    "    <p>The system SHALL finish.</p>\n",
    "  </Done>\n",
    "  <Notes title=\"Notes\">\n",
    "    <p><OLD-LIMIT fact=\"true\" status=\"spec/void\" ref=\"spec://org.example/demo/common/DOC#Live\">Thirty minutes.</OLD-LIMIT></p>\n",
    "    <p><OLD-GRACE fact=\"true\" status=\"spec/void\" ref=\"#Live\">Five minutes.</OLD-GRACE></p>\n",
    "    <p><KEPT fact=\"true\" status=\"spec/done\">Kept.</KEPT></p>\n",
    "  </Notes>\n",
    "</spec>\n",
);

const PREFIX: &str = "spec://org.example/demo/common/DOC#";
const HEIR: &str = "spec://org.example/demo/common/DOC#Live";

#[test]
fn a_void_section_is_a_tombstone_with_its_heir() {
    let doc = vibe_specdoc::from_xml(DOC).unwrap();
    let units = collect_units(&doc, PREFIX, "vibevm/vibespecs/common/DOC.xml");
    let renamed = Some(Tombstone {
        heir: Some(HEIR.to_string()),
    });
    for (id, expected) in [
        ("Renamed", renamed.clone()),
        ("Moved", renamed),
        ("Removed", Some(Tombstone { heir: None })),
        ("Live", None),
        ("Done", None),
        ("Notes", None),
    ] {
        let address = format!("{PREFIX}{id}");
        let unit = units
            .iter()
            .find(|unit| unit.address == address)
            .unwrap_or_else(|| panic!("missing {address}"));
        assert_eq!(unit.tombstone, expected, "{address}");
    }
}

#[test]
fn a_void_fact_is_a_tombstone_with_its_heir() {
    let doc = vibe_specdoc::from_xml(DOC).unwrap();
    let facts = authored_facts(&doc, PREFIX);
    let renamed = Some(Tombstone {
        heir: Some(HEIR.to_string()),
    });
    for (id, expected) in [
        ("OLD-LIMIT", renamed.clone()),
        ("OLD-GRACE", renamed),
        ("KEPT", None),
        ("Live", None),
        ("Done", None),
    ] {
        let address = format!("{PREFIX}{id}");
        let fact = facts
            .iter()
            .find(|fact| fact.address == address)
            .unwrap_or_else(|| panic!("missing {address}"));
        assert_eq!(fact.tombstone, expected, "{address}");
    }
}

#[test]
fn only_the_void_state_makes_a_tombstone() {
    let doc = vibe_specdoc::from_xml(DOC).unwrap();
    assert_eq!(Tombstone::of(None, HEIR), None);
    assert_eq!(
        Tombstone::of(doc.sections[4].status.as_ref(), &format!("{PREFIX}Done")),
        None
    );
    assert_eq!(
        Tombstone::of(
            doc.sections[1].status.as_ref(),
            "spec://org.example/other/common/X#Renamed"
        ),
        Some(Tombstone {
            heir: Some(HEIR.to_string())
        })
    );
    assert_eq!(
        Tombstone::of(
            doc.sections[3].status.as_ref(),
            "spec://org.example/other/common/X#Moved"
        ),
        Some(Tombstone {
            heir: Some("spec://org.example/other/common/X#Live".to_string())
        })
    );
}
