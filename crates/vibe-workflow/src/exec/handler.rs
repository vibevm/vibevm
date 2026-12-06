//! Stateless step handler contract and PROP-088 authored-process projection.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE");

use super::tree::{ExecError, ExecutionNode, ExecutionTree, NodeKind};
use crate::model::VerdictInput;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use vibe_core::manifest::change::ChangeDocument;
use vibe_dialect::process::{
    FilePattern, Process,
    authored::{cycle_members, parse as parse_authored_process},
    gates::GateKind,
};

/// Typed outcome returned by a stateless [`StepHandler`].
///
/// ```
/// use vibe_workflow::exec::StepOutcome;
/// let outcome = StepOutcome::completed(Some("verified".into()));
/// assert!(matches!(outcome, StepOutcome::Completed { .. }));
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum StepOutcome {
    Completed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verdict_summary: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        outputs: BTreeMap<String, Value>,
    },
    Failed {
        reason: String,
    },
    Skipped {
        reason: String,
    },
}

impl StepOutcome {
    /// Convenience constructor for a completed step with an optional summary.
    pub fn completed(verdict_summary: Option<String>) -> Self {
        Self::Completed {
            verdict_summary,
            outputs: BTreeMap::new(),
        }
    }

    /// Convenience constructor for a failed step.
    pub fn failed(reason: impl Into<String>) -> Self {
        Self::Failed {
            reason: reason.into(),
        }
    }

    /// Convenience constructor for a skipped step.
    pub fn skipped(reason: impl Into<String>) -> Self {
        Self::Skipped {
            reason: reason.into(),
        }
    }
}

/// Read-only execution context delivered to a stateless [`StepHandler`].
///
/// ```
/// use vibe_workflow::exec::{ExecutionNode, ExecutionTree, NodeKind, StepContext};
/// let mut tree = ExecutionTree::new("wf-demo", "desk", None);
/// tree.push_node(ExecutionNode::pending("artifact:intent", NodeKind::Artifact, None, vec![]))?;
/// let node = tree.node("artifact:intent").ok_or("missing")?;
/// let ctx = StepContext {
///     session_id: &tree.session_id,
///     process_name: &tree.process_name,
///     change_id: tree.change_id.as_deref(),
///     node,
///     journal_index: 1,
///     verdict_input: None,
///     tree: &tree,
/// };
/// assert_eq!(ctx.node.id, "artifact:intent");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct StepContext<'a> {
    pub session_id: &'a str,
    pub process_name: &'a str,
    pub change_id: Option<&'a str>,
    pub node: &'a ExecutionNode,
    pub journal_index: u64,
    pub verdict_input: Option<&'a VerdictInput>,
    pub tree: &'a ExecutionTree,
}

