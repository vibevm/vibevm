use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING");

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ControlLevel {
    Strict,
    #[default]
    YoloArchGuard,
    Yolo,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateClass {
    Routine,
    Architectural,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AutoControlMode {
    #[default]
    Advisory,
    EnforceRatchet,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepOutcome {
    IssuePrompt,
    RepairNeeded,
    AwaitingOwner,
    HaltedRepeat,
    Completed,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StorageKind {
    #[default]
    Private,
    Shared,
    Custom,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkflowTrack {
    Bridge,
    Upgrade,
    Deslop,
    Import,
    Adopt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalProvenance {
    HumanConfirmed,
    AutoRoutine,
    AutoYolo,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CandidateDisposition {
    EssentialContract,
    MergeDuplicate,
    DemoteToDesign,
    RetireZombie,
    TautologyDrop,
    DriftConflict,
    DeferUnchanged,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OptimizationPass {
    Dce,
    Dse,
    Dte,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpecSmellKind {
    ImplementationLeakage,
    TautologyFluff,
    NormDuplication,
    ZombieSpec,
    ContextObesity,
    RubberStampEdge,
    HollowVerification,
}

fn no_float_value(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Number(n) => !n.is_f64(),
        serde_json::Value::Array(items) => items.iter().all(no_float_value),
        serde_json::Value::Object(map) => map.values().all(no_float_value),
        _ => true,
    }
}

/// Structured headless verdict input supplied strictly on `workflow next`.
///
/// Never accepted on `workflow decide`, which requires an Ed25519 detached proof.
///
/// ```
/// use vibe_workflow::model::VerdictInput;
/// let input: VerdictInput = serde_json::from_str(r#"{"verdict":"pass","summary":"checks ok"}"#)?;
/// assert_eq!(input.verdict, "pass");
/// assert!(input.is_valid());
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerdictInput {
    pub verdict: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub evidence: BTreeMap<String, serde_json::Value>,
}

impl VerdictInput {
    /// Validate that the verdict token, optional summary, and canonical evidence map are well-formed.
    ///
    /// ```
    /// use vibe_workflow::model::VerdictInput;
    /// let empty = VerdictInput { verdict: "   ".into(), summary: None, evidence: Default::default() };
    /// assert!(!empty.is_valid());
    /// ```
    pub fn is_valid(&self) -> bool {
        let verdict = self.verdict.trim();
        !verdict.is_empty()
            && self.verdict.len() <= 128
            && !self.verdict.chars().any(char::is_control)
            && self.summary.as_deref().is_none_or(|s| {
                !s.trim().is_empty() && !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
            })
            && self.evidence.iter().all(|(k, v)| {
                !k.is_empty() && !k.chars().any(char::is_control) && no_float_value(v)
            })
    }

    /// Return a portable workflow refusal if the verdict input violates its schema invariants.
    ///
    /// ```
    /// use vibe_workflow::model::VerdictInput;
    /// let ok = VerdictInput { verdict: "pass".into(), summary: None, evidence: Default::default() };
    /// assert!(ok.validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), crate::error::WorkflowRefusal> {
        if self.is_valid() {
            Ok(())
        } else {
            Err(crate::error::WorkflowErrorCode::InvalidState.into())
        }
    }

    /// Format a compact single-line summary combining verdict and optional prose summary.
    ///
    /// ```
    /// use vibe_workflow::model::VerdictInput;
    /// let ok = VerdictInput { verdict: "pass".into(), summary: Some("all green".into()), evidence: Default::default() };
    /// assert_eq!(ok.summary_line(), "pass: all green");
    /// ```
    pub fn summary_line(&self) -> String {
        match &self.summary {
            Some(summary) => format!("{}: {summary}", self.verdict),
            None => self.verdict.clone(),
        }
    }
}
