//! Schema-3 specmap rows retain their exact shape across a host round trip.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD");

use serde_json::json;
use specmap_core::generated::specmap::{SpecUnit, Warning};

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TOMBSTONE-FIELD")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-089#CODE-EDGE-TO-TOMBSTONE-REPORT")]
fn optional_tombstone_wire_roundtrips() -> serde_json::Result<()> {
    let target = "spec://org.acme/auth/D#Old";
    let heir = "spec://org.acme/auth/D#New";
    let unit = json!({
        "anchor": "Old", "content_hash": "h", "doc_path": "D", "file": "D.xml",
        "heading": "Old", "line": 2, "uri": target
    });
    let warning = json!({"code": "example", "file": "src/lib.rs", "line": 1, "message": "example"});

    for tombstone in [None, Some(json!({})), Some(json!({"heir": heir}))] {
        let mut row = unit.clone();
        if let Some(value) = tombstone {
            row["tombstone"] = value;
        }
        let parsed: SpecUnit = serde_json::from_value(row.clone())?;
        assert_eq!(serde_json::to_value(parsed)?, row);
    }
    for context in [
        None,
        Some(json!({"symbol": "demo::f", "uri": target})),
        Some(json!({"symbol": "demo::f", "uri": target, "heir": heir})),
    ] {
        let mut row = warning.clone();
        if let Some(value) = context {
            row["edge_context"] = value;
        }
        let parsed: Warning = serde_json::from_value(row.clone())?;
        assert_eq!(serde_json::to_value(parsed)?, row);
    }
    Ok(())
}
