//! Code-position queries use the host's map, not a second scanner.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE");

use super::{Origin, WhereHit};
use std::path::Path;
use vibe_spec::{Authority, SpecAddress};

/// Supplies one hit per edge governing a one-based source line.
///
/// ```
/// use std::path::Path;
/// use vibe_workspace::where_ctx::{CodePositionProvider, WhereHit};
/// fn inspect(provider: &dyn CodePositionProvider, root: &Path) -> anyhow::Result<Vec<WhereHit>> {
///     provider.hits(root, Path::new("src/lib.rs"), 1)
/// }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
pub trait CodePositionProvider {
    /// Accept a root-relative path or an absolute path within the selected root.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE"
    )]
    fn hits(&self, root: &Path, path: &Path, line: u64) -> anyhow::Result<Vec<WhereHit>>;
}

impl WhereHit {
    /// The edge identifies the target package; the source identifies what to edit.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE"
    )]
    pub fn code_edge(uri: String, source: &Origin, snippet: &str) -> Self {
        let (package, version) = match SpecAddress::parse(&uri).map(|a| a.authority) {
            Ok(Authority::Package {
                group,
                name,
                version,
            }) => {
                let package = format!("{group}/{name}");
                let version = version.or_else(|| {
                    if source.package.as_ref() == Some(&package) {
                        source.version.clone()
                    } else {
                        None
                    }
                });
                (Some(package), version)
            }
            _ => (None, None),
        };
        Self {
            spec_uri: Some(uri),
            package,
            version,
            layer: source.layer.clone(),
            editable_source_path: source.editable_source_path.clone(),
            authored_lines: None,
            lane_offset: None,
            snippet: snippet.into(),
        }
    }
}
