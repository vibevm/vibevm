#![deny(unsafe_code)]
use super::{Access, AgentSettings, LayeredRaw, Platform, Preferences, REGISTER};
use crate::{
    loader::Layer,
    schema::register::{Descriptor, descriptor},
};
use toml::{Table, Value};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    ForbiddenLayer,
    InvalidValue,
    UnknownKey,
    HumanOnly,
    InvalidTable,
}
#[derive(Debug, thiserror::Error)]
#[error("{layer:?} {key}: {problem:?} ({expected})")]
pub struct SettingsIssue {
    pub layer: Layer,
    pub key: String,
    pub problem: Problem,
    pub expected: String,
}
impl SettingsIssue {
    pub(super) fn new(
        layer: Layer,
        key: &str,
        problem: Problem,
        expected: impl Into<String>,
    ) -> Self {
        Self {
            layer,
            key: key.to_owned(),
            problem,
            expected: expected.into(),
        }
    }
    pub(super) fn message(&self) -> &'static str {
        match self.problem {
            Problem::ForbiddenLayer => "agents: use personal settings",
            _ => "agents: invalid settings",
        }
    }
}
fn insert(t: &mut Table, key: &str, v: Value) {
    if let Some((head, rest)) = key.split_once('.') {
        let next = t.entry(head).or_insert_with(|| Value::Table(Table::new()));
        insert(next.as_table_mut().expect("registered namespace"), rest, v)
    } else {
        t.insert(key.to_owned(), v);
    }
}
pub(super) fn defaults(platform: Platform) -> Table {
    let mut t = Table::new();
    for row in REGISTER.iter().filter(|r| r.access != Access::External) {
        if let Some(v) = row.default_for(platform) {
            insert(&mut t, row.relative(), v)
        }
    }
    t
}
fn sensitive(v: &Value) -> bool {
    match v {
        Value::Table(t) => t.iter().any(|(key, value)| {
            let k = key.to_ascii_lowercase().replace(['-', '_'], "");
            [
                "secret",
                "credential",
                "password",
                "apikey",
                "token",
                "cookie",
                "privatekey",
                "authorization",
                "permission",
                "consent",
                "trust",
            ]
            .iter()
            .any(|s| k.contains(s))
                || sensitive(value)
        }),
        Value::Array(a) => a.iter().any(sensitive),
        _ => false,
    }
}
fn valid_rule(v: &Value) -> bool {
    v.as_table().is_some_and(|t| {
        (t.contains_key("call") || t.contains_key("priority"))
            && t.iter().all(|(k, v)| match k.as_str() {
                "call" => matches!(v.as_str(), Some("never" | "always" | "failures")),
                "priority" => matches!(v.as_str(), Some("high" | "normal" | "low")),
                "agent" | "kind" | "task" | "label" | "worktree" | "set" | "state" => v.is_str(),
                _ => false,
            })
    })
}
fn valid(row: &Descriptor, v: &Value) -> bool {
    row.rule.valid(v)
        && match row.relative() {
            "newMenuOrder" | "newMenuHidden" | "quickCommands" => {
                crate::portable::valid(row.relative(), v)
            }
            "attention.digest_minutes" => matches!(v.as_integer(), Some(0 | 15 | 30 | 60)),
            "attention.rules" => v.as_array().unwrap().iter().all(valid_rule),
            "links.unc_hosts" => v.as_array().unwrap().iter().all(|s| {
                let s = s.as_str().unwrap();
                !s.is_empty()
                    && s.len() <= 253
                    && s.split('.').all(|label| {
                        !label.is_empty()
                            && label.len() <= 63
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                    })
            }),
            "hosts.default_host" => v
                .as_str()
                .is_some_and(|s| s.trim() == s && !s.chars().any(char::is_control)),
            "automations.webhook_listen" => v
                .as_str()
                .is_some_and(|s| s.is_empty() || s.parse::<std::net::SocketAddr>().is_ok()),
            "repo.workspace_cleanup_policy" => {
                v.as_str() == Some("off")
                    || v.as_table().is_some_and(|t| {
                        t.len() == 7
                            && t.iter().all(|(k, x)| {
                                descriptor(&format!("agents.cleanup.{k}"))
                                    .is_some_and(|d| d.rule.valid(x))
                            })
                    })
            }
            _ => true,
        }
}
pub(super) fn normalize(row: &Descriptor, v: &Value) -> Value {
    use crate::schema::register::{CARD_ORDER, Rule};
    match (row.relative(), row.rule) {
        ("keep_awake", _) => crate::portable::awake(v),
        ("editor.diff_default_view", _) if v.as_str() == Some("split") => "side-by-side".into(),
        ("agent_teams_mode", _) if v.as_str() == Some("native-panes") => "native-panes-shim".into(),
        ("links.click_mode", _) if v.as_str() == Some("menu") => "actions".into(),
        ("cleanup.keep_ignored_files", _) if v.is_bool() => if v.as_bool() == Some(true) {
            "any-local-files"
        } else {
            "uncommitted"
        }
        .into(),
        ("wordSeparators", _) if v.as_str() == Some("") => {
            row.default_for(Platform::current()).unwrap()
        }
        (
            "chat.idle_stop_minutes" | "orchestration.worker_nesting_limit" | "vibe.ui.language",
            _,
        ) if !row.rule.valid(v) => row.default_for(Platform::current()).unwrap(),
        ("git.worktree_create_timeout", Rule::Number(min, max, default)) => {
            v.as_integer().unwrap_or(default).clamp(min, max).into()
        }
        ("scrollback", Rule::Number(min, max, _)) if v.is_integer() => {
            v.as_integer().unwrap().clamp(min, max).into()
        }
        (
            "list_group_by" | "workspaces.inline_agent_detail" | "workspaces.project_order_by",
            Rule::Choice(choices),
        ) if v.is_str() && !row.rule.valid(v) => choices[0].into(),
        (_, Rule::Card) if row.rule.valid(v) => Value::Array(
            CARD_ORDER
                .iter()
                .filter(|&&key| {
                    matches!(key, "status" | "unread")
                        || v.as_array()
                            .unwrap()
                            .iter()
                            .any(|x| x.as_str() == Some(key))
                })
                .map(|&s| Value::from(s))
                .collect(),
        ),
        _ => v.clone(),
    }
}
// The legacy list was exhaustive: omitted events are explicitly off, not inherited.
pub(super) fn notification_flags(value: &Value) -> Option<Table> {
    if !crate::schema::register::Rule::Events.valid(value) {
        return None;
    }
    let events = value.as_array()?;
    Some(
        REGISTER
            .iter()
            .filter_map(|row| {
                let name = row.relative().strip_prefix("attention.notify.")?;
                Some((
                    name.to_owned(),
                    events.iter().any(|e| e.as_str() == Some(name)).into(),
                ))
            })
            .collect(),
    )
}
fn overlay(
    out: &mut Table,
    layer: Layer,
    table: &Table,
    prefix: &str,
) -> Result<(), SettingsIssue> {
    for (name, value) in table {
        let key = format!("{prefix}.{name}");
        if name.contains('.') && prefix != "agents.cleanup" {
            continue;
        }
        if key == "agents.attention.notify" && value.is_array() {
            let flags = notification_flags(value).ok_or_else(|| {
                SettingsIssue::new(
                    layer,
                    &key,
                    Problem::InvalidValue,
                    "known notification events",
                )
            })?;
            overlay(out, layer, &flags, &key)?;
            continue;
        }
        let canonical = match key.as_str() {
            "agents.load_link_preview" | "agents.links.load_link_preview" => {
                "agents.links.load_preview"
            }
            "agents.keepAwake" if !table.contains_key("keep_awake") => "agents.keep_awake",
            "agents.keepDisplayOn" if !table.contains_key("keep_display_on") => {
                "agents.keep_display_on"
            }
            _ => &key,
        };
        let Some(row) = descriptor(canonical) else {
            let child = format!("{key}.");
            if REGISTER.iter().any(|d| d.key.starts_with(&child)) {
                let sub = value.as_table().ok_or_else(|| {
                    SettingsIssue::new(layer, &key, Problem::InvalidTable, "expected table")
                })?;
                if key == "agents.cleanup"
                    && (sub.len() != 7 || sub.keys().any(|k| k.contains('.')))
                {
                    return Err(SettingsIssue::new(
                        layer,
                        &key,
                        Problem::InvalidTable,
                        "complete seven-rule cleanup policy",
                    ));
                }
                overlay(out, layer, sub, &key)?;
            } else if prefix == "agents.cleanup" {
                return Err(SettingsIssue::new(
                    layer,
                    &key,
                    Problem::UnknownKey,
                    "known cleanup rule",
                ));
            }
            continue;
        };
        // A repository can tighten, but never grant, clipboard permission.
        if !row.access.layers().contains(&layer)
            && !(canonical == "agents.osc52_policy"
                && layer == Layer::L2
                && value.as_str() == Some("deny"))
        {
            return Err(SettingsIssue::new(
                layer,
                &key,
                Problem::ForbiddenLayer,
                format!("allowed: {:?}", row.access.layers()),
            ));
        }
        if row.relative() == "hook_prompt_policy" && !row.rule.valid(value) {
            out.remove("hook_prompt_policy");
            continue;
        }
        let mut v = normalize(row, value);
        if !valid(row, &v) {
            return Err(SettingsIssue::new(
                layer,
                &key,
                Problem::InvalidValue,
                format!("{:?}", row.rule),
            ));
        }
        if canonical == "agents.attention.rules" {
            if let Some(old) = out["attention"]["rules"].as_array() {
                v.as_array_mut().unwrap().extend(old.iter().cloned())
            }
        }
        insert(out, row.relative(), v);
    }
    Ok(())
}
impl AgentSettings {
    pub fn resolve_checked(raw: &LayeredRaw) -> Result<Self, SettingsIssue> {
        Self::resolve_for(raw, Platform::current())
    }
    pub fn resolve_for(raw: &LayeredRaw, platform: Platform) -> Result<Self, SettingsIssue> {
        let mut values = defaults(platform);
        for layer in [Layer::L1, Layer::L2, Layer::L3] {
            if let Some(v) = raw.layer(layer).get("agents") {
                if layer == Layer::L2 && sensitive(v) {
                    return Err(SettingsIssue::new(
                        layer,
                        "agents",
                        Problem::ForbiddenLayer,
                        "keep credentials and permissions out of shared settings",
                    ));
                }
                let t = v.as_table().ok_or_else(|| {
                    SettingsIssue::new(layer, "agents", Problem::InvalidTable, "expected table")
                })?;
                overlay(&mut values, layer, t, "agents")?;
            }
            if let Some(vibe) = raw.layer(layer).get("vibe") {
                if let Some(git) = vibe.get("git") {
                    let table = git.as_table().ok_or_else(|| {
                        SettingsIssue::new(
                            layer,
                            "vibe.git",
                            Problem::InvalidTable,
                            "expected table",
                        )
                    })?;
                    overlay(&mut values, layer, table, "vibe.git")?;
                }
                if let Some(lang) = vibe.get("ui").and_then(|ui| ui.get("language")) {
                    let row = descriptor("vibe.ui.language").unwrap();
                    if !row.access.layers().contains(&layer) {
                        return Err(SettingsIssue::new(
                            layer,
                            &row.key,
                            Problem::ForbiddenLayer,
                            "personal language",
                        ));
                    }
                    insert(&mut values, &row.key, normalize(row, lang));
                }
            }
        }
        let mut result = Self::legacy(raw).map_err(|key| {
            let layer = [Layer::L1, Layer::L2, Layer::L3]
                .into_iter()
                .find(|&l| {
                    let mut one = LayeredRaw::new();
                    one.l1 = raw.l1.clone();
                    if l != Layer::L1 {
                        one.l2 = raw.l2.clone()
                    }
                    if l == Layer::L3 {
                        one.l3 = raw.l3.clone()
                    }
                    Self::legacy(&one).is_err()
                })
                .unwrap_or(Layer::L3);
            SettingsIssue::new(
                layer,
                key,
                Problem::InvalidValue,
                "check provider, preset or delivery settings",
            )
        })?;
        result.preferences = Preferences::from_values(&values).map_err(|_| {
            SettingsIssue::new(
                Layer::L3,
                "agents",
                Problem::InvalidTable,
                "typed preference",
            )
        })?;
        if let Some(policy) = values["repo"].get("workspace_cleanup_policy") {
            result.preferences.cleanup = if policy.as_str() == Some("off") {
                Preferences::default().cleanup
            } else {
                policy.clone().try_into().map_err(|_| {
                    SettingsIssue::new(
                        Layer::L3,
                        "agents.repo.workspace_cleanup_policy",
                        Problem::InvalidTable,
                        "complete cleanup policy",
                    )
                })?
            };
        }
        result.values = values;
        Ok(result)
    }
}
#[test]
fn timeout_fallback_and_delay_steps() {
    let timeout = descriptor("agents.git.worktree_create_timeout").unwrap();
    for (value, expected) in [
        (Value::from("300000"), 180000),
        (Value::from(1), 180000),
        (Value::from(300000), 300000),
        (Value::from(2000000), 1800000),
    ] {
        assert_eq!(normalize(timeout, &value), Value::from(expected));
    }
    let delay = descriptor("agents.editor.auto_save_delay").unwrap();
    for n in [250, 500, 1000, 10000] {
        assert!(delay.rule.valid(&Value::from(n)));
    }
    assert!(!delay.rule.valid(&Value::from(251)));
}
