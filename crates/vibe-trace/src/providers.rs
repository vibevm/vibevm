//! Host adapters backed by a fresh map of the selected project.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR");

use std::path::Path;
use vibe_requirements::coverage::provider::{CoverageError, MapObservation, TraceCoverageProvider};

use vibe_workspace::edge_warnings::{EdgeWarning, EdgeWarningProvider};

/// Reads code-edge-to-tombstone warnings from the host map.
///
/// ```
/// use vibe_trace::providers::HostEdgeWarnings;
/// use vibe_workspace::edge_warnings::EdgeWarningProvider;
/// let provider: &dyn EdgeWarningProvider = &HostEdgeWarnings;
/// ```
pub struct HostEdgeWarnings;

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES"
)]
impl EdgeWarningProvider for HostEdgeWarnings {
    fn warnings(&self, root: &Path) -> anyhow::Result<Vec<EdgeWarning>> {
        let Some(config) = specmap_core::config::Config::load(root)? else {
            return Ok(Vec::new());
        };
        Ok(crate::docscan::host_map(root, &config)
            .warnings
            .into_iter()
            .filter(|warning| warning.code == "code-edge-to-tombstone")
            .filter_map(|warning| {
                let edge = warning.edgeContext?;
                Some(EdgeWarning {
                    file: warning.file,
                    line: warning.line,
                    symbol: edge.symbol,
                    uri: edge.uri,
                    heir: edge.heir.map(|uri| *uri),
                })
            })
            .collect())
    }
}

mod position;
#[cfg(test)]
mod position_tests;

/// Resolve source positions against the selected project's fresh trace map.
///
/// ```
/// use vibe_trace::providers::HostCodePositions;
/// use vibe_workspace::where_ctx::CodePositionProvider;
/// let provider: &dyn CodePositionProvider = &HostCodePositions;
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
pub struct HostCodePositions;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
impl vibe_workspace::where_ctx::CodePositionProvider for HostCodePositions {
    fn hits(
        &self,
        root: &Path,
        path: &Path,
        line: u64,
    ) -> anyhow::Result<Vec<vibe_workspace::where_ctx::WhereHit>> {
        position::hits(root, path, line)
    }
}

mod coverage;
#[cfg(test)]
mod coverage_tests;

/// Projects one checked, in-memory map for a requirements coverage query.
///
/// ```
/// use vibe_requirements::coverage::provider::TraceCoverageProvider;
/// use vibe_trace::providers::HostTraceCoverage;
/// let provider: &dyn TraceCoverageProvider = &HostTraceCoverage;
/// ```
pub struct HostTraceCoverage;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
impl TraceCoverageProvider for HostTraceCoverage {
    fn snapshot(&self, root: &Path) -> Result<MapObservation, CoverageError> {
        coverage::snapshot(root)
    }
}
