//! Void XML sections keep their address and describe their successor separately.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD");

use serde_json::{json, to_value};
use specmap_core::xmlspec::parse_units;

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD")]
fn xml_void_sections_keep_original_ids() -> serde_json::Result<()> {
    let xml = r##"<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<Old title="Old"><status stage="spec" state="void" ref="#New"/></Old>
<Gone title="Gone"><status stage="impl" state="void"/></Gone>
<New title="New"/>
</spec>"##;
    let external = "spec://org.other/pkg/B#Next";
    for (reference, expected_heir) in [("#New", "spec://org.acme/auth/D#New"), (external, external)]
    {
        let (units, warnings) =
            parse_units("D.xml", &xml.replace("#New", reference), "org.acme/auth");
        assert!(warnings.is_empty());
        assert_eq!(units.len(), 4);
        for (unit, (id, tombstone)) in units.iter().zip([
            ("root", None),
            ("Old", Some(json!({"heir": expected_heir}))),
            ("Gone", Some(json!({}))),
            ("New", None),
        ]) {
            assert_eq!(unit.anchor, id);
            assert_eq!(unit.uri, format!("spec://org.acme/auth/D#{id}"));
            assert_eq!(to_value(unit)?.get("tombstone"), tombstone.as_ref());
        }
    }
    Ok(())
}
