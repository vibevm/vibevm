use crate::model::GateClass;
use serde::{Deserialize, Serialize};
use specmark::spec;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING");

/// The committed instruction; delivering it does not acknowledge the step.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING")]
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepPrompt {
    pub session_id: String,
    pub step_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predecessor_step_id: Option<String>,
    pub title: String,
    pub body: String,
    pub read_files: Vec<String>,
    pub write_area: Vec<String>,
    pub expected_evidence: Vec<String>,
    pub gate_class: GateClass,
}
