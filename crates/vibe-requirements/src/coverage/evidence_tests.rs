//! Evidence grammar, snapshot eligibility and item attribution.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE");

use super::provider::{MapItem, MapObservation, MapState, MappedEdge};
use super::{CoverageEdge, observed_rows, parse_evidence, rows};
use std::collections::BTreeSet;

const OID: &str = "1111111111111111111111111111111111111111";
const SAMPLE: &str = r#"[{"commit":"1111111111111111111111111111111111111111","run_id":"r1","crate_name":"billing","symbol":"tests::charge","outcome":"pass"}]"#;

fn map() -> MapObservation {
    let items = ["billing", "ledger"].map(|name| MapItem {
        crate_name: name.into(),
        symbol: "tests::charge".into(),
        file: format!("{name}/test.rs"),
        line: 42,
    });
    let edge = |address: &str, verb: &str, i: usize| MappedEdge {
        address: address.into(),
        item: Some(i),
        edge: CoverageEdge {
            crate_name: items[i].crate_name.clone(),
            symbol: items[i].symbol.clone(),
            file: items[i].file.clone(),
            line: 42,
            verb: verb.into(),
        },
    };
    MapObservation {
        head: Some(OID.into()),
        state: MapState::Clean,
        addresses: ["billing", "ledger", "impl"].map(String::from).into(),
        edges: vec![
            edge("billing", "verifies", 0),
            edge("billing", "verifies", 0),
            edge("ledger", "verifies", 1),
            edge("impl", "implements", 0),
            edge("absent", "verifies", 0),
        ],
        items: items.into(),
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
fn coverage_evidence_requires_qualified_unique_clean_revision() {
    let map = map();
    let expected: BTreeSet<_> = ["absent", "billing", "impl", "ledger"]
        .map(String::from)
        .into();
    let first = parse_evidence(SAMPLE.as_bytes()).unwrap().remove(0);
    let mut second = first.clone();
    second.run_id = "r2".into();
    let evidence = [second, first];
    let mut wanted = rows(&expected, &map);
    let billing = wanted.iter_mut().find(|r| r.address == "billing").unwrap();
    billing.coverage_state = "verified-observed".into();
    billing.observations = evidence.to_vec();
    assert_eq!(
        observed_rows(&expected, &map, Some(OID), false, &evidence),
        wanted
    );

    let suppressed = |m: &MapObservation, oid, replay, records: &[_]| {
        assert_eq!(
            observed_rows(&expected, m, oid, replay, records),
            rows(&expected, m)
        );
    };
    suppressed(&map, None, false, &evidence);
    suppressed(
        &map,
        Some("2222222222222222222222222222222222222222"),
        false,
        &evidence,
    );
    suppressed(&map, Some(OID), true, &evidence);
    suppressed(&map, Some(OID), false, &[]);
    for state in [MapState::Unknown, MapState::Dirty] {
        suppressed(
            &MapObservation {
                state,
                ..map.clone()
            },
            Some(OID),
            false,
            &evidence,
        );
    }
    let no_head = MapObservation {
        head: None,
        ..map.clone()
    };
    suppressed(&no_head, None, false, &evidence);
    suppressed(&no_head, Some(OID), false, &evidence);
    let mut ambiguous = map.clone();
    ambiguous.items.push(MapItem {
        file: "billing/other.rs".into(),
        ..map.items[0].clone()
    });
    suppressed(&ambiguous, Some(OID), false, &evidence);
    let mut unresolved = map.clone();
    for edge in &mut unresolved.edges {
        edge.item = None;
    }
    suppressed(&unresolved, Some(OID), false, &evidence);
    for (from, to) in [
        (OID, "2222222222222222222222222222222222222222"),
        ("billing", "missing"),
        ("pass", "fail"),
        ("tests::charge", "tests::cha"),
    ] {
        let records = parse_evidence(SAMPLE.replace(from, to).as_bytes()).unwrap();
        suppressed(&map, Some(OID), false, &records);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
fn coverage_evidence_requires_qualified_unique_clean_revision_parser() {
    assert!(parse_evidence(b"[]").unwrap().is_empty());
    assert!(parse_evidence(SAMPLE.replace(OID, &"abcdef01".repeat(8)).as_bytes()).is_ok());
    for invalid in [
        b"null".as_slice(),
        b"[null]",
        b"{}",
        b"[",
        b"\xff",
        b"[] null",
    ] {
        assert!(parse_evidence(invalid).is_err());
    }
    for (from, to) in [
        (OID, "111"),
        (OID, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        ("tests::charge", "charge"),
        ("tests::charge", "::charge"),
        ("tests::charge", "tests::"),
        ("pass", "PASS"),
        ("billing", ""),
        ("r1", ""),
        (r#""r1""#, "4"),
        (r#""pass""#, "null"),
        (r#","outcome":"pass""#, ""),
        (r#""r1""#, r#""r1","run_id":"r2""#),
        (r#""pass""#, r#""pass","unknown":"q""#),
    ] {
        let input = SAMPLE.replace(from, to);
        assert!(
            parse_evidence(input.as_bytes()).is_err(),
            "accepted: {input}"
        );
    }
    let positional = format!(r#"[["{OID}","r1","billing","tests::charge","pass"]]"#);
    assert!(parse_evidence(positional.as_bytes()).is_err());
}
