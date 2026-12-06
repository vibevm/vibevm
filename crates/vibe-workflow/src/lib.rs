//! Transport-neutral workflow types shared by delivery adapters.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING");

/// Discover the selected consumer's optional stack tools without running them.
/// ```
/// use vibe_workflow::accelerator::inspect;
/// let root = tempfile::tempdir()?;
/// assert!(inspect(root.path()).iter().all(|stack| !stack.available));
/// # Ok::<(), std::io::Error>(())
/// ```
pub mod accelerator;

/// Observe adoption without initializing a workflow.
/// ```
/// let root = tempfile::tempdir()?;
/// let report = vibe_workflow::diagnose::diagnose(root.path()).map_err(|code| std::io::Error::other(code.to_string()))?;
/// assert_eq!(report.domains[0].level, "unknown");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub mod diagnose;

/// Encode the canonical report shared by workflow transports.
/// ```
/// let report = vibe_workflow::envelope::encode(Ok(serde_json::json!({"ok": true})), |_| {})?;
/// assert_eq!(report.text, r#"{"ok":true}"#);
/// # Ok::<(), serde_json::Error>(())
/// ```
pub mod envelope;

/// Portable refusals and their stable reason codes.
/// ```
/// use vibe_workflow::error::WorkflowErrorCode;
/// assert_eq!(WorkflowErrorCode::StaleApproval.as_str(), "WF-STALE-APPROVAL");
/// ```
pub mod error;

/// Deterministic forward-only execution tree, PROP-088 process bridge, and replay runner.
/// ```
/// use vibe_workflow::exec::{ExecutionTree, EXECUTION_TREE_FILE};
/// assert_eq!(EXECUTION_TREE_FILE, "execution_tree.json");
/// assert_eq!(ExecutionTree::new("wf-demo", "desk", None).journal_index, 0);
/// ```
pub mod exec;

/// Resolve workflow policy for a project without modifying its files.
///
/// ```
/// use vibe_workflow::{control::ProjectPolicy, model::ControlLevel};
///
/// let policy = ProjectPolicy::default();
/// assert_eq!(policy.level(None, None), Ok(ControlLevel::YoloArchGuard));
/// ```
pub mod control;

/// Canonical effect documents and detached receipts.
/// ```
/// use vibe_workflow::decision::EffectAction;
/// assert_eq!(serde_json::to_value(EffectAction::Retire)?, "retire");
/// # Ok::<(), serde_json::Error>(())
/// ```
pub mod decision;

/// Read-only observations for the selected workflow change and revision.
/// ```
/// use vibe_workflow::frontier::observe;
/// assert!(observe(std::path::Path::new("."), None, "HEAD", "2026-12-03")?.is_none());
/// # Ok::<(), vibe_workflow::frontier::Blocked>(())
/// ```
pub mod frontier;

/// Observe a recipe and resolve its owner gate.
/// ```
/// use vibe_workflow::gates::GatePlan;
/// assert_ne!(GatePlan::AwaitingOwner, GatePlan::Automatic(vibe_workflow::model::ApprovalProvenance::AutoRoutine));
/// ```
pub mod gates;

/// The closed workflow vocabularies.
/// ```
/// use vibe_workflow::model::ControlLevel;
/// assert_eq!(ControlLevel::default(), ControlLevel::YoloArchGuard);
/// ```
pub mod model;

/// Held-destination checks for portable workflow bundles.
/// ```
/// use vibe_workflow::portable::Bundle;
/// let generation = Bundle::from([("workflow.toml".into(), b"revision = 1".to_vec())]);
/// assert_eq!(generation.len(), 1);
/// ```
pub mod portable;

mod publication;
#[cfg(all(test, unix))]
mod import {
    mod tests;
}
#[cfg(all(test, unix))]
mod relocation {
    mod tests;
}

/// A step as issued by the driver, before transport-specific rendering.
/// ```
/// use vibe_workflow::prompt::StepPrompt;
/// fn title(step: &StepPrompt) -> &str { &step.title }
/// ```
pub mod prompt;

/// Generation-based workflow persistence and replay.
/// ```
/// use vibe_workflow::state::session_id;
/// assert_eq!(session_id("pilot")?.len(), 67);
/// # Ok::<(), vibe_workflow::error::WorkflowRefusal>(())
/// ```
pub mod state;

/// Count raw observations without running a provider or changing the consumer.
/// ```
/// let root = tempfile::tempdir()?;
/// let scan = vibe_workflow::slop::snapshot(root.path(), ".", "HEAD").map_err(|code| std::io::Error::other(code.to_string()))?;
/// assert_eq!(scan.schema, 1);
/// # Ok::<(), std::io::Error>(())
/// ```
pub mod slop;

/// Read-only previews for individual adoption tracks.
/// ```
/// use vibe_workflow::tracks::import_dialect::preview_dialect;
/// ```
pub mod tracks;

/// Offline verification of detached decisions against the local owner's pinned keys.
/// ```
/// use vibe_workflow::trust::TrustStore;
/// // No argument can redirect trust lookup to the project or session.
/// let _load = TrustStore::load;
/// ```
pub mod trust;
