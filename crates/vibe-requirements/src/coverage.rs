//! Coverage of expected addresses, with or without a matching trace edge.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT");

mod evidence;
#[cfg(test)]
mod evidence_tests;
pub mod provider;
mod query;
pub use query::{
    CoverageQuery, CoverageReport, CoverageSnapshot, coverage_for_evaluation, coverage_query,
    render_text, snapshot_line, validate_query,
};
#[cfg(test)]
mod row_tests;

pub use evidence::{observed_rows, parse_evidence};
pub use provider::CoverageEdge;
use provider::{CoverageError, MapObservation, TraceCoverageProvider};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRecord {
    pub commit: String,
    pub run_id: String,
    pub crate_name: String,
    pub symbol: String,
    pub outcome: String,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CoverageRow {
    pub address: String,
    pub coverage_state: String,
    pub edges: Vec<CoverageEdge>,
    pub observations: Vec<EvidenceRecord>,
}

/// Left-join the expected addresses to the snapshot without claiming any observed runs.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES")]
pub fn rows(expected: &BTreeSet<String>, map: &MapObservation) -> Vec<CoverageRow> {
    let mut incoming = BTreeMap::<&str, Vec<CoverageEdge>>::new();
    for mapped in &map.edges {
        if matches!(mapped.edge.verb.as_str(), "implements" | "verifies")
            && expected.contains(&mapped.address)
        {
            incoming
                .entry(&mapped.address)
                .or_default()
                .push(mapped.edge.clone());
        }
    }
    expected
        .iter()
        .map(|address| {
            let edges = incoming.remove(address.as_str()).unwrap_or_default();
            let state = if !map.addresses.contains(address) {
                "target-missing-from-map"
            } else if edges.iter().any(|e| e.verb == "verifies") {
                "edge-present-run-not-observed"
            } else {
                "present-no-verifies-edge"
            };
            CoverageRow {
                address: address.clone(),
                coverage_state: state.to_owned(),
                edges,
                observations: Vec::new(),
            }
        })
        .collect()
}

/// Obtain one snapshot for the whole denominator; propagate map failures before projecting rows.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub fn observe(
    root: &Path,
    provider: &dyn TraceCoverageProvider,
    expected: &BTreeSet<String>,
) -> Result<Vec<CoverageRow>, CoverageError> {
    Ok(rows(expected, &provider.snapshot(root)?))
}
