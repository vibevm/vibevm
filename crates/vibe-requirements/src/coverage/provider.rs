//! Inputs supplied by the trace adapter from a single map build.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR");

use std::{collections::BTreeSet, path::Path};

/// Working-tree state observed during the map build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MapState {
    Clean,
    Dirty,
    Unknown,
}

/// A code item's identity is its position in `MapObservation::items`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapItem {
    pub crate_name: String,
    pub symbol: String,
    pub file: String,
    pub line: u32,
}

/// Coordinates shown in a coverage row, including edges without an attributable item.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CoverageEdge {
    pub crate_name: String,
    pub symbol: String,
    pub file: String,
    pub line: u32,
    pub verb: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappedEdge {
    pub address: String,
    pub edge: CoverageEdge,
    /// Index into this snapshot's `items`. Unresolved edges have no index and an empty crate name.
    pub item: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapObservation {
    pub head: Option<String>,
    pub state: MapState,
    pub addresses: BTreeSet<String>,
    pub edges: Vec<MappedEdge>,
    pub items: Vec<MapItem>,
}

/// Failure to obtain a snapshot, as distinct from observing an empty map.
#[derive(Debug, thiserror::Error)]
#[error(
    "coverage snapshot failed: {0} (spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR); fix the map input and retry"
)]
pub struct CoverageError(String);

impl CoverageError {
    pub fn new(detail: impl Into<String>) -> Self {
        Self(detail.into())
    }
}

/// Supplies the map independently of the expected set of addresses.
///
/// ```
/// use std::path::Path;
/// use vibe_requirements::coverage::{observe, provider::*};
/// struct Unavailable;
/// impl TraceCoverageProvider for Unavailable {
///     fn snapshot(&self, _: &Path) -> Result<MapObservation, CoverageError> {
///         Err(CoverageError::new("no map configuration"))
///     }
/// }
/// assert!(observe(Path::new("."), &Unavailable, &Default::default()).is_err());
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub trait TraceCoverageProvider {
    fn snapshot(&self, root: &Path) -> Result<MapObservation, CoverageError>;
}
