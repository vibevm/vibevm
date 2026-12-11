//! Combine independent code and mirror reads without claiming a common clean revision.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
use super::*;
use std::path::PathBuf;
use vibe_requirements::coverage::provider::MapState;

pub struct TargetedHostTraceCoverage {
    selected_root: PathBuf,
    bound_target: Option<PathBuf>,
}
impl HostTraceCoverage {
    pub fn with_target(
        selected_root: PathBuf,
        bound_target: Option<PathBuf>,
    ) -> TargetedHostTraceCoverage {
        TargetedHostTraceCoverage {
            selected_root,
            bound_target,
        }
    }
}
impl TraceCoverageProvider for TargetedHostTraceCoverage {
    fn snapshot(&self, root: &Path) -> Result<MapObservation, CoverageError> {
        let Some(target) = self.bound_target.as_deref() else {
            return HostTraceCoverage.snapshot(root);
        };
        let mut host =
            coverage::snapshot_excluding(root, Some(&self.selected_root.join(".vibe/mirrors")))?;
        let mirrors =
            vibe_workspace::where_ctx::target_mirror_addresses(&self.selected_root, target)
                .map_err(|e| CoverageError::new(e.to_string()))?;
        host.addresses.extend(mirrors);
        // Only code is authoritative here: do not discover another Vibe node or spec tree.
        use specmap_core::{
            config::Config,
            observed,
            scanner::{CodeScanner, RustScanner},
        };
        let ((items, edges, warnings), _) = observed::observe(target, || {
            let cfg = Config::load(target)?.unwrap_or_default();
            anyhow::ensure!(
                cfg.scan_roots
                    .iter()
                    .all(|rel| Path::new(rel).components().all(|c| matches!(
                        c,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    ))),
                "scan root outside the selected checkout"
            );
            Ok(RustScanner.scan(target, &cfg))
        })
        .map_err(|e| CoverageError::new(e.to_string()))?;
        if let Some(w) = warnings
            .iter()
            .find(|w| matches!(w.code.as_str(), "unreadable-file" | "unparseable-source"))
        {
            return Err(CoverageError::new(w.message.clone()));
        }
        let mut code = coverage::project_parts(Default::default(), items, edges);
        // Items are identified by their index; offset target references before concatenation.
        for item in &mut code.items {
            item.file = vibe_core::machine_json_path(&target.join(&item.file));
        }
        for edge in &mut code.edges {
            edge.item = edge.item.map(|i| i + host.items.len());
            edge.edge.file = vibe_core::machine_json_path(&target.join(&edge.edge.file));
        }
        host.items.extend(code.items);
        host.edges.extend(code.edges);
        // Mirrors and code were read under disjoint roots; there is no single witnessed epoch.
        host.head = None;
        host.state = MapState::Unknown;
        Ok(host)
    }
}
