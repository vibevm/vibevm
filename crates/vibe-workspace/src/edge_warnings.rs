//! Source locations and original targets of observed code edges to tombstones.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES");

use std::path::Path;

/// One code edge, with the suggested replacement if its target declares one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeWarning {
    pub file: String,
    pub line: u32,
    pub symbol: String,
    pub uri: String,
    pub heir: Option<String>,
}

/// Reads edge warnings without changing their targets or writing a map.
///
/// ```
/// use vibe_workspace::edge_warnings::{EdgeWarning, EdgeWarningProvider};
/// struct NoEdges;
/// impl EdgeWarningProvider for NoEdges {
///     fn warnings(&self, _: &std::path::Path) -> anyhow::Result<Vec<EdgeWarning>> {
///         Ok(Vec::new())
///     }
/// }
/// assert!(NoEdges.warnings(std::path::Path::new("."))?.is_empty());
/// # Ok::<(), anyhow::Error>(())
/// ```
pub trait EdgeWarningProvider {
    /// A project without map configuration has no observations.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES"
    )]
    fn warnings(&self, root: &Path) -> anyhow::Result<Vec<EdgeWarning>>;
}
