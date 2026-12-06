//! Deterministic forward-only execution runner over `Store::transact`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

use super::{
    handler::{StepContext, StepHandler, StepOutcome},
    tree::{
        EXECUTION_TREE_FILE, ExecError, ExecutionNode, ExecutionTree, NodeKind, NodeStatus,
        VerdictSummary,
    },
};
use crate::{
    error::{WorkflowErrorCode::*, WorkflowRefusal},
    model::{GateClass, StepOutcome as WorkflowStepOutcome, VerdictInput},
    portable::Bundle,
    prompt::StepPrompt,
    state::{MutationRequest, NextAction, Operation, Store, Workflow, sha256},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;

/// Result returned after one committed forward-only step execution.
///
/// ```
/// use vibe_workflow::exec::{ExecutionTree, NodeStatus, StepRunReport};
/// let report = StepRunReport {
///     session_id: "wf-demo".into(),
///     step_id: "artifact:intent".into(),
///     status: NodeStatus::Completed,
///     journal_index: 2,
///     generation: 2,
///     tree: ExecutionTree::new("wf-demo", "desk", None),
///     response: serde_json::json!({"ok": true}),
/// };
/// assert_eq!(report.generation, 2);
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StepRunReport {
    pub session_id: String,
    pub step_id: String,
    pub status: NodeStatus,
    pub journal_index: u64,
    pub generation: u64,
    pub tree: ExecutionTree,
    pub response: Value,
}

/// Deterministic forward-only replay runner backed by [`Store::transact`].
///
/// Every transition persists `execution_tree.json` atomically through the workflow store's
/// generation-locked transaction pipeline and refuses backward replay or duplicate mutation of
/// terminal nodes.
///
/// ```
/// use vibe_workflow::exec::ExecutionRunner;
/// let _ctor = ExecutionRunner::new;
/// ```
pub struct ExecutionRunner<'a> {
    store: &'a Store<'a>,
}

impl<'a> ExecutionRunner<'a> {
    /// Bind an execution runner to an existing workflow [`Store`].
    pub fn new(store: &'a Store<'a>) -> Self {
        Self { store }
    }

    /// Load the latest committed `execution_tree.json` for `session_id`, if present.
    pub fn load_tree(&self, session_id: &str) -> Result<Option<ExecutionTree>, ExecError> {
        let Some(bytes) = self
            .store
            .read_bundle_member(session_id, EXECUTION_TREE_FILE)?
        else {
            return Ok(None);
        };
        ExecutionTree::from_json_bytes(&bytes).map(Some)
    }

