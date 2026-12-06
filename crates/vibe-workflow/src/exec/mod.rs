//! Deterministic forward-only execution tree, PROP-088 process bridge, and runner.
//!
//! ```
//! use vibe_dialect::edition_process;
//! use vibe_workflow::exec::{build_tree_from_process, ExecutionTree};
//! let process = edition_process("speckit", "1.4").ok_or("missing edition")?;
//! let tree: ExecutionTree = build_tree_from_process("wf-demo", None, &process)?;
//! assert_eq!(tree.nodes.len(), 3);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

/// Stateless step handler contract and PROP-088 authored-process bridge.
///
/// ```
/// use vibe_workflow::exec::handler::StepOutcome;
/// assert!(matches!(StepOutcome::completed(None), StepOutcome::Completed { .. }));
/// ```
pub mod handler;

/// Deterministic forward-only replay runner over `Store::transact`.
///
/// ```
/// use vibe_workflow::exec::runner::ExecutionRunner;
/// let _ = ExecutionRunner::new;
/// ```
pub mod runner;

/// Serializable `execution_tree.json` schema and monotonic transition rules.
///
/// ```
/// use vibe_workflow::exec::tree::{ExecutionTree, EXECUTION_TREE_FILE};
/// assert_eq!(EXECUTION_TREE_FILE, "execution_tree.json");
/// assert_eq!(ExecutionTree::new("wf-1", "desk", None).schema, 1);
/// ```
pub mod tree;

pub use crate::model::VerdictInput;
pub use handler::{
    ProcessStepSpec, StepContext, StepHandler, StepOutcome, build_tree_from_authored_toml,
    build_tree_from_process, project_process_steps,
};
pub(crate) use runner::record_frontier_step;
pub use runner::{ExecutionRunner, StepRunReport};
pub use tree::{
    EXECUTION_TREE_FILE, EXECUTION_TREE_SCHEMA, ExecError, ExecutionNode, ExecutionTree, NodeKind,
    NodeStatus, VerdictSummary,
};
