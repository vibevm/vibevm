//! Canonical, forward-only `execution_tree.json` model persisted in workflow generations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

use crate::{
    error::WorkflowRefusal,
    model::VerdictInput,
    state::{canonical, sha256},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Portable bundle member name persisted inside each workflow generation.
pub const EXECUTION_TREE_FILE: &str = "execution_tree.json";

/// Current canonical schema version for [`ExecutionTree`].
pub const EXECUTION_TREE_SCHEMA: u32 = 1;

/// Typed, fail-closed errors returned by the `vibe-workflow::exec` engine.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
)]
pub enum ExecError {
    #[error(
        "invalid execution tree: {detail}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: repair or regenerate execution_tree.json"
    )]
    InvalidTree { detail: String },
    #[error(
        "duplicate execution node `{step_id}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: assign unique step identifiers"
    )]
    DuplicateNode { step_id: String },
    #[error(
        "unknown execution step `{step_id}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: select a step declared in execution_tree.json"
    )]
    UnknownStep { step_id: String },
    #[error(
        "non-monotonic replay rejected (current={current}, requested={requested}); violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: advance forward from the committed journal index"
    )]
    NonMonotonicReplay { current: u64, requested: u64 },
    #[error(
        "step `{step_id}` is already in terminal state `{status:?}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: do not mutate completed, failed, or skipped steps"
    )]
    StepAlreadyTerminal { step_id: String, status: NodeStatus },
    #[error(
        "step `{step_id}` requires unsatisfied prerequisite `{dependency}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: complete prerequisite steps first"
    )]
    PrerequisiteUnsatisfied { step_id: String, dependency: String },
    #[error(
        "invalid verdict input: {detail}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE ; fix: provide a valid VerdictInput JSON object on workflow next"
    )]
    InvalidVerdictInput { detail: String },
    #[error(
        "authored process projection failed: {detail}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE ; fix: correct the authored process definition"
    )]
    ProcessProjection { detail: String },
    #[error(
        "step handler failed on `{step_id}`: {detail}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: inspect the failing step evidence and supply missing inputs"
    )]
    HandlerFailed { step_id: String, detail: String },
    #[error(
        "workflow store refused transition: {0}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER ; fix: inspect the workflow refusal code and retry from committed state"
    )]
    Store(#[from] WorkflowRefusal),
}

/// Classification of a node inside [`ExecutionTree`].
///
/// ```
/// use vibe_workflow::exec::NodeKind;
/// assert_eq!(serde_json::to_value(NodeKind::Artifact)?, "artifact");
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeKind {
    Artifact,
    Gate,
    Step,
}

/// Forward-only lifecycle state of one [`ExecutionNode`].
///
/// ```
/// use vibe_workflow::exec::NodeStatus;
/// assert!(!NodeStatus::Pending.is_terminal());
/// assert!(NodeStatus::Completed.is_terminal());
/// assert!(NodeStatus::Skipped.is_satisfied());
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
}

impl NodeStatus {
    /// Whether no further mutation is allowed on a node in this state.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Skipped)
    }

    /// Whether a dependent node may proceed once this dependency reaches `self`.
    pub fn is_satisfied(self) -> bool {
        matches!(self, Self::Completed | Self::Skipped)
    }
}

/// Compact canonical verdict record attached to a transitioned [`ExecutionNode`].
///
/// ```
/// use vibe_workflow::exec::VerdictSummary;
/// use vibe_workflow::model::VerdictInput;
/// let input = VerdictInput { verdict: "pass".into(), summary: Some("clean".into()), evidence: Default::default() };
/// let summary = VerdictSummary::from_input(&input)?;
/// assert_eq!(summary.verdict, "pass");
/// assert_eq!(summary.summary.as_deref(), Some("clean"));
/// # Ok::<(), vibe_workflow::exec::ExecError>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerdictSummary {
    pub verdict: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_sha256: Option<String>,
}