    /// Start a workflow session with an initial `execution_tree.json` in generation 1.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    pub fn start_with_tree(
        &self,
        req: &MutationRequest,
        base_revision: &str,
        tree: ExecutionTree,
    ) -> Result<(Value, ExecutionTree), ExecError> {
        let Operation::Start {
            track,
            control_level,
            ..
        } = req.op
        else {
            return Err(ExecError::InvalidTree {
                detail: "start_with_tree requires Operation::Start".into(),
            });
        };
        if tree.session_id != req.session_id {
            return Err(ExecError::InvalidTree {
                detail: "execution tree session_id does not match request session_id".into(),
            });
        }
        tree.validate()?;
        let tree_bytes = tree.canonical_bytes()?;
        let initial_step = tree
            .next_pending()
            .map(|n| n.id.clone())
            .unwrap_or_else(|| "complete".into());
        let completed = tree.is_complete();
        let response = self.store.transact(req, 0, None, |_| {
            let prompt = (!completed).then(|| StepPrompt {
                session_id: req.session_id.clone(),
                step_id: initial_step.clone(),
                predecessor_step_id: None,
                title: initial_step.clone(),
                body: format!("Execute step `{initial_step}`."),
                read_files: vec![],
                write_area: vec![],
                expected_evidence: vec![],
                gate_class: GateClass::Routine,
            });
            let workflow = Workflow {
                schema: 1,
                session_id: req.session_id.clone(),
                track,
                control_level,
                step_id: initial_step.clone(),
                predecessor_step_id: None,
                base_revision: base_revision.into(),
                outcome: if completed {
                    WorkflowStepOutcome::Completed
                } else {
                    WorkflowStepOutcome::IssuePrompt
                },
                prompt,
                repair_history: vec![],
                max_retries: 3,
            };
            let workflow_bytes = toml::to_string(&workflow)
                .map_err(|_| WorkflowRefusal::from(InvalidState))?
                .into_bytes();
            let bundle = Bundle::from([
                ("workflow.toml".into(), workflow_bytes),
                (
                    "candidates.toml".into(),
                    b"schema = 1\ncandidates = []\n".to_vec(),
                ),
                (EXECUTION_TREE_FILE.into(), tree_bytes.clone()),
            ]);
            let resp = json!({
                "session_id": workflow.session_id,
                "step_id": workflow.step_id,
                "outcome": workflow.outcome,
                "journal_index": tree.journal_index,
            });
            Ok((bundle, resp))
        })?;
        let committed = self.load_tree(&req.session_id)?.unwrap_or(tree);
        Ok((response, committed))
    }

    /// Execute one pending step deterministically via `handler` and commit the updated
    /// `execution_tree.json` through [`Store::transact`].
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    pub fn step(
        &self,
        req: &MutationRequest,
        observed: u64,
        step_id: &str,
        handler: &dyn StepHandler,
    ) -> Result<StepRunReport, ExecError> {
        let Operation::Next {
            action: NextAction::Ack,
            verdict_input,
            ..
        } = &req.op
        else {
            return Err(ExecError::InvalidTree {
                detail: "ExecutionRunner::step requires Operation::Next with action = ack".into(),
            });
        };
        if let Some(v) = verdict_input
            && !v.is_valid()
        {
            return Err(ExecError::InvalidVerdictInput {
                detail: "verdict_input failed validation".into(),
            });
        }
        let next_index = observed
            .checked_add(1)
            .ok_or_else(|| ExecError::InvalidTree {
                detail: "journal index overflow".into(),
            })?;

        // Fail-closed pre-check before entering the store: preserve idempotent replay of the exact
        // latest request, while rejecting backward replay or duplicate mutation with typed errors.
        let is_replay = self.store.is_latest_request(req)?;
        if !is_replay && let Some(existing) = self.load_tree(&req.session_id)? {
            if next_index <= existing.journal_index {
                return Err(ExecError::NonMonotonicReplay {
                    current: existing.journal_index,
                    requested: next_index,
                });
            }
            if let Some(node) = existing.node(step_id)
                && node.status != NodeStatus::Pending
            {
                return Err(ExecError::StepAlreadyTerminal {
                    step_id: step_id.into(),
                    status: node.status,
                });
            }
        }

        let captured_err: RefCell<Option<ExecError>> = RefCell::new(None);
        let outcome_cell: RefCell<Option<(NodeStatus, ExecutionTree)>> = RefCell::new(None);
        let result = self.store.transact(req, observed, None, |current| {
            let bundle = current.ok_or(SessionNotFound)?;
            let mut workflow: Workflow = toml::from_str(
                std::str::from_utf8(bundle.get("workflow.toml").ok_or(InvalidState)?)
                    .map_err(|_| InvalidState)?,
            )
            .map_err(|_| InvalidState)?;
            let tree_bytes = bundle.get(EXECUTION_TREE_FILE).ok_or(InvalidState)?;
            let mut tree = match ExecutionTree::from_json_bytes(tree_bytes) {
                Ok(t) => t,
                Err(err) => {
                    *captured_err.borrow_mut() = Some(err);
                    return Err(InvalidState.into());
                }
            };
            if next_index <= tree.journal_index {
                *captured_err.borrow_mut() = Some(ExecError::NonMonotonicReplay {
                    current: tree.journal_index,
                    requested: next_index,
                });
                return Err(StalePredecessor.into());
            }
            let Some(node_snapshot) = tree.node(step_id).cloned() else {
                *captured_err.borrow_mut() = Some(ExecError::UnknownStep {
                    step_id: step_id.into(),
                });
                return Err(InvalidState.into());
            };
            if node_snapshot.status != NodeStatus::Pending {
                *captured_err.borrow_mut() = Some(ExecError::StepAlreadyTerminal {
                    step_id: step_id.into(),
                    status: node_snapshot.status,
                });
                return Err(StalePredecessor.into());
            }
            for dep in &node_snapshot.needs {
                if !tree.node(dep).is_some_and(|d| d.status.is_satisfied()) {
                    *captured_err.borrow_mut() = Some(ExecError::PrerequisiteUnsatisfied {
                        step_id: step_id.into(),
                        dependency: dep.clone(),
                    });
                    return Err(PrerequisiteMissing.into());
                }
            }

            let mut running_view = tree.clone();
            if let Some(n) = running_view.nodes.iter_mut().find(|n| n.id == step_id) {
                n.status = NodeStatus::Running;
            }
            let running_node = running_view.node(step_id).ok_or(InvalidState)?;
            let ctx = StepContext {
                session_id: &tree.session_id,
                process_name: &tree.process_name,
                change_id: tree.change_id.as_deref(),
                node: running_node,
                journal_index: next_index,
                verdict_input: verdict_input.as_ref(),
                tree: &running_view,
            };
            let outcome = match handler.execute(&ctx) {
                Ok(out) => out,
                Err(err) => {
                    *captured_err.borrow_mut() = Some(err);
                    return Err(InvalidState.into());
                }
            };
            let (target_status, verdict_summary) = match outcome {
                StepOutcome::Completed {
                    verdict_summary, ..
                } => {
                    let summary = match verdict_input {
                        Some(v) => match VerdictSummary::from_input(v) {
                            Ok(mut s) => {
                                if s.summary.is_none() {
                                    s.summary = verdict_summary;
                                }
                                Some(s)
                            }
                            Err(err) => {
                                *captured_err.borrow_mut() = Some(err);
                                return Err(InvalidState.into());
                            }
                        },
                        None => Some(VerdictSummary::plain("completed", verdict_summary)),
                    };
                    (NodeStatus::Completed, summary)
                }
                StepOutcome::Failed { reason } => (
                    NodeStatus::Failed,
                    Some(VerdictSummary::plain("failed", Some(reason))),
                ),
                StepOutcome::Skipped { reason } => (
                    NodeStatus::Skipped,
                    Some(VerdictSummary::plain("skipped", Some(reason))),
                ),
            };
            if let Err(err) =
                tree.transition_node(step_id, next_index, target_status, verdict_summary)
            {
                *captured_err.borrow_mut() = Some(err);
                return Err(InvalidState.into());
            }

            workflow.predecessor_step_id = Some(workflow.step_id.clone());
            if let Some(next_node) = tree.next_pending() {
                workflow.step_id = next_node.id.clone();
                workflow.outcome = WorkflowStepOutcome::IssuePrompt;
                workflow.prompt = Some(StepPrompt {
                    session_id: workflow.session_id.clone(),
                    step_id: workflow.step_id.clone(),
                    predecessor_step_id: workflow.predecessor_step_id.clone(),
                    title: workflow.step_id.clone(),
                    body: format!("Execute step `{}`.", workflow.step_id),
                    read_files: vec![],
                    write_area: vec![],
                    expected_evidence: vec![],
                    gate_class: GateClass::Routine,
                });
            } else if tree.is_complete() {
                workflow.step_id = "complete".into();
                workflow.outcome = WorkflowStepOutcome::Completed;
                workflow.prompt = None;
            } else {
                workflow.outcome = WorkflowStepOutcome::RepairNeeded;
                workflow.prompt = None;
            }

            let mut next_bundle = bundle.clone();
            let encoded_tree = match tree.canonical_bytes() {
                Ok(b) => b,
                Err(err) => {
                    *captured_err.borrow_mut() = Some(err);
                    return Err(InvalidState.into());
                }
            };
            next_bundle.insert(EXECUTION_TREE_FILE.into(), encoded_tree);
            next_bundle.insert(
                "workflow.toml".into(),
                toml::to_string(&workflow)
                    .map_err(|_| WorkflowRefusal::from(InvalidState))?
                    .into_bytes(),
            );
            let mut resp = json!({
                "session_id": workflow.session_id,
                "executed_step": step_id,
                "step_id": workflow.step_id,
                "outcome": workflow.outcome,
                "journal_index": tree.journal_index,
            });
            if let Some(v) = verdict_input {
                resp["verdict_input"] = serde_json::to_value(v).map_err(|_| InvalidState)?;
            }
            *outcome_cell.borrow_mut() = Some((target_status, tree));
            Ok((next_bundle, resp))
        });

        let response = match result {
            Ok(resp) => resp,
            Err(store_err) => {
                if let Some(err) = captured_err.into_inner() {
                    return Err(err);
                }
                return Err(ExecError::Store(store_err));
            }
        };

        let generation = response["generation"]
            .as_u64()
            .ok_or_else(|| ExecError::InvalidTree {
                detail: "missing generation in committed response".into(),
            })?;
        let (status, tree) = match outcome_cell.into_inner() {
            Some(pair) => pair,
            None => {
                let loaded =
                    self.load_tree(&req.session_id)?
                        .ok_or_else(|| ExecError::InvalidTree {
                            detail: "committed generation lacks execution_tree.json".into(),
                        })?;
                let status = loaded.node(step_id).map(|n| n.status).ok_or_else(|| {
                    ExecError::UnknownStep {
                        step_id: step_id.into(),
                    }
                })?;
                (status, loaded)
            }
        };
        Ok(StepRunReport {
            session_id: req.session_id.clone(),
            step_id: step_id.into(),
            status,
            journal_index: tree.journal_index,
            generation,
            tree,
            response,
        })
    }

    /// Deterministically replay a sequence of pending steps forward from `from_journal_index`.
    ///
    /// Refuses if `from_journal_index` lags behind the committed `execution_tree.json` index.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    pub fn replay_forward(
        &self,
        session_id: &str,
        from_journal_index: u64,
        steps: &[(String, Option<VerdictInput>)],
        handler: &dyn StepHandler,
    ) -> Result<ExecutionTree, ExecError> {
        let mut tree = self
            .load_tree(session_id)?
            .ok_or_else(|| ExecError::InvalidTree {
                detail: "session has no execution_tree.json".into(),
            })?;
        if from_journal_index < tree.journal_index {
            return Err(ExecError::NonMonotonicReplay {
                current: tree.journal_index,
                requested: from_journal_index,
            });
        }
        for (step_id, verdict_input) in steps {
            let (generation, predecessor) = self.store.current_generation_and_step(session_id)?;
            let req = MutationRequest {
                schema: 1,
                session_id: session_id.into(),
                expected_predecessor: Some(predecessor),
                issued_generation: Some(generation),
                op: Operation::Next {
                    action: NextAction::Ack,
                    evidence_sha256: Some(sha256(step_id.as_bytes())),
                    selections: Default::default(),
                    verdict_input: verdict_input.clone(),
                },
            };
            let report = self.step(&req, generation, step_id, handler)?;
            tree = report.tree;
        }
        Ok(tree)
    }
}

