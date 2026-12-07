//! Stack capabilities and their evidence, independent of delivery transport.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM");

mod ai_native;
pub(crate) mod findings;
mod intake;
pub use findings::{VerifiedCapture, intake_capture};
use std::path::Path;
use vibe_safefs::Project;

/// Resolve capabilities and read historical observations below the selected node.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM"
)]
pub fn inspect(root: &Path) -> Vec<StackObservation> {
    let Ok(project) = Project::open(root) else {
        return ["rust", "typescript", "go"]
            .map(|stack| StackObservation {
                stack: stack.into(),
                coordinate: format!("org.vibevm.ai-native/{stack}-ai-native"),
                available: false,
                version: None,
                facilities: vec![],
                brownfield_protocol: None,
            })
            .into();
    };
    let mut rows = ai_native::inspect(project.root_path());
    for row in &mut rows {
        intake::files(&project, row);
    }
    rows
}

#[allow(dead_code)]
pub(crate) fn inspect_with(
    project: &Project,
    selected: Option<&vibe_workspace::SelectedWorkspace>,
) -> Vec<StackObservation> {
    let mut rows = ai_native::inspect_with(selected);
    for row in &mut rows {
        intake::files(project, row);
    }
    rows
}
use serde::{Deserialize, Serialize};

/// One family's resolution for the selected consumer, even when unavailable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackObservation {
    /// Language family, in lower case.
    pub stack: String,
    /// Qualified aggregator package name.
    pub coordinate: String,
    /// Installed aggregator version, absent for an unresolved closure.
    pub version: Option<String>,
    /// Whether the consumer has a verified closure, independent of tool support.
    pub available: bool,
    /// Tools with known contracts in this installed release.
    pub facilities: Vec<Facility>,
    /// Canonical protocol URI, only when witnessed in the resolved core slot.
    pub brownfield_protocol: Option<String>,
}

/// A capability descriptor, not a record that its command ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Facility {
    /// Stable facility name.
    pub name: String,
    /// Advertised command prefix; callers supply scope or other required arguments.
    pub argv: Vec<String>,
    /// Workspace-relative identity of the selected consumer.
    pub subject: String,
    /// Expected report path relative to the consumer, if file-backed.
    pub source: Option<String>,
    /// Measurement state, independent of capability availability.
    pub state: MeasurementState,
    /// Producer-native value, absent until supported by evidence.
    pub value: Option<serde_json::Value>,
    /// Revision independently established for the measured subject.
    #[serde(default)]
    pub subject_revision: Option<String>,
    /// Digest of the bytes that supplied the measurement.
    #[serde(default)]
    pub source_sha256: Option<String>,
}

/// Whether a facility's value is supported by evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeasurementState {
    /// No usable observation for this subject.
    Unknown,
    /// A separately verified observation, never supplied by discovery alone.
    Observed,
}