impl VerdictSummary {
    /// Build a deterministic verdict summary from a validated [`VerdictInput`].
    pub fn from_input(input: &VerdictInput) -> Result<Self, ExecError> {
        if !input.is_valid() {
            return Err(ExecError::InvalidVerdictInput {
                detail: "verdict token, summary, or evidence failed validation".into(),
            });
        }
        let evidence_sha256 = if input.evidence.is_empty() {
            None
        } else {
            let bytes = canonical(&input.evidence)?;
            Some(sha256(&bytes))
        };
        Ok(Self {
            verdict: input.verdict.clone(),
            summary: input.summary.clone(),
            evidence_sha256,
        })
    }

    /// Build a plain verdict summary from an outcome label and optional detail.
    pub fn plain(verdict: impl Into<String>, summary: Option<String>) -> Self {
        Self {
            verdict: verdict.into(),
            summary,
            evidence_sha256: None,
        }
    }
}

/// One ordered node in an [`ExecutionTree`].
///
/// ```
/// use vibe_workflow::exec::{ExecutionNode, NodeKind, NodeStatus};
/// let node = ExecutionNode::pending("artifact:intent", NodeKind::Artifact, None, vec![]);
/// assert_eq!(node.status, NodeStatus::Pending);
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionNode {
    pub id: String,
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    pub status: NodeStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<VerdictSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_index: Option<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

impl ExecutionNode {
    /// Create a fresh `Pending` node with no recorded verdict or journal index.
    pub fn pending(
        id: impl Into<String>,
        kind: NodeKind,
        parent: Option<String>,
        needs: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            parent,
            needs,
            status: NodeStatus::Pending,
            verdict: None,
            journal_index: None,
            metadata: BTreeMap::new(),
        }
    }
}

/// Deterministic, canonically serialized workflow execution tree (`execution_tree.json`).
///
/// ```
/// use vibe_workflow::exec::{ExecutionNode, ExecutionTree, NodeKind, NodeStatus};
/// let mut tree = ExecutionTree::new("wf-session", "desk", None);
/// tree.push_node(ExecutionNode::pending("artifact:intent", NodeKind::Artifact, None, vec![]))?;
/// let bytes = tree.canonical_bytes()?;
/// let decoded = ExecutionTree::from_json_bytes(&bytes)?;
/// assert_eq!(decoded, tree);
/// assert_eq!(decoded.next_pending().map(|n| n.id.as_str()), Some("artifact:intent"));
/// # Ok::<(), vibe_workflow::exec::ExecError>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionTree {
    pub schema: u32,
    pub session_id: String,
    pub process_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_id: Option<String>,
    pub journal_index: u64,
    pub nodes: Vec<ExecutionNode>,
}

impl ExecutionTree {
    /// Construct an empty schema-1 execution tree at journal index `0`.
    pub fn new(
        session_id: impl Into<String>,
        process_name: impl Into<String>,
        change_id: Option<String>,
    ) -> Self {
        Self {
            schema: EXECUTION_TREE_SCHEMA,
            session_id: session_id.into(),
            process_name: process_name.into(),
            change_id,
            journal_index: 0,
            nodes: Vec::new(),
        }
    }

    /// Append a node while enforcing unique step identifiers.
    pub fn push_node(&mut self, node: ExecutionNode) -> Result<(), ExecError> {
        if node.id.trim().is_empty() {
            return Err(ExecError::InvalidTree {
                detail: "node id must not be empty".into(),
            });
        }
        if self.nodes.iter().any(|existing| existing.id == node.id) {
            return Err(ExecError::DuplicateNode { step_id: node.id });
        }
        self.nodes.push(node);
        Ok(())
    }

    /// Look up a node by its exact step identifier.
    pub fn node(&self, id: &str) -> Option<&ExecutionNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Return the first `Pending` node whose declared `needs` are all satisfied.
    pub fn next_pending(&self) -> Option<&ExecutionNode> {
        self.nodes.iter().find(|node| {
            node.status == NodeStatus::Pending
                && node
                    .needs
                    .iter()
                    .all(|dep| self.node(dep).is_some_and(|d| d.status.is_satisfied()))
        })
    }