/// Record a `frontier::next` transition and optional [`VerdictInput`] into `execution_tree.json`
/// inside the bundle being committed by `Store::transact`.
pub(crate) fn record_frontier_step(
    prior: &Bundle,
    req: &MutationRequest,
    observed: u64,
    mut out: (Bundle, Value),
) -> Result<(Bundle, Value), WorkflowRefusal> {
    let verdict_input = match &req.op {
        Operation::Next { verdict_input, .. } => verdict_input.as_ref(),
        _ => None,
    };
    if verdict_input.is_none() && !prior.contains_key(EXECUTION_TREE_FILE) {
        return Ok(out);
    }
    let (bundle, response) = (&mut out.0, &mut out.1);
    let wf_bytes = bundle.get("workflow.toml").ok_or(InvalidState)?;
    let wf_text = std::str::from_utf8(wf_bytes).map_err(|_| InvalidState)?;
    let workflow: Workflow = toml::from_str(wf_text).map_err(|_| InvalidState)?;
    let mut tree = match bundle.get(EXECUTION_TREE_FILE) {
        Some(bytes) => ExecutionTree::from_json_bytes(bytes).map_err(|_| InvalidState)?,
        None => {
            let track = serde_json::to_value(workflow.track)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "workflow".into());
            ExecutionTree::new(workflow.session_id.clone(), track, None)
        }
    };
    let next_index = observed.checked_add(1).ok_or(InvalidState)?;
    let base_step = req
        .expected_predecessor
        .as_deref()
        .unwrap_or(&workflow.step_id);
    let node_id = match tree.node(base_step) {
        None => {
            tree.push_node(ExecutionNode::pending(
                base_step,
                NodeKind::Step,
                None,
                vec![],
            ))
            .map_err(|_| InvalidState)?;
            base_step.to_owned()
        }
        Some(existing) if existing.status == NodeStatus::Pending => base_step.to_owned(),
        Some(_) => {
            let attempt = format!("{base_step}#attempt-{next_index}");
            tree.push_node(ExecutionNode::pending(
                &attempt,
                NodeKind::Step,
                Some(base_step.into()),
                vec![],
            ))
            .map_err(|_| InvalidState)?;
            attempt
        }
    };
    let target_status = match workflow.outcome {
        WorkflowStepOutcome::RepairNeeded | WorkflowStepOutcome::HaltedRepeat => NodeStatus::Failed,
        _ => NodeStatus::Completed,
    };
    let summary = match verdict_input {
        Some(v) => Some(VerdictSummary::from_input(v).map_err(|_| InvalidState)?),
        None => Some(VerdictSummary::plain(
            if target_status == NodeStatus::Failed {
                "repair-needed"
            } else {
                "acknowledged"
            },
            None,
        )),
    };
    tree.transition_node(&node_id, next_index, target_status, summary)
        .map_err(|_| InvalidState)?;
    if workflow.outcome != WorkflowStepOutcome::Completed
        && workflow.step_id != node_id
        && tree.node(&workflow.step_id).is_none()
    {
        tree.push_node(ExecutionNode::pending(
            &workflow.step_id,
            NodeKind::Step,
            Some(node_id),
            vec![],
        ))
        .map_err(|_| InvalidState)?;
    }
    let bytes = tree.canonical_bytes().map_err(|_| InvalidState)?;
    bundle.insert(EXECUTION_TREE_FILE.into(), bytes);
    if let Some(v) = verdict_input {
        response["verdict_input"] = serde_json::to_value(v).map_err(|_| InvalidState)?;
    }
    Ok(out)
}
