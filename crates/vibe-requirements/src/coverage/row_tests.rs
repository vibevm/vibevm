specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES");

use super::{observe, provider::*};
use std::{cell::Cell, collections::BTreeSet, path::Path};

struct Fake {
    calls: Cell<usize>,
    map: Option<MapObservation>,
}

impl TraceCoverageProvider for Fake {
    fn snapshot(&self, root: &Path) -> Result<MapObservation, CoverageError> {
        assert_eq!(root, Path::new("fixture"));
        self.calls.set(self.calls.get() + 1);
        self.map
            .clone()
            .ok_or_else(|| CoverageError::new("fixture map unavailable"))
    }
}

fn address(id: &str) -> String {
    format!("spec://org.fixture/alpha/d#{id}")
}

fn edge(id: &str, item: Option<usize>, crate_name: &str, symbol: &str, verb: &str) -> MappedEdge {
    MappedEdge {
        address: address(id),
        item,
        edge: CoverageEdge {
            crate_name: crate_name.into(),
            symbol: symbol.into(),
            file: "src/lib.rs".into(),
            line: 12,
            verb: verb.into(),
        },
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
fn coverage_join_distinguishes_empty_map_from_provider_failure() {
    let root = Path::new("fixture");
    let expected: BTreeSet<_> = ["C", "A", "B"].map(address).into();
    let install = edge("B", Some(0), "crate_b", "crate_b::install", "implements");
    let check = edge("C", Some(1), "crate_c", "crate_c::check", "verifies");
    let unresolved = edge("C", None, "", "helper", "implements");
    let items = [&install, &check].map(|m| MapItem {
        crate_name: m.edge.crate_name.clone(),
        symbol: m.edge.symbol.clone(),
        file: m.edge.file.clone(),
        line: m.edge.line,
    });
    let empty = MapObservation {
        head: None,
        state: MapState::Unknown,
        addresses: BTreeSet::new(),
        edges: vec![],
        items: vec![],
    };
    let mut fake = Fake {
        calls: Cell::new(0),
        map: Some(MapObservation {
            addresses: [address("B"), address("C")].into(),
            items: items.into(),
            edges: vec![
                check.clone(),
                install.clone(),
                edge("B", None, "", "doc", "documents"),
                unresolved.clone(),
            ],
            ..empty.clone()
        }),
    };
    let rows = observe(root, &fake, &expected).unwrap();
    assert_eq!(fake.calls.get(), 1);
    assert_eq!(
        rows.iter()
            .map(|r| (r.address.clone(), r.coverage_state.as_str()))
            .collect::<Vec<_>>(),
        [
            (address("A"), "target-missing-from-map"),
            (address("B"), "present-no-verifies-edge"),
            (address("C"), "edge-present-run-not-observed"),
        ]
    );
    assert!(rows[0].edges.is_empty());
    assert_eq!(rows[1].edges, [install.edge]);
    assert_eq!(rows[2].edges, [check.edge, unresolved.edge]);
    assert!(rows.iter().all(|row| row.observations.is_empty()));

    fake.map = Some(empty);
    let missing = observe(root, &fake, &expected).unwrap();
    assert_eq!(fake.calls.get(), 2);
    assert!(missing.iter().map(|r| &r.address).eq(expected.iter()));
    assert!(
        missing
            .iter()
            .all(|r| r.coverage_state == "target-missing-from-map"
                && r.edges.is_empty()
                && r.observations.is_empty())
    );

    fake.map = None;
    let err = observe(root, &fake, &expected).unwrap_err();
    assert_eq!(fake.calls.get(), 3);
    assert!(err.to_string().contains("fixture map unavailable"));
}
