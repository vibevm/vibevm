//! Host adapters backed by a fresh map of the selected project.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR");

use std::path::Path;
use vibe_requirements::coverage::provider::{CoverageError, MapObservation, TraceCoverageProvider};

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
