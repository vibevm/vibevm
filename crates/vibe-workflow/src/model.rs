use serde::{Deserialize, Serialize};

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
