use crate::error::WorkflowErrorCode;
use crate::model::{AutoControlMode, ControlLevel};
use serde::Deserialize;
use specmark::spec;
use vibe_safefs::Project;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS");

const SCHEMA: u32 = 1;
const POLICY_PATH: &str = "vibevm/workflow.toml";
const POLICY_CAP: usize = 64 * 1024;

/// The project's gate-creation defaults and scan-time telemetry policy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectPolicy {
    pub schema: u32,
    pub control_level: ControlLevel,
    pub allow_yolo_override: bool,
    pub auto_control: AutoControlMode,
    pub ratchet_baseline: String,
}

impl Default for ProjectPolicy {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            control_level: ControlLevel::default(),
            allow_yolo_override: true,
            auto_control: AutoControlMode::default(),
            ratchet_baseline: "vibevm/slop-ratchet.json".into(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    control_level: Option<ControlLevel>,
    allow_yolo_override: Option<bool>,
    auto_control: Option<AutoControlMode>,
    ratchet_baseline: Option<String>,
}

fn validate_baseline(path: &str) -> Result<(), WorkflowErrorCode> {
    if path
        .split('/')
        .all(|part| vibe_safefs::ensure_safe_component(part).is_ok())
    {
        Ok(())
    } else {
        Err(WorkflowErrorCode::InvalidState)
    }
}

impl ProjectPolicy {
    /// Read the consumer's policy through its held project root. Only absence
    /// selects built-in defaults; a malformed or unreadable file is an error.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
    pub fn load(root: &Project) -> Result<Self, WorkflowErrorCode> {
        let defaults = Self::default();
        let Some(bytes) = root
            .read_file_bounded(POLICY_PATH, POLICY_CAP)
            .map_err(|_| WorkflowErrorCode::InvalidState)?
        else {
            return Ok(defaults);
        };
        let text = std::str::from_utf8(&bytes).map_err(|_| WorkflowErrorCode::InvalidState)?;
        let doc: Document = toml::from_str(text).map_err(|_| WorkflowErrorCode::InvalidState)?;
        if doc.schema != SCHEMA {
            return Err(WorkflowErrorCode::InvalidState);
        }
        let ratchet_baseline = doc.ratchet_baseline.unwrap_or(defaults.ratchet_baseline);
        validate_baseline(&ratchet_baseline)?;
        Ok(Self {
            schema: doc.schema,
            control_level: doc.control_level.unwrap_or(defaults.control_level),
            allow_yolo_override: doc
                .allow_yolo_override
                .unwrap_or(defaults.allow_yolo_override),
            auto_control: doc.auto_control.unwrap_or(defaults.auto_control),
            ratchet_baseline,
        })
    }

    /// Resolve the level to store when creating a session. A resumed session
    /// uses its already committed level instead of consulting this policy again.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
    pub fn level(
        &self,
        cli: Option<ControlLevel>,
        session: Option<ControlLevel>,
    ) -> Result<ControlLevel, WorkflowErrorCode> {
        if cli == Some(ControlLevel::Yolo) && !self.allow_yolo_override {
            return Err(WorkflowErrorCode::InvalidState);
        }
        Ok(cli.or(session).unwrap_or(self.control_level))
    }

    /// Resolve the mode and project-relative baseline for this scan only.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
    pub fn scan(
        &self,
        mode: Option<AutoControlMode>,
        baseline: Option<&str>,
    ) -> Result<(AutoControlMode, String), WorkflowErrorCode> {
        let path = baseline.unwrap_or(&self.ratchet_baseline);
        validate_baseline(path)?;
        Ok((mode.unwrap_or(self.auto_control), path.to_owned()))
    }
}
