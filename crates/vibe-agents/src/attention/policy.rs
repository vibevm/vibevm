#![deny(unsafe_code)]
use crate::{AgentStatusRecord, AttentionState};
use toml::Value;

pub(super) struct Policy {
    enabled: bool,
    notify: Vec<String>,
    hosts: Vec<String>,
    muted_workspace: bool,
    workspaces: Vec<String>,
    outside: String,
    pub bell: bool,
    pub title: bool,
}
impl Policy {
    pub fn read(agents: &toml::Table) -> Self {
        let get = |key: &str| agents.get("attention")?.get(key);
        let list = |key: &str| {
            get(key)?.as_array().map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
        };
        Self {
            enabled: get("enabled").and_then(Value::as_bool).unwrap_or(true),
            notify: if let Some(flags) = get("notify").and_then(Value::as_table) {
                [
                    ("asking", true),
                    ("review", true),
                    ("failed", true),
                    ("shell-bell", false),
                ]
                .into_iter()
                .filter(|(key, default)| {
                    flags.get(*key).and_then(Value::as_bool).unwrap_or(*default)
                })
                .map(|(key, _)| key.to_owned())
                .collect()
            } else {
                list("notify")
                    .unwrap_or_else(|| ["asking", "review", "failed"].map(String::from).into())
            },
            hosts: list("muted_hosts").unwrap_or_default(),
            muted_workspace: get("muted_workspaces").and_then(Value::as_bool) == Some(true),
            workspaces: list("muted_workspaces").unwrap_or_default(),
            outside: get("call_outside_set")
                .and_then(Value::as_str)
                .unwrap_or("failures")
                .into(),
            bell: get("bell").and_then(Value::as_bool) == Some(true),
            title: get("window_title").and_then(Value::as_bool) == Some(true),
        }
    }
    pub fn notifies(&self, event: &str) -> bool {
        self.enabled && !self.muted_workspace && self.notify.iter().any(|e| e == event)
    }
    pub fn allows(&self, row: &AgentStatusRecord, outside: bool) -> bool {
        let workspace = &row.owner.workspace;
        let event = match row.attention_state {
            AttentionState::Asking => "asking",
            AttentionState::Review => "review",
            AttentionState::Failed => "failed",
            _ => return false,
        };
        self.notifies(event)
            && !self.hosts.contains(&workspace.host.0)
            && !self.workspaces.contains(&workspace.worktree_id)
            && (!outside
                || self.outside == "always"
                || self.outside == "failures" && event == "failed")
    }
}

#[test]
fn registered_notifications_and_legacy_array() {
    let t =
        toml::from_str("[attention.notify]\nasking=false\nreview=true\nshell-bell=true").unwrap();
    let p = Policy::read(&t);
    assert!(!p.notifies("asking") && p.notifies("review") && p.notifies("shell-bell"));
    let p = Policy::read(&toml::from_str("attention.notify=[\"asking\"]").unwrap());
    assert!(p.notifies("asking") && !p.notifies("review"));
}
