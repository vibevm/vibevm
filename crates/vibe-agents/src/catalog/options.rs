#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#options"
);
use super::preflight::Check;
use crate::Tier1Agent::{self as Agent, *};
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionMode {
    Ask,
    AcceptEdits,
    Auto,
    FullAccess,
    #[default]
    #[serde(alias = "own")]
    Default,
}
impl PermissionMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::AcceptEdits => "accept-edits",
            Self::Auto => "auto",
            Self::FullAccess => "full-access",
            Self::Default => "default",
        }
    }
    pub fn resolve(per_agent: Option<Self>, global: Option<Self>) -> Self {
        per_agent.or(global).unwrap_or_default()
    }
}
#[derive(Default, Clone, Copy, Debug)]
pub struct TeamPolicySeam {
    pub full_access_restricted: bool,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Preferences {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub speed: Option<String>,
    pub permission_mode: PermissionMode,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub is_default: bool,
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub fast: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Catalog {
    pub agent: Agent,
    pub permissions: Option<Vec<PermissionMode>>,
    pub model_input: bool,
    pub models: Vec<Model>,
    pub unavailable: Option<String>,
}
const LEVELS: [&str; 10] = [
    "off",
    "minimal",
    "low",
    "medium",
    "high",
    "xhigh",
    "max",
    "ultra",
    "persistent",
    "auto",
];
fn levels(range: std::ops::Range<usize>) -> Vec<String> {
    LEVELS[range].iter().map(|s| s.to_string()).collect()
}
impl Catalog {
    pub fn new(check: &Check, policy: TeamPolicySeam) -> Self {
        use PermissionMode::{AcceptEdits, Ask, Auto, FullAccess};
        let agent = check.agent;
        let mut modes = match agent {
            Claude | Qwen | Agy => vec![Ask, AcceptEdits, Auto, FullAccess],
            Codex => vec![Ask, Auto, FullAccess],
            OpenCode => vec![Ask, FullAccess],
            Hermes => vec![Ask, AcceptEdits, FullAccess],
            Pi => vec![],
        };
        if policy.full_access_restricted {
            modes.retain(|m| *m != FullAccess)
        }
        let models = match agent {
            Codex => vec![Model {
                id: "gpt-5.6-luna".into(),
                efforts: levels(2..6),
                default_effort: Some("medium".into()),
                fast: true,
                ..Model::default()
            }],
            Claude => ["sonnet", "opus", "haiku"]
                .into_iter()
                .map(|id| Model {
                    id: id.into(),
                    efforts: if id == "haiku" { vec![] } else { levels(2..5) },
                    fast: id == "opus",
                    ..Model::default()
                })
                .collect(),
            _ => vec![],
        };
        Self {
            agent,
            permissions: (agent != Pi).then_some(modes),
            model_input: !matches!(agent, Qwen | Hermes) || check.model_flag,
            models,
            unavailable: None,
        }
    }
    pub fn settings_line(&self, ru: bool) -> Option<String> {
        (!self.model_input).then(|| {
            let name = self.agent.display_name();
            if ru {
                format!("Модель: в настройках {name}")
            } else {
                format!("Model: in {name} settings")
            }
        })
    }
    pub fn effective(&self, m: PermissionMode) -> PermissionMode {
        if m == PermissionMode::Default || self.permissions.as_ref().is_some_and(|p| p.contains(&m))
        {
            m
        } else {
            PermissionMode::Ask
        }
    }
    fn listing(&self, id: &str) -> Model {
        self.models
            .iter()
            .find(|m| m.id == id)
            .cloned()
            .unwrap_or_else(|| Model {
                id: id.into(),
                efforts: match self.agent {
                    Codex => levels(1..9),
                    Claude | Agy | OpenCode => levels(2..7),
                    Pi => levels(0..6),
                    _ => vec![],
                },
                ..Model::default()
            })
    }
    pub fn restore(&self, saved: &Preferences) -> Preferences {
        let mut p = saved.clone();
        p.permission_mode = self.effective(p.permission_mode);
        if !self.model_input {
            p.model = None
        }
        let Some(id) = &p.model else {
            p.effort = None;
            p.speed = None;
            return p;
        };
        let model = self.listing(id);
        if let Some(e) = &p.effort
            && !model.efforts.contains(e)
        {
            let rank = |s: &str| LEVELS.iter().position(|v| *v == s).unwrap_or_default();
            p.effort = if self.agent == Pi {
                model
                    .efforts
                    .iter()
                    .min_by_key(|s| (rank(s) < rank(e), rank(s).abs_diff(rank(e))))
                    .cloned()
            } else {
                model.default_effort
            }
        }
        if p.speed.is_some() && (!model.fast || p.speed.as_deref() != Some("fast")) {
            p.speed = Some("default".into())
        }
        p
    }
    pub fn validate(
        &self,
        input: &Preferences,
        creating: bool,
    ) -> Result<Preferences, &'static str> {
        let mut p = input.clone();
        p.permission_mode = self.effective(p.permission_mode);
        let Some(id) = p.model.as_deref() else {
            if p.effort.is_some() || p.speed.is_some() {
                return Err("--effort and --speed require --model");
            }
            return Ok(p);
        };
        if !self.model_input || creating && self.agent == OpenCode {
            return Err("unsupported_option");
        }
        if id.is_empty()
            || id.starts_with('-')
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
            || self.agent == Pi
                && !id
                    .split_once('/')
                    .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
            || self.agent == OpenCode && id.contains('#') && p.effort.is_some()
        {
            return Err("invalid_argument");
        }
        let model = self.listing(id);
        if p.effort
            .as_ref()
            .is_some_and(|e| !model.efforts.contains(e))
            || p.speed
                .as_deref()
                .is_some_and(|s| s != "default" && !(s == "fast" && model.fast))
        {
            return Err("invalid_argument");
        }
        if self.agent == Codex && !model.is_default {
            p.effort = p.effort.or(model.default_effort);
            p.speed.get_or_insert("default".into());
        }
        if self.agent == Agy
            && p.effort.is_some()
            && !id.contains(':')
            && let Some((family, suffix)) = id.rsplit_once('-')
            && LEVELS.contains(&suffix)
        {
            p.model = Some(family.into())
        }
        Ok(p)
    }
}
/// A transport failure belongs to the caller; a provider failure stays on its row.
pub fn discover(
    checks: &[Check],
    policy: TeamPolicySeam,
    mut query: impl FnMut(Agent) -> Result<Vec<Model>, String>,
) -> Vec<Catalog> {
    checks
        .iter()
        .filter(|c| c.launchable())
        .map(|c| {
            let mut row = Catalog::new(c, policy);
            if row.model_input {
                match query(c.agent) {
                    Ok(models) => row.models = models,
                    Err(reason) => row.unavailable = Some(reason),
                }
            }
            row
        })
        .collect()
}
