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
        use specmap_core::config::Config;

        let path = root.join(Config::REL_PATH);
        if !path.try_exists()? {
            return Ok(Vec::new());
        }
        let authored = Config::parse_authoring(&std::fs::read_to_string(path)?)?;
        if authored.scan_roots.is_empty() {
            // With no code to scan, no code edge can target a tombstone.
            return Ok(Vec::new());
        }
        let Some(config) = Config::load(root)? else {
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

#[cfg(test)]
mod edge_warning_tests {
    use super::*;

    #[test]
    fn empty_scan_roots_need_no_installed_authority() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        std::fs::write(root.join("vibe.toml"), "kind = 'doc'\n")?;
        let config = root.join("specmap.toml");
        assert!(HostEdgeWarnings.warnings(root)?.is_empty());
        std::fs::write(&config, "namespace = 'org.example/demo'\nscan_roots = []\n")?;
        assert!(HostEdgeWarnings.warnings(root)?.is_empty());
        std::fs::write(&config, "namespace = 'org.example/demo'\nscan_roots = [")?;
        assert!(HostEdgeWarnings.warnings(root).is_err());
        std::fs::write(
            &config,
            "namespace = 'org.example/demo'\nscan_roots = ['src']\n",
        )?;
        assert!(HostEdgeWarnings.warnings(root).is_err());
        Ok(())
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

mod targeted_coverage;
pub use targeted_coverage::TargetedHostTraceCoverage;