/// Stateless handler that evaluates one pending execution node and returns a typed [`StepOutcome`].
///
/// ```
/// use vibe_workflow::exec::{ExecError, StepContext, StepHandler, StepOutcome};
/// struct PassAll;
/// impl StepHandler for PassAll {
///     fn execute(&self, ctx: &StepContext<'_>) -> Result<StepOutcome, ExecError> {
///         Ok(StepOutcome::completed(Some(format!("ran {}", ctx.node.id))))
///     }
/// }
/// ```
pub trait StepHandler {
    /// Evaluate `ctx.node` deterministically without mutating the supplied [`ExecutionTree`].
    fn execute(&self, ctx: &StepContext<'_>) -> Result<StepOutcome, ExecError>;
}

/// Serializable specification of one projected step from a PROP-088 [`Process`].
///
/// ```
/// use vibe_dialect::edition_process;
/// use vibe_workflow::exec::project_process_steps;
/// let process = edition_process("speckit", "1.4").ok_or("missing edition")?;
/// let specs = project_process_steps(&process)?;
/// assert_eq!(specs[0].id, "artifact:spec");
/// assert_eq!(specs[1].parent.as_deref(), Some("artifact:spec"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessStepSpec {
    pub id: String,
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

fn format_pattern(pattern: &FilePattern) -> String {
    match pattern {
        FilePattern::Literal(path) => path.clone(),
        FilePattern::Tree {
            directory,
            extension,
        } => format!("{directory}/**/*.{extension}"),
    }
}

fn artifact_step_id(id: &str) -> String {
    format!("artifact:{id}")
}

fn gate_step_id(id: &str) -> String {
    format!("gate:{id}")
}

/// Project an authored or standard PROP-088 [`Process`] graph into deterministic topologically
/// ordered [`ProcessStepSpec`] rows.
///
/// ```
/// use vibe_dialect::edition_process;
/// use vibe_workflow::exec::project_process_steps;
/// let process = edition_process("openspec", "2.2").ok_or("missing edition")?;
/// let steps = project_process_steps(&process)?;
/// let ids: Vec<&str> = steps.iter().map(|s| s.id.as_str()).collect();
/// assert_eq!(ids, ["artifact:proposal", "artifact:specs", "artifact:design", "artifact:tasks"]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE"
)]
pub fn project_process_steps(process: &Process) -> Result<Vec<ProcessStepSpec>, ExecError> {
    if process.name.trim().is_empty() {
        return Err(ExecError::ProcessProjection {
            detail: "process name must not be empty".into(),
        });
    }
    let mut index_by_id = BTreeMap::<&str, usize>::new();
    for (idx, artifact) in process.artifacts.iter().enumerate() {
        if artifact.id.trim().is_empty() {
            return Err(ExecError::ProcessProjection {
                detail: "artifact id must not be empty".into(),
            });
        }
        if index_by_id.insert(artifact.id.as_ref(), idx).is_some() {
            return Err(ExecError::ProcessProjection {
                detail: format!("duplicate artifact id `{}`", artifact.id),
            });
        }
    }
    for artifact in &process.artifacts {
        for need in &artifact.needs {
            if !index_by_id.contains_key(need.as_ref()) {
                return Err(ExecError::ProcessProjection {
                    detail: format!(
                        "artifact `{}` references unknown dependency `{need}`",
                        artifact.id
                    ),
                });
            }
        }
    }
    if let Some(cycle) = cycle_members(&process.artifacts) {
        return Err(ExecError::ProcessProjection {
            detail: format!("process artifact cycle: {}", cycle.join(", ")),
        });
    }

    // Kahn's algorithm with declaration-index priority for deterministic topological ordering.
    let count = process.artifacts.len();
    let mut in_degree = vec![0usize; count];
    let mut dependents = vec![Vec::<usize>::new(); count];
    let mut has_dependent = vec![false; count];
    for (idx, artifact) in process.artifacts.iter().enumerate() {
        let mut unique_needs = BTreeSet::new();
        for need in &artifact.needs {
            if let Some(&dep_idx) = index_by_id.get(need.as_ref())
                && unique_needs.insert(dep_idx)
            {
                in_degree[idx] += 1;
                dependents[dep_idx].push(idx);
                has_dependent[dep_idx] = true;
            }
        }
    }
    let mut ready = BTreeSet::new();
    for (idx, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            ready.insert(idx);
        }
    }
    let mut ordered_indices = Vec::with_capacity(count);
    while let Some(next_idx) = ready.pop_first() {
        ordered_indices.push(next_idx);
        for &child in &dependents[next_idx] {
            in_degree[child] -= 1;
            if in_degree[child] == 0 {
                ready.insert(child);
            }
        }
    }
    if ordered_indices.len() != count {
        return Err(ExecError::ProcessProjection {
            detail: "artifact graph did not resolve to a topological order".into(),
        });
    }

    let mut specs = Vec::with_capacity(count + process.gates.len());
    let mut terminal_artifacts = Vec::new();
    for idx in ordered_indices {
        let artifact = &process.artifacts[idx];
        let step_id = artifact_step_id(artifact.id.as_ref());
        let needs: Vec<String> = artifact
            .needs
            .iter()
            .map(|dep| artifact_step_id(dep.as_ref()))
            .collect();
        let parent = needs.first().cloned();
        let mut metadata = BTreeMap::new();
        metadata.insert("source_id".into(), artifact.id.to_string());
        if !artifact.patterns.is_empty() {
            let rendered = artifact
                .patterns
                .iter()
                .map(format_pattern)
                .collect::<Vec<_>>()
                .join(",");
            metadata.insert("patterns".into(), rendered);
        }
        if !has_dependent[idx] {
            terminal_artifacts.push(step_id.clone());
        }
        specs.push(ProcessStepSpec {
            id: step_id,
            kind: NodeKind::Artifact,
            parent,
            needs,
            metadata,
        });
    }

    let mut gate_ids = BTreeSet::new();
    for gate in &process.gates {
        if gate.id.trim().is_empty() || !gate_ids.insert(gate.id.as_ref()) {
            return Err(ExecError::ProcessProjection {
                detail: format!("invalid or duplicate gate id `{}`", gate.id),
            });
        }
        let mut metadata = BTreeMap::new();
        metadata.insert("source_id".into(), gate.id.to_string());
        let needs = match &gate.kind {
            GateKind::NoOpenQuestions => {
                metadata.insert("gate_kind".into(), "no-open-questions".into());
                terminal_artifacts.clone()
            }
            GateKind::PinsFresh => {
                metadata.insert("gate_kind".into(), "pins-fresh".into());
                terminal_artifacts.clone()
            }
            GateKind::NonEmptyArtifact { artifact } => {
                if !index_by_id.contains_key(artifact.as_ref()) {
                    return Err(ExecError::ProcessProjection {
                        detail: format!(
                            "gate `{}` references unknown artifact `{artifact}`",
                            gate.id
                        ),
                    });
                }
                metadata.insert("gate_kind".into(), "non-empty-artifact".into());
                metadata.insert("artifact".into(), artifact.to_string());
                vec![artifact_step_id(artifact.as_ref())]
            }
            GateKind::ReviewRecorded { pattern } => {
                metadata.insert("gate_kind".into(), "review-recorded".into());
                metadata.insert("pattern".into(), format_pattern(pattern));
                terminal_artifacts.clone()
            }
        };
        let parent = needs.first().cloned();
        specs.push(ProcessStepSpec {
            id: gate_step_id(gate.id.as_ref()),
            kind: NodeKind::Gate,
            parent,
            needs,
            metadata,
        });
    }

    Ok(specs)
}

