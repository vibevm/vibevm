//! The pinned text form of a units report (PROP-078 ##UNITS-TEXT-FORM).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-TEXT-FORM");

use crate::units::{
    UNITS_REPORT_PROTOCOL, UnitEntry, UnitSource, UnitsObservation, UnitsQueryEcho, UnitsReport,
};

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-TEXT-FORM")]
fn the_text_form_is_pinned() {
    let unit = |id: &str, kind: &str, key: Option<&str>| UnitEntry {
        address: format!("spec://org.example/demo/common/SESSION#{id}"),
        kind: kind.into(),
        key: key.map(str::to_owned),
        label: None,
        parent: None,
        space: "baseline".into(),
        digest: "sha256:ccc".into(),
        source: UnitSource {
            kind: "host".into(),
            package: "org.example/demo".into(),
        },
        origin: None,
        relations: vec![],
    };
    let mut report = UnitsReport {
        protocol: UNITS_REPORT_PROTOCOL.into(),
        observation: UnitsObservation {
            observation_id: "sha256:aaa".into(),
            observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
            source_digest: "sha256:bbb".into(),
        },
        query: UnitsQueryEcho {
            address_prefix: None,
            kind: None,
            space: None,
            key: None,
            limit: 100,
        },
        units: vec![
            unit("Idle", "req", Some("Idle timeout")),
            unit("Least", "principle", None),
        ],
        diagnostics: vec![],
        truncated: false,
    };
    assert_eq!(
        super::render(&report),
        concat!(
            "units 1: units=2 truncated=false\n",
            "observation_id=sha256:aaa source_digest=sha256:bbb\n",
            "spec://org.example/demo/common/SESSION#Idle kind=req space=baseline key=Idle timeout\n",
            "spec://org.example/demo/common/SESSION#Least kind=principle space=baseline\n",
        )
    );
    report.truncated = true;
    assert_eq!(
        super::render(&report).lines().next(),
        Some("units 1: units=2 truncated=true")
    );
}
