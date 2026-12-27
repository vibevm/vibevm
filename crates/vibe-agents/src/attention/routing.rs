#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#routing");
use crate::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::LazyLock,
};

#[derive(Default, Debug, Clone, Copy)]
pub enum Language {
    #[default]
    Ru,
    En,
}
#[derive(Debug, Clone, Copy)]
pub enum Osc {
    Nine,
    SevenSevenSeven,
}
impl Osc {
    fn detect(env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let program = env("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
        let term = env("TERM").unwrap_or_default().to_ascii_lowercase();
        let present = |name| env(name).is_some_and(|s| !s.is_empty());
        if matches!(
            program.as_str(),
            "iterm.app"
                | "iterm2"
                | "wezterm"
                | "ghostty"
                | "windows terminal"
                | "windows_terminal"
                | "conemu"
                | "kitty"
        ) || matches!(
            term.as_str(),
            "xterm-kitty" | "xterm-ghostty" | "wezterm" | "kitty" | "ghostty" | "conemu"
        ) || [
            "WT_SESSION",
            "KITTY_WINDOW_ID",
            "WEZTERM_EXECUTABLE",
            "GHOSTTY_RESOURCES_DIR",
            "ITERM_SESSION_ID",
            "ConEmuPID",
            "ConEmuANSI",
        ]
        .into_iter()
        .any(present)
        {
            Some(Self::Nine)
        } else if present("VTE_VERSION")
            || matches!(program.as_str(), "vte" | "rxvt" | "foot")
            || matches!(term.split('-').next(), Some("rxvt" | "foot" | "vte"))
        {
            Some(Self::SevenSevenSeven)
        } else {
            None
        }
    }

    /// Frame only after local policy gates. Bound both input scanning and output.
    pub fn format_notification(self, title: &str, body: &str) -> String {
        fn field(value: &str, limit: usize) -> String {
            value
                .chars()
                .take(4096)
                .filter(|c| !c.is_control())
                .take(limit)
                .map(|c| if c == ';' { ',' } else { c })
                .collect()
        }
        let title = field(title, 96);
        let body = field(body, 180);
        match self {
            Self::Nine => format!("\x1b]9;{title}: {body}\x1b\\"),
            Self::SevenSevenSeven => format!("\x1b]777;notify;{title};{body}\x1b\\"),
        }
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct DeliveryConfig {
    pub language: Language,
    pub bell: bool,
    pub title: bool,
    /// Set only after opt-in and terminal capability negotiation.
    pub osc: Option<Osc>,
    pub suppress_when_focused: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    #[default]
    Current,
    Unknown,
    Superseded,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Context {
    pub filtered: bool,
    pub coordinator_only: bool,
    /// Inherited until an explicit top-level placement or removal of the owner.
    pub below_home: bool,
    pub no_live_or_fresh_evidence: bool,
    pub surface: Surface,
    pub list_only: bool,
    pub outside_set: bool,
    pub muted: bool,
    /// Local silence, including terminal Do Not Disturb. Does not mute remote fan-out.
    pub local_muted: bool,
    pub on_stage: bool,
    pub focused: bool,
    pub bot: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    Filtered,
    CoordinatorOnly,
    BelowHome,
    NotLive,
    Unknown,
    Superseded,
    Muted,
    AlreadyRead,
    Quiet,
    Cooldown,
    Focused,
}
impl Context {
    pub fn gate(self) -> Result<(), Rejection> {
        use Rejection::*;
        if self.filtered {
            Err(Filtered)
        } else if self.coordinator_only {
            Err(CoordinatorOnly)
        } else if self.below_home {
            Err(BelowHome)
        } else if self.no_live_or_fresh_evidence {
            Err(NotLive)
        } else {
            match self.surface {
                Surface::Unknown => Err(Unknown),
                Surface::Superseded => Err(Superseded),
                Surface::Current => Ok(()),
            }
        }
    }
    pub fn present(self, last_input: Option<u64>, now: u64) -> bool {
        self.focused && self.on_stage && last_input.is_some_and(|t| t <= now && now - t < 180_000)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub workspace: WorkspaceRef,
    pub agent_id: AgentId,
    pub turn_id: Option<TurnId>,
    pub session_id: Option<SessionId>,
    pub structured: bool,
    pub state_started_ms: u64,
}
impl From<&AgentStatusRecord> for Target {
    fn from(r: &AgentStatusRecord) -> Self {
        Self {
            workspace: r.owner.workspace.clone(),
            agent_id: r.owner.id.clone(),
            turn_id: r.turn_id.clone(),
            session_id: r.owner.session_id.clone(),
            structured: r.owner.structured,
            state_started_ms: r.state_started_ms,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionNotification {
    pub target: Target,
    pub attention_state: AttentionState,
    pub outcome: Option<TurnOutcome>,
    pub ask_kind: Option<AskKind>,
    pub summary: String,
    pub body: String,
}
#[derive(Default, Debug)]
pub struct Delivery {
    /// Request to create the inbox event before emitting any effects.
    pub unread: bool,
    pub rejection: Option<Rejection>,
    pub bell: Option<char>,
    pub osc: Option<String>,
    pub phone: Option<AttentionNotification>,
}

pub fn plain_text(input: &str, bot: bool, fallback: &str) -> String {
    static LINKS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"!?\[([^\]]*)\]\([^)]*\)|<@[^|>]+\|([^>]+)>").unwrap());
    let mut budget = 4096;
    let bounded:String=input.chars().take_while(|c|{budget-=c.len_utf16() as i32;budget>=0}).map(|c|if c.is_control() || matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{206f}'){' '}else{c}).collect();
    let clean = LINKS
        .replace_all(&bounded, "$1$2")
        .replace(['*', '`', '~'], "");
    let text = clean
        .split_whitespace()
        .filter(|s| !bot || *s != "VIBE_SILENT")
        .map(|s| s.trim_matches(['#', '>', '_']))
        .filter(|s| !s.is_empty() && !s.chars().all(|c| c == '-'))
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return fallback.to_owned();
    }
    if text.chars().count() > 180 {
        text.chars().take(179).chain(['…']).collect()
    } else {
        text
    }
}

/// Accepted local effects. Consume either the synchronous return or this FIFO, not both.
#[derive(Debug)]
pub struct PendingDelivery {
    pub notification: AttentionNotification,
    pub at_ms: u64,
    pub bell: Option<char>,
    pub osc: Option<String>,
}

pub const DELIVERY_CAPACITY: usize = 256;

#[derive(Default)]
pub struct Router {
    pub config: DeliveryConfig,
    policy: Option<super::policy::Policy>,
    notified: Option<NotifiedTarget>,
    pending: VecDeque<PendingDelivery>,
    recent: VecDeque<(Target, AttentionState, u64)>,
    bells: BTreeMap<AgentId, u64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifiedTarget {
    pub target: Target,
    pub state: AttentionState,
    pub at_ms: u64,
}

impl Router {
    pub fn last_notified(&self) -> Option<&NotifiedTarget> {
        self.notified.as_ref()
    }

    /// A delayed acknowledgement must not erase a newer alert.
    pub fn acknowledge(&mut self, notified: &NotifiedTarget) -> bool {
        self.notified.take_if(|last| last == notified).is_some()
    }

    /// First backtick or ё consumes the alert; never jump across sets or to a replaced turn.
    pub fn take_waiting_target(
        &mut self,
        snapshot: &StatusSnapshot,
        scope: Option<&super::SetScope>,
    ) -> Option<Target> {
        if let Some(last) = self.notified.take()
            && scope.is_none_or(|set| set.contains(&last.target.agent_id))
            && snapshot
                .rows
                .iter()
                .any(|r| r.attention_state == last.state && Target::from(r) == last.target)
        {
            return Some(last.target);
        }
        let id = super::waiting_order(snapshot, scope).into_iter().next()?;
        snapshot
            .rows
            .iter()
            .find(|r| r.owner.id == id)
            .map(Target::from)
    }

    fn retire(&mut self, id: &AgentId) {
        self.notified.take_if(|last| &last.target.agent_id == id);
        self.pending
            .retain(|entry| &entry.notification.target.agent_id != id);
    }

    /// Oldest first. Overflow evicts the oldest entry, never the durable unread mark.
    pub fn drain_deliveries(&mut self) -> Vec<PendingDelivery> {
        self.pending.drain(..).collect()
    }

    pub fn apply_preferences(&mut self, agents: &toml::Table) {
        self.apply_with_env(agents, |name| std::env::var(name).ok());
    }
    fn apply_with_env(&mut self, agents: &toml::Table, env: impl Fn(&str) -> Option<String>) {
        let policy = super::policy::Policy::read(agents);
        self.config.osc = ["asking", "failed", "review", "shell-bell"]
            .iter()
            .any(|e| policy.notifies(e))
            .then(|| Osc::detect(env))
            .flatten();
        self.config.bell = policy.bell;
        self.config.title = policy.title;
        self.config.suppress_when_focused = true;
        self.policy = Some(policy);
        self.bells.clear();
        self.pending.clear();
        self.notified = None;
    }
    pub fn window_title(&self, summary: &super::BadgeSummary) -> Option<String> {
        super::format_window_title(summary, self.config.language, self.config.title)
    }

    /// Bootstrap without replaying prior notifications. Route subsequent upserts only.
    pub fn seed(&mut self, snapshot: &StatusSnapshot, now: u64) {
        self.recent.clear();
        self.bells.clear();
        self.pending.clear();
        self.notified = None;
        for row in &snapshot.rows {
            if actionable(row) {
                self.remember(row, now)
            }
        }
    }
    fn forget(&mut self, id: &AgentId) {
        self.recent.retain(|(t, _, _)| &t.agent_id != id);
    }
    fn remember(&mut self, row: &AgentStatusRecord, now: u64) {
        self.forget(&row.owner.id);
        if self.recent.len() == 50 {
            self.recent.pop_front();
        }
        self.recent
            .push_back((row.into(), row.attention_state, now));
    }
    pub fn event(
        &mut self,
        event: &StatusEvent,
        c: Context,
        already_read: bool,
        now: u64,
    ) -> Delivery {
        match event {
            StatusEvent::Upsert(row) => self.route(row, c, already_read, now),
            StatusEvent::Removed(id) => {
                self.forget(id);
                self.retire(id);
                self.bells.remove(id);
                Delivery::default()
            }
            _ => Delivery::default(),
        }
    }
    /// Refresh status and badge independently even when delivery is suppressed.
    pub fn route(
        &mut self,
        r: &AgentStatusRecord,
        c: Context,
        already_read: bool,
        now: u64,
    ) -> Delivery {
        let mut out = Delivery::default();
        if already_read
            || !actionable(r)
            || (c.on_stage && c.focused)
            || c.surface == Surface::Superseded
        {
            self.retire(&r.owner.id);
        }
        if let Err(reason) = c.gate() {
            out.rejection = Some(reason);
            return out;
        }
        if !actionable(r) {
            self.forget(&r.owner.id);
            return out;
        }
        self.bells.remove(&r.owner.id);
        let target = Target::from(r);
        let d = &r.lead.details;
        let message = if r.attention_state == AttentionState::Asking {
            d.interactive_prompt.as_deref().or(d.prompt.as_deref())
        } else {
            d.last_assistant_message.as_deref()
        }
        .unwrap_or_default();
        out.unread = !already_read && !c.list_only && !(c.on_stage && c.focused);
        out.rejection = if already_read {
            Some(Rejection::AlreadyRead)
        } else if self.policy.is_some() && c.focused && c.on_stage {
            Some(Rejection::Focused)
        } else if c.muted
            || self
                .policy
                .as_ref()
                .is_some_and(|p| !p.allows(r, c.outside_set))
        {
            Some(Rejection::Muted)
        } else if c.bot && message.trim() == "VIBE_SILENT" {
            Some(Rejection::Quiet)
        } else if self.recent.iter().any(|(t, s, at)| {
            t.agent_id == target.agent_id
                && t.workspace.host == target.workspace.host
                && t.turn_id == target.turn_id
                && t.session_id == target.session_id
                && (t.turn_id.is_some() || t.state_started_ms == target.state_started_ms)
                && *s == r.attention_state
                && now.abs_diff(*at) < 5000
        }) {
            Some(Rejection::Cooldown)
        } else {
            None
        };
        if out.rejection.is_some() {
            return out;
        }
        self.remember(r, now);
        let label = r.label();
        let summary = match self.config.language {
            Language::Ru => label.ru,
            Language::En => label.en,
        };
        let name = r.owner.provider.map_or("vibevm", Tier1Agent::display_name);
        let body = plain_text(message, c.bot, &format!("{name} {summary}."));
        if c.focused && c.on_stage {
            out.rejection = Some(Rejection::Focused)
        } else if !c.local_muted {
            out.bell = self.config.bell.then_some('\x07');
            out.osc = self.config.osc.map(|protocol| {
                let agent: String = target.agent_id.0.chars().take(48).collect();
                protocol.format_notification(&format!("{agent} · {summary}"), &body)
            });
        }
        let notification = AttentionNotification {
            target,
            attention_state: r.attention_state,
            outcome: r.outcome,
            ask_kind: r.ask_kind,
            summary,
            body,
        };
        if out.rejection.is_none() && !c.local_muted {
            if self.pending.len() == DELIVERY_CAPACITY {
                self.pending.pop_front();
            }
            self.notified = Some(NotifiedTarget {
                target: notification.target.clone(),
                state: notification.attention_state,
                at_ms: now,
            });
            self.pending.push_back(PendingDelivery {
                notification: notification.clone(),
                at_ms: now,
                bell: out.bell,
                osc: out.osc.clone(),
            });
        }
        out.phone = Some(notification);
        out
    }
    /// True means write the raw unread marker immediately, not at expiry.
    pub fn terminal_bell(&mut self, id: &AgentId, c: Context, now: u64) -> bool {
        if c.gate().is_err() || c.on_stage || c.list_only {
            return false;
        }
        if !c.muted
            && self
                .policy
                .as_ref()
                .is_none_or(|p| p.notifies("shell-bell"))
        {
            self.bells.entry(id.clone()).or_insert(now);
        }
        true
    }
    /// Supply the current live split title, never a cached workspace title.
    pub fn poll_bell(
        &mut self,
        id: &AgentId,
        title: &str,
        c: Context,
        absorbed_or_pending: bool,
        awaiting_detail: bool,
        now: u64,
    ) -> Option<String> {
        let age = now.saturating_sub(*self.bells.get(id)?);
        if age < 250 || (awaiting_detail && !absorbed_or_pending && age < 1500) {
            return None;
        }
        self.bells.remove(id);
        (!absorbed_or_pending && c.gate().is_ok() && !c.muted && !c.local_muted && !c.on_stage)
            .then(|| plain_text(title, false, "vibevm"))
    }
}
fn actionable(row: &AgentStatusRecord) -> bool {
    matches!(
        row.attention_state,
        AttentionState::Asking | AttentionState::Failed | AttentionState::Review
    )
}

#[test]
fn terminal_capabilities_frame_live_deliveries() {
    let mut engine = StatusEngine::default();
    assert!(engine.register(
        PaneOwner {
            id: "lead".into(),
            workspace: WorkspaceRef {
                host: "h".into(),
                worktree_id: "w".into()
            },
            provider: Some(Tier1Agent::Pi),
            pid: None,
            session_id: Some("session".into()),
            launch_token: "private".into(),
            structured: true,
            local: true,
        },
        0
    ));
    let mut row = engine.snapshot().rows.remove(0);
    row.attention_state = AttentionState::Asking;
    for (key, value, prefix) in [
        ("TERM_PROGRAM", "iTerm.app", "\x1b]9;"),
        ("WT_SESSION", "1", "\x1b]9;"),
        ("TERM", "xterm-kitty", "\x1b]9;"),
        ("VTE_VERSION", "7000", "\x1b]777;notify;"),
        ("TERM", "foot-extra", "\x1b]777;notify;"),
        ("TERM", "rxvt-unicode", "\x1b]777;notify;"),
        ("TERM", "xterm-256color", ""),
    ] {
        let env = |name: &str| (name == key).then(|| value.to_owned());
        let mut router = Router::default();
        router.apply_with_env(&toml::Table::new(), env);
        router.route(&row, Context::default(), false, 1);
        let frame = router.drain_deliveries().pop().unwrap().osc;
        if prefix.is_empty() {
            assert!(frame.is_none());
        } else {
            let frame = frame.unwrap();
            assert!(frame.starts_with(&format!("{prefix}lead · ")) && frame.ends_with("\x1b\\"));
        }
        router.apply_with_env(&toml::from_str("attention.enabled=false").unwrap(), env);
        assert!(router.config.osc.is_none());
    }
}
