//! Capture a row and recheck the same held checkout before publishing results.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
use super::*;

pub(crate) struct RowCapture {
    project: Project,
    row: SourceDescriptor,
    required: bool,
    pub(crate) tree: SourceTree,
}

impl RowCapture {
    pub(crate) fn new(
        root: &Path,
        target: Option<&Path>,
        row: &SourceDescriptor,
        rows: &[SourceDescriptor],
        required: bool,
    ) -> Result<Self, RegistryError> {
        let project = anchored_root(root, target, row)?;
        let tree = Self::read(&project, row, rows, required)?;
        Ok(Self {
            project,
            row: row.clone(),
            required,
            tree,
        })
    }
    fn read(
        project: &Project,
        row: &SourceDescriptor,
        rows: &[SourceDescriptor],
        required: bool,
    ) -> Result<SourceTree, RegistryError> {
        let dir = row.selector().path();
        let root = project.root_path();
        let source = row
            .dialect()
            .ok_or_else(|| held(root, "expected dialect source"))?;
        let area = vibe_dialect::area(&source.dialect, &source.edition)
            .ok_or_else(|| held(root, "unsupported-edition"))?;
        capture_limited(project, dir, area, rows, Default::default(), required)
    }
    pub(crate) fn recheck(&self, rows: &[SourceDescriptor]) -> Result<(), RegistryError> {
        let root = self.project.root_path();
        let current = Self::read(&self.project, &self.row, rows, self.required)?;
        let named = Project::open(root)
            .and_then(|p| p.root_identity())
            .map_err(|e| held(root, e))?;
        if current != self.tree
            || named != self.project.root_identity().map_err(|e| held(root, e))?
        {
            return Err(held(root, "dialect source changed during capture"));
        }
        Ok(())
    }
}

/// Capture and recheck a declared dialect row, excluding every sibling mount.
pub fn capture_dialect_row(
    root: &Path,
    target: Option<&Path>,
    row: &SourceDescriptor,
    rows: &[SourceDescriptor],
) -> Result<SourceTree, RegistryError> {
    let captured = RowCapture::new(root, target, row, rows, true)?;
    captured.recheck(rows)?;
    Ok(captured.tree)
}

pub(super) fn anchored_root(
    project_root: &Path,
    target_root: Option<&Path>,
    row: &SourceDescriptor,
) -> Result<Project, RegistryError> {
    Ok(
        if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
            let target = target_root.ok_or_else(|| {
                held(
                    project_root,
                    "anchor = \"target\" requires --source-dir or a bound stealth checkout",
                )
            })?;
            let host = hold(project_root)?;
            let target_project = Project::open(target).map_err(|e| held(target, e))?;
            let target = target_project.root_path();
            if target.starts_with(host.root_path()) || host.root_path().starts_with(target) {
                return Err(held(
                    target,
                    "target checkout must be disjoint from the Vibe project",
                ));
            }
            target_project
        } else {
            hold(project_root)?
        },
    )
}
