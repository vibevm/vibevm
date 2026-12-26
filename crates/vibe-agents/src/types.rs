#![deny(unsafe_code)]
//! Shared normalized wire types. Times ending in `_ms` use local monotonic milliseconds.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#ownership"
);
use serde::{Deserialize, Serialize};
macro_rules! identities { ($($id:ident),*) => { $(
#[derive(Debug,Clone,PartialEq,Eq,PartialOrd,Ord,Hash,Serialize,Deserialize)]
#[serde(transparent)]
pub struct $id(pub String);
impl From<&str> for $id {fn from(s:&str)->Self{Self(s.into())}}
impl From<String> for $id {fn from(s:String)->Self{Self(s)}}
)* } }
identities!(AgentId, HostId, SessionId, TurnId, ToolUseId);
macro_rules! values { ($($id:ident {$($v:ident),*})*) => { $(
#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Hash,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum $id {$($v),*}
)* } }
values! {
BaseState{Working,Blocked,Waiting,Done}
AskKind{Question,Permission,Input}
TurnOutcome{Success,Failure,Interruption,Refusal,OutputLimit,UsageLimit}
AttentionState{Asking,Failed,Review,Working,Unknown,Idle,Exited}
RailGroup{WaitingForYou,ReadyForReview,Working,Finished}
SignalSource{ManagedHook,Osc7501,CorrelatedNotify,Osc9Hint,ScreenHint,ProcessActivity,ProcessExit}
Confidence{High,Medium,Low}
ChildKind{Command,Agent,Monitor}
Residency{Foreground,Background}
WorkingMode{Monitoring,Background}
ProgramState{Working,Blocked,Done,Idle,Error,Clear}
ProgramKind{Auth,Permission,Question}
HookEdge{SessionStart,TurnStart,Update,ToolEnd,Stop,StopFailure,Interrupt,Cancel,Supersede,Quit,SessionEnd}
Transition{PromptSubmitted,TurnFinished,Errored,NeedsInput,Rest}
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier1Agent {
    Claude,
    Codex,
    OpenCode,
    Qwen,
    Hermes,
    Pi,
    Agy,
}
impl Tier1Agent {
    pub const ALL: [Self; 7] = [
        Self::Claude,
        Self::Codex,
        Self::OpenCode,
        Self::Qwen,
        Self::Hermes,
        Self::Pi,
        Self::Agy,
    ];
    pub fn slug(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Qwen => "qwen",
            Self::Hermes => "hermes",
            Self::Pi => "pi",
            Self::Agy => "agy",
        }
    }
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
            Self::Qwen => "Qwen Code",
            Self::Hermes => "Hermes",
            Self::Pi => "Pi",
            Self::Agy => "Antigravity",
        }
    }
    pub fn from_app(s: &str) -> Option<Self> {
        match s {
            "claude-code" => Some(Self::Claude),
            "opencode2" => Some(Self::OpenCode),
            "omp" => Some(Self::Pi),
            "antigravity" => Some(Self::Agy),
            "qwen-code" => Some(Self::Qwen),
            _ => Self::ALL.into_iter().find(|a| a.slug() == s),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRef {
    pub host: HostId,
    pub worktree_id: String,
}
/// Host attribution is authoritative; tab maps supply only a fallback.
impl WorkspaceRef {
    pub fn resolve(reported: Option<Self>, tab: Self) -> Self {
        reported.unwrap_or(tab)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneOwner {
    pub id: AgentId,
    pub workspace: WorkspaceRef,
    pub provider: Option<Tier1Agent>,
    pub pid: Option<u32>,
    pub session_id: Option<SessionId>,
    pub launch_token: String,
    pub structured: bool,
    pub local: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChildStatus {
    pub id: String,
    pub agent_type: Option<String>,
    pub kind: ChildKind,
    pub residency: Option<Residency>,
    pub state: BaseState,
    pub ask_kind: Option<AskKind>,
    pub monitoring: bool,
}
/// A complete lead observation, before child folding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeadStatus {
    pub state: BaseState,
    #[serde(flatten)]
    pub details: Details,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Details {
    #[serde(rename = "exec_mode")]
    pub working_mode: Option<WorkingMode>,
    pub ask_kind: Option<AskKind>,
    pub outcome: Option<TurnOutcome>,
    pub failure: Option<serde_json::Value>,
    #[serde(rename = "turn_boundary")]
    pub session_boundary: bool,
    pub prompt: Option<String>,
    pub tool_name: Option<String>,
    pub tool_input: Option<String>,
    pub agent_type: Option<String>,
    pub model: Option<String>,
    pub last_assistant_message: Option<String>,
    pub interactive_prompt: Option<String>,
    #[serde(rename = "bg_commands")]
    pub background_commands: Vec<String>,
    pub children: Vec<ChildStatus>,
    pub tool_use_id: Option<ToolUseId>,
    pub changed_files: bool,
}
impl LeadStatus {
    pub fn new(state: BaseState) -> Self {
        Self {
            state,
            details: Details::default(),
        }
    }
}
/// Produced by authenticated adapters. Use TurnStart for a new prompt and ToolEnd for matching resumes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookInputEvent {
    pub id: AgentId,
    pub provider: Tier1Agent,
    pub pid: Option<u32>,
    pub launch_token: String,
    pub session_id: Option<SessionId>,
    pub continues: Option<SessionId>,
    pub turn_id: Option<TurnId>,
    pub edge: HookEdge,
    pub lead: LeadStatus,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramStatus {
    pub state: ProgramState,
    pub kind: Option<ProgramKind>,
    pub progress: Option<u8>,
    pub message: Option<String>,
    pub title: Option<String>,
    pub observed_at_ms: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineRecord {
    pub intent_ms: u64,
    pub disputed: BaseState,
    pub hook: Option<HookInputEvent>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentStatusRecord {
    pub owner: PaneOwner,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_cwd: Option<String>,
    pub turn_id: Option<TurnId>,
    pub lead: LeadStatus,
    pub base_state: BaseState,
    pub ask_kind: Option<AskKind>,
    pub working_mode: Option<WorkingMode>,
    pub outcome: Option<TurnOutcome>,
    pub attention_state: AttentionState,
    pub unseen: bool,
    pub checked: bool,
    pub changed_files: bool,
    pub ended: bool,
    pub resume_kept: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_retired: Option<bool>,
    pub restored_unconfirmed: bool,
    pub fresh: bool,
    pub quarantine: Option<QuarantineRecord>,
    pub source: Option<SignalSource>,
    pub confidence: Confidence,
    pub program_status: Option<ProgramStatus>,
    pub child_hold_lapsed: bool,
    pub received_ms: u64,
    pub state_started_ms: u64,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusSnapshot {
    pub rows: Vec<AgentStatusRecord>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusEvent {
    Upsert(Box<AgentStatusRecord>),
    Removed(AgentId),
    Transition(AgentId, Transition),
    Hint(AgentId, SignalSource, Confidence),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionLabel {
    pub ru: String,
    pub en: String,
    pub glyph: char,
    pub group: RailGroup,
}
impl AgentStatusRecord {
    pub fn label(&self) -> AttentionLabel {
        use AttentionState::*;
        use RailGroup as G;
        let (ru, en, glyph, group) = match self.attention_state {
            Asking => {
                let (ru, en) = match self.ask_kind {
                    Some(AskKind::Question) => ("ждёт вас · вопрос", "waiting for you · question"),
                    Some(AskKind::Permission) => {
                        ("ждёт вас · разрешение", "waiting for you · permission")
                    }
                    _ => ("ждёт вас · ввод", "waiting for you · input"),
                };
                (ru, en, '!', G::WaitingForYou)
            }
            Failed if self.outcome == Some(TurnOutcome::Interruption) => {
                ("прерван", "interrupted", '×', G::WaitingForYou)
            }
            Failed if self.outcome == Some(TurnOutcome::Refusal) => {
                ("отказ модели", "model refusal", '×', G::WaitingForYou)
            }
            Failed if self.outcome == Some(TurnOutcome::OutputLimit) => (
                "упёрся в лимит ответа",
                "hit output limit",
                '×',
                G::WaitingForYou,
            ),
            Failed if self.outcome == Some(TurnOutcome::UsageLimit) => (
                "лимит аккаунта",
                "account usage limit",
                '×',
                G::WaitingForYou,
            ),
            Failed => ("упал", "failed", '×', G::WaitingForYou),
            Review => (
                "готов к проверке",
                "ready for review",
                '✓',
                G::ReadyForReview,
            ),
            Working
                if self.working_mode == Some(WorkingMode::Background)
                    || self.lead.details.working_mode == Some(WorkingMode::Background)
                    || !self.lead.details.background_commands.is_empty()
                    || self.lead.details.children.iter().any(|c| {
                        c.state == BaseState::Working
                            && (self.lead.state != BaseState::Working
                                || c.residency == Some(Residency::Background))
                    }) =>
            {
                (
                    "работает · в фоне",
                    "working · in background",
                    '●',
                    G::Working,
                )
            }
            Working => ("работает", "working", '●', G::Working),
            Unknown => ("неизвестно", "unknown", '?', G::Working),
            Idle => ("простаивает", "idle", '○', G::Finished),
            Exited => ("завершён", "exited", '–', G::Finished),
        };
        AttentionLabel {
            ru: ru.into(),
            en: en.into(),
            glyph,
            group,
        }
    }
}
