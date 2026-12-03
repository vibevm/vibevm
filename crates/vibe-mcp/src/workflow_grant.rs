//! Workspace authority for workflow operations, retained independently of request data.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use crate::tools::ToolOutput;
use serde_json::Value;
use std::{path::Path, sync::Arc};
use vibe_safefs::Project;
use vibe_workflow::{
    error::{
        WorkflowErrorCode::{self, UnsafePath},
        WorkflowRefusal,
    },
    state::Store,
};

type Result<T> = std::result::Result<T, WorkflowRefusal>;

/// Cloning retains the original directory capability, not just its pathname.
/// ```
/// let root = tempfile::tempdir()?;
/// let ctx = vibe_mcp::ServerContext::new(root.path());
/// let grant = ctx.workflow_grant().clone();
/// assert_eq!(grant.project()?.root_path(), root.path());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone)]
pub struct WorkflowGrant {
    root: Arc<Result<Project>>,
    destination: Option<Arc<Project>>,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
impl WorkflowGrant {
    pub(crate) fn open(path: &Path) -> Self {
        let root = std::path::absolute(path)
            .map_err(|_| UnsafePath.into())
            .and_then(|path| Project::open(&path).map_err(|_| UnsafePath.into()));
        Self {
            root: Arc::new(root),
            destination: None,
        }
    }
    pub fn project(&self) -> Result<&Project> {
        let root = self.root.as_ref().as_ref().map_err(Clone::clone)?;
        if !root.original_ancestry_matches() {
            return Err(UnsafePath.into());
        }
        Ok(root)
    }
    // An absolute path is merely an alternate spelling for a relative selection.
    // It never becomes the root of a fresh ambient open.
    fn relative<'a>(&self, path: &'a Path) -> Result<&'a str> {
        let root = self.project()?;
        path.strip_prefix(root.root_path())
            .unwrap_or(path)
            .to_str()
            .ok_or(UnsafePath.into())
    }
    /// A bounded evidence/proof read. Missing input keeps the operation's own refusal.
    pub fn read(&self, path: &Path, cap: usize, missing: WorkflowErrorCode) -> Result<Vec<u8>> {
        let root = self.project()?;
        let result = root
            .read_file_bounded(self.relative(path)?, cap)
            .map_err(|_| UnsafePath)?;
        self.project()?;
        result.ok_or(missing.into())
    }
    fn child(&self, path: &Path) -> Result<Project> {
        let (mut parts, name) =
            vibe_safefs::split_relative(self.relative(path)?).map_err(|_| UnsafePath)?;
        parts.push(name);
        self.project()?
            .subproject(&parts.iter().map(String::as_str).collect::<Vec<_>>())
            .map_err(|_| UnsafePath.into())
    }
    pub(crate) fn bind_destination(&mut self, path: &Path) -> Result<()> {
        self.destination = Some(Arc::new(self.child(path)?));
        Ok(())
    }
    /// Resolve custom storage under the held project and retain its handle for the entire call.
    pub fn with_store<T>(
        &self,
        destination: Option<&Path>,
        call: impl FnOnce(&Store<'_>) -> Result<T>,
    ) -> Result<T> {
        let root = self.project()?;
        let child = destination.map(|path| self.child(path)).transpose()?;
        let mut store = Store::new(root);
        if let Some(child) = child.as_ref().or(self.destination.as_deref()) {
            store = store.with_grant("custom", child);
        }
        call(&store)
    }
}

/// Deliver the canonical compact report as both MCP content representations.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
pub fn output(result: Result<Value>) -> serde_json::Result<ToolOutput> {
    let report = vibe_workflow::envelope::encode(result, |_| {})?;
    Ok(if report.refused {
        ToolOutput::executed_failure(report.value, report.text)
    } else {
        ToolOutput::executed(report.value, report.text)
    })
}