    /// Whether every node in the tree has reached a satisfied terminal state (`Completed` or `Skipped`).
    pub fn is_complete(&self) -> bool {
        !self.nodes.is_empty() && self.nodes.iter().all(|n| n.status.is_satisfied())
    }

    /// Validate structural integrity, unique IDs, resolved references, and monotonic journal indices.
    pub fn validate(&self) -> Result<(), ExecError> {
        if self.schema != EXECUTION_TREE_SCHEMA {
            return Err(ExecError::InvalidTree {
                detail: format!("unsupported schema {}", self.schema),
            });
        }
        if self.session_id.trim().is_empty() || self.process_name.trim().is_empty() {
            return Err(ExecError::InvalidTree {
                detail: "session_id and process_name must be non-empty".into(),
            });
        }
        let mut seen = BTreeSet::new();
        for node in &self.nodes {
            if node.id.trim().is_empty() {
                return Err(ExecError::InvalidTree {
                    detail: "empty node id".into(),
                });
            }
            if !seen.insert(node.id.as_str()) {
                return Err(ExecError::DuplicateNode {
                    step_id: node.id.clone(),
                });
            }
            if let Some(idx) = node.journal_index
                && idx > self.journal_index
            {
                return Err(ExecError::InvalidTree {
                    detail: format!(
                        "node `{}` journal_index {idx} exceeds tree journal_index {}",
                        node.id, self.journal_index
                    ),
                });
            }
        }
        for node in &self.nodes {
            if let Some(parent) = &node.parent
                && !seen.contains(parent.as_str())
            {
                return Err(ExecError::InvalidTree {
                    detail: format!("node `{}` references missing parent `{parent}`", node.id),
                });
            }
            for dep in &node.needs {
                if !seen.contains(dep.as_str()) {
                    return Err(ExecError::InvalidTree {
                        detail: format!("node `{}` references missing dependency `{dep}`", node.id),
                    });
                }
            }
        }
        Ok(())
    }

    /// Apply one deterministic forward-only transition to a `Pending` node.
    ///
    /// Refuses non-monotonic journal indices, non-terminal target statuses, duplicate
    /// mutations of terminal nodes, and unsatisfied prerequisites.
    pub fn transition_node(
        &mut self,
        step_id: &str,
        next_journal_index: u64,
        target_status: NodeStatus,
        verdict: Option<VerdictSummary>,
    ) -> Result<(), ExecError> {
        if next_journal_index <= self.journal_index {
            return Err(ExecError::NonMonotonicReplay {
                current: self.journal_index,
                requested: next_journal_index,
            });
        }
        if !target_status.is_terminal() {
            return Err(ExecError::InvalidTree {
                detail: format!("target status for `{step_id}` must be terminal"),
            });
        }
        let pos = self
            .nodes
            .iter()
            .position(|n| n.id == step_id)
            .ok_or_else(|| ExecError::UnknownStep {
                step_id: step_id.into(),
            })?;
        let current_status = self.nodes[pos].status;
        if current_status != NodeStatus::Pending {
            return Err(ExecError::StepAlreadyTerminal {
                step_id: step_id.into(),
                status: current_status,
            });
        }
        for dep in &self.nodes[pos].needs {
            let dep_ok = self
                .nodes
                .iter()
                .find(|n| n.id == *dep)
                .is_some_and(|n| n.status.is_satisfied());
            if !dep_ok {
                return Err(ExecError::PrerequisiteUnsatisfied {
                    step_id: step_id.into(),
                    dependency: dep.clone(),
                });
            }
        }
        let node = &mut self.nodes[pos];
        node.status = target_status;
        node.verdict = verdict;
        node.journal_index = Some(next_journal_index);
        self.journal_index = next_journal_index;
        Ok(())
    }

    /// Serialize to canonical sorted-key JSON bytes (no floats).
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, ExecError> {
        self.validate()?;
        Ok(canonical(self)?)
    }

    /// Deserialize and validate an [`ExecutionTree`] from JSON bytes.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, ExecError> {
        let tree: Self = serde_json::from_slice(bytes).map_err(|err| ExecError::InvalidTree {
            detail: err.to_string(),
        })?;
        tree.validate()?;
        Ok(tree)
    }
}
