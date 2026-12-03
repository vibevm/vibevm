use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING");

// Keep the diagnostic token identical across serde, Display and scalar callers.
macro_rules! reason_codes {
    ($($variant:ident => $token:literal, $reason:literal, $fix:literal;)+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        pub enum WorkflowErrorCode {
            $(#[serde(rename = $token)] $variant,)+
        }
        impl WorkflowErrorCode {
            pub fn as_str(self) -> &'static str { match self { $(Self::$variant => $token,)+ } }
            fn reason(self) -> &'static str { match self { $(Self::$variant => $reason,)+ } }
            fn fix(self) -> &'static str { match self { $(Self::$variant => $fix,)+ } }
        }
    }
}

reason_codes! {
    SessionNotFound => "WF-SESSION-NOT-FOUND", "session not found", "check the session ID";
    InvalidState => "WF-INVALID-STATE", "invalid workflow state or policy", "check the state and project policy against their schemas";
    StalePredecessor => "WF-STALE-PREDECESSOR", "step predecessor changed", "read status and use the committed step ID";
    StaleApproval => "WF-STALE-APPROVAL", "approved effects changed", "review the current effect manifest and obtain fresh approval";
    ApprovalRequired => "WF-APPROVAL-REQUIRED", "owner confirmation is missing", "request confirmation for the current manifest digest";
    UnsafePath => "WF-UNSAFE-PATH", "path is not safe for this operation", "use a relative path inside the granted root";
    SecretDetected => "WF-SECRET-DETECTED", "outgoing content is private", "remove sensitive content before publication";
    ConcurrentAdvance => "WF-CONCURRENT-ADVANCE", "another writer advanced the session", "read the committed result before retrying";
    WriteAreaViolation => "WF-WRITE-AREA-VIOLATION", "changes fall outside the step write area", "reconcile the out-of-area changes before advancing";
    RepeatHalt => "WF-REPEAT-HALT", "the repair repeated or exhausted its retries", "supply the missing input before resuming the step";
    SkepticRequired => "WF-SKEPTIC-REQUIRED", "independent review is missing", "obtain an independent review of the proposed change";
    BehavioralWitnessMissing => "WF-BEHAVIORAL-WITNESS-MISSING", "behavioral evidence is missing", "record the observed check for this revision";
    RatchetRegression => "WF-RATCHET-REGRESSION", "a measurement regressed against the baseline", "correct the regression or record a reviewed exception";
    UnsupportedTrack => "WF-UNSUPPORTED-TRACK", "track is not supported", "select a supported workflow track";
    PrerequisiteMissing => "WF-PREREQUISITE-MISSING", "a workflow prerequisite is missing", "supply the required input before retrying";
    MissingSelection => "WF-MISSING-SELECTION", "no domain-owner selection is recorded", "ask the domain owner to select the candidate";
    PromptNotFound => "WF-PROMPT-NOT-FOUND", "no such committed prompt", "check the prompt name, session and step ID";
}

impl fmt::Display for WorkflowErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The only evidence a portable refusal may expose.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum WorkflowRefusalDetails {
    None,
    #[non_exhaustive]
    OutsideWriteArea {
        #[serde(
            serialize_with = "serialize_paths",
            deserialize_with = "deserialize_paths"
        )]
        paths: Vec<String>,
    },
}

fn safe_path(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && !path.contains(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn sorted_paths(mut paths: Vec<String>) -> Result<Vec<String>, WorkflowErrorCode> {
    if !paths.iter().all(|p| safe_path(p)) {
        return Err(WorkflowErrorCode::UnsafePath);
    }
    paths.sort_unstable();
    paths.dedup();
    Ok(paths)
}

fn serialize_paths<S: Serializer>(paths: &[String], serializer: S) -> Result<S::Ok, S::Error> {
    if !paths.iter().all(|p| safe_path(p)) || paths.windows(2).any(|p| p[0] >= p[1]) {
        return Err(serde::ser::Error::custom("invalid portable paths"));
    }
    paths.serialize(serializer)
}

fn deserialize_paths<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    sorted_paths(Vec::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// A portable diagnostic, independent of the transport that delivers it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, thiserror::Error)]
#[serde(deny_unknown_fields)]
#[error("{code}: {}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE ; fix: {}", .code.reason(), .code.fix())]
pub struct WorkflowRefusal {
    pub code: WorkflowErrorCode,
    pub details: WorkflowRefusalDetails,
}

impl WorkflowRefusal {
    /// Report out-of-area edits without including local filesystem details.
    pub fn outside_write_area(paths: Vec<String>) -> Result<Self, Self> {
        Ok(Self {
            code: WorkflowErrorCode::WriteAreaViolation,
            details: WorkflowRefusalDetails::OutsideWriteArea {
                paths: sorted_paths(paths)?,
            },
        })
    }
}

impl From<WorkflowErrorCode> for WorkflowRefusal {
    fn from(code: WorkflowErrorCode) -> Self {
        Self {
            code,
            details: WorkflowRefusalDetails::None,
        }
    }
}