/// Build a schema-1 [`ExecutionTree`] directly from a PROP-088 [`Process`].
///
/// ```
/// use vibe_dialect::edition_process;
/// use vibe_workflow::exec::build_tree_from_process;
/// let process = edition_process("speckit", "1.4").ok_or("missing edition")?;
/// let tree = build_tree_from_process("wf-demo", Some("chg-1".into()), &process)?;
/// assert_eq!(tree.process_name, "core");
/// assert_eq!(tree.nodes.len(), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn build_tree_from_process(
    session_id: impl Into<String>,
    change_id: Option<String>,
    process: &Process,
) -> Result<ExecutionTree, ExecError> {
    let specs = project_process_steps(process)?;
    let mut tree = ExecutionTree::new(session_id, process.name.to_string(), change_id);
    for spec in specs {
        let mut node = ExecutionNode::pending(spec.id, spec.kind, spec.parent, spec.needs);
        node.metadata = spec.metadata;
        tree.push_node(node)?;
    }
    tree.validate()?;
    Ok(tree)
}

/// Parse an authored PROP-088 TOML process definition and project it into an [`ExecutionTree`].
///
/// ```
/// use vibe_workflow::exec::build_tree_from_authored_toml;
/// let toml = "schema = 1\nname = 'desk'\n[[artifact]]\nid = 'proposal'\npatterns = ['proposal.md']\n[[gate]]\nid = 'check'\nkind = 'non-empty-artifact'\nartifact = 'proposal'\n";
/// let tree = build_tree_from_authored_toml("wf-demo", None, "desk", toml, None)?;
/// assert_eq!(tree.nodes.len(), 2);
/// assert_eq!(tree.nodes[1].id, "gate:check");
/// # Ok::<(), vibe_workflow::exec::ExecError>(())
/// ```
pub fn build_tree_from_authored_toml(
    session_id: impl Into<String>,
    change_id: Option<String>,
    process_name: &str,
    toml_text: &str,
    native_docs: Option<&[ChangeDocument]>,
) -> Result<ExecutionTree, ExecError> {
    let process = parse_authored_process(process_name, toml_text, native_docs).map_err(|err| {
        ExecError::ProcessProjection {
            detail: err.to_string(),
        }
    })?;
    build_tree_from_process(session_id, change_id, &process)
}
