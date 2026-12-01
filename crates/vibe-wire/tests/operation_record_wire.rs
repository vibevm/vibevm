use serde_json::json;
use vibe_wire::generated::{
    format_id::FormatId, operation_record::OperationRecord, operations_listing::OperationsListing,
};

#[test]
fn a_record_and_a_listing_survive_the_generated_readers() -> serde_json::Result<()> {
    let finished = json!({
        "protocol": "vibe-operation/1",
        "id": "01JTESTOPERATION0000000001",
        "state": "finished",
        "machine": "build-host",
        "home": "/home/user/.vibe",
        "cwd": "/work/demo",
        "pid": 4242,
        "argv": ["--json", "--operation-id", "01JTESTOPERATION0000000001", "install"],
        "invoked_by": "vibevm-app",
        "started": "2026-11-22T10:00:00Z",
        "ended": "2026-11-22T10:00:09Z",
        "exit_code": 0,
        "documents": [{"command": "install", "ok": true}],
        "error": null
    });
    let mut running = finished.clone();
    running["state"] = json!("running");
    running["invoked_by"] = json!(null);
    running["ended"] = json!(null);
    running["exit_code"] = json!(null);
    running["documents"] = json!([]);

    for record in [&finished, &running] {
        let parsed: OperationRecord = serde_json::from_value(record.clone())?;
        assert_eq!(serde_json::to_value(parsed)?, *record);
    }
    let listing = json!({
        "protocol": "vibe-operations/1",
        "machine": "build-host",
        "home": "/home/user/.vibe",
        "operations": [finished, running]
    });
    let parsed: OperationsListing = serde_json::from_value(listing.clone())?;
    assert_eq!(serde_json::to_value(parsed)?, listing);

    for id in ["cli-operation-record", "cli-operations-listing"] {
        assert!(
            FormatId::ALL
                .iter()
                .copied()
                .map(FormatId::id)
                .any(|s| s == id),
            "missing {id}"
        );
    }
    Ok(())
}
