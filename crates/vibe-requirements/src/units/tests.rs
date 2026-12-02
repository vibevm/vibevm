//! The units query's grammar and the document's member order (PROP-078 §8).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use super::*;

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
fn the_grammar_refuses_bad_arguments() {
    for (prefix, kind, space, limit, member) in [
        (Some("org.example/demo"), None, None, 100, "address_prefix"),
        (None, Some("requirement"), None, 100, "kind"),
        (None, None, Some("draft"), 100, "space"),
        (None, None, None, 0, "limit"),
        (None, None, None, 257, "limit"),
    ] {
        let error = UnitsQuery::try_new(prefix, kind, space, None, limit).unwrap_err();
        assert!(
            matches!(error, UnitsQueryError::InvalidQuery { member: actual, .. } if actual == member)
        );
        assert!(
            error
                .to_string()
                .contains("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")
        );
    }
    let prefix = Some("spec://org.example/demo/common/");
    let query = UnitsQuery::try_new(
        prefix,
        Some("req"),
        Some("baseline"),
        Some("Idle timeout"),
        256,
    )
    .unwrap();
    assert_eq!(query.address_prefix(), prefix);
    assert_eq!(query.kind(), Some(UnitKind::Req));
    assert_eq!(query.space(), Some(UnitSpace::Baseline));
    assert_eq!(query.key(), Some("Idle timeout"));
    assert_eq!(query.limit(), 256);
    assert_eq!(UnitsQuery::default().limit(), 100);
    assert!(UnitsQuery::default().kind().is_none());
}

fn assert_order(text: &str, members: &[&str]) {
    let positions: Vec<_> = members
        .iter()
        .map(|name| text.find(&format!("\"{name}\":")).unwrap())
        .collect();
    assert!(positions.windows(2).all(|p| p[0] < p[1]), "{text}");
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-UNIT-MEMBERS")]
fn json_members_keep_the_report_order() {
    let report = UnitsReport {
        protocol: UNITS_REPORT_PROTOCOL.into(),
        observation: UnitsObservation {
            observation_id: "sha256:aaa".into(),
            observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
            source_digest: "sha256:bbb".into(),
        },
        query: UnitsQueryEcho {
            address_prefix: None,
            kind: Some("req".into()),
            space: None,
            key: None,
            limit: 100,
        },
        units: vec![UnitEntry {
            address: "spec://org.example/demo/common/SESSION#Idle".into(),
            kind: "req".into(),
            key: Some("Idle timeout".into()),
            label: None,
            parent: None,
            space: "baseline".into(),
            digest: "sha256:ccc".into(),
            source: UnitSource {
                kind: "host".into(),
                package: "org.example/demo".into(),
            },
            origin: None,
            relations: vec![UnitRelation {
                verb: "refines".into(),
                target: "spec://org.example/demo/common/POLICY#LIMIT".into(),
                state: "resolved".into(),
                heir: None,
            }],
        }],
        diagnostics: vec![vibe_dialect::Diagnostic {
            severity: vibe_dialect::Severity::Warning,
            code: vibe_dialect::diagnostic::SOURCE_UNAVAILABLE,
            message: "m".into(),
            file: None,
            start_line: None,
            end_line: None,
            address: None,
            fix: None,
        }],
        truncated: false,
    };
    let json = serde_json::to_string(&report).unwrap();
    assert_order(
        &json,
        &[
            "protocol",
            "observation",
            "query",
            "units",
            "diagnostics",
            "truncated",
        ],
    );
    assert!(json.contains(r#""severity":"warning","code":"source-unavailable""#));
    assert!(json.contains(r#""file":null"#));
    let unit = serde_json::to_string(&report.units[0]).unwrap();
    assert_order(
        &unit,
        &[
            "address",
            "kind",
            "key",
            "label",
            "parent",
            "space",
            "digest",
            "source",
            "origin",
            "relations",
        ],
    );
    assert!(unit.contains(r#""origin":null"#));
    assert!(!unit.contains(r#""heir":"#));
}
