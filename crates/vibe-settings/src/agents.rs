#![deny(unsafe_code)]
//! Typed projection of the user, shared project and local project layers.
use crate::{
    loader::LayeredRaw,
    schema::{KeyMeta, KeyType, Schema, SchemaError, Scope},
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    for (key, kind, scope, description) in [
        (
            "osc52_policy",
            KeyType::Enum,
            Scope::User,
            "Terminal clipboard requests: ask, allow or deny",
        ),
        (
            "osc52_allow_providers",
            KeyType::Array,
            Scope::Project,
            "Local workspace provider grants",
        ),
        (
            "delivery.large_text_threshold_bytes",
            KeyType::Int,
            Scope::User,
            "Text offload threshold in bytes",
        ),
        (
            "delivery.settle_ms",
            KeyType::Table,
            Scope::User,
            "Quiet period by provider in milliseconds",
        ),
        (
            "karman.ring_capacity",
            KeyType::Int,
            Scope::User,
            "Number of recent fragments",
        ),
        (
            "presets",
            KeyType::Array,
            Scope::User,
            "Pinned shell commands and prompts",
        ),
        (
            "links.click_mode",
            KeyType::Enum,
            Scope::User,
            "Link action: menu, open or none",
        ),
        (
            "links.load_preview",
            KeyType::Bool,
            Scope::User,
            "Fetch web link title and description",
        ),
    ] {
        schema.register(KeyMeta::new(
            format!("agents.{key}"),
            kind,
            scope,
            description,
        )?)?;
    }
    Ok(())
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Osc52Policy {
    #[default]
    Ask,
    Allow,
    Deny,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickMode {
    #[default]
    Menu,
    Open,
    None,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    User,
    Project,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    ShellCommand,
    AgentPrompt,
}
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetScope {
    #[default]
    Global,
    Project {
        repo_id: String,
        folder_name: String,
    },
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub slot: char,
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub text: String,
    #[serde(default)]
    pub scope: PresetScope,
    pub enter: Option<bool>,
    #[serde(skip)]
    pub origin: Origin,
}
impl Preset {
    pub fn enter(&self) -> bool {
        self.enter.unwrap_or(self.kind == Kind::ShellCommand)
    }
    fn validate(&mut self) -> bool {
        ('а'..='я').contains(&self.slot)
            && [&self.id, &self.label].iter().all(|s| {
                !s.is_empty()
                    && s.trim() == s.as_str()
                    && s.encode_utf16().count() <= 80
                    && !s.chars().any(char::is_control)
            })
            && match &self.scope {
                PresetScope::Global => true,
                PresetScope::Project { repo_id, .. } => {
                    !repo_id.trim().is_empty() && repo_id.chars().count() <= 200
                }
            }
            && !self.text.trim().is_empty()
            && match self.kind {
                Kind::ShellCommand => {
                    self.text = self
                        .text
                        .split(['\r', '\n'])
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .collect::<Vec<_>>()
                        .join("; ");
                    !self.text.is_empty() && self.text.encode_utf16().count() <= 4000
                }
                Kind::AgentPrompt => self.text.len() <= 262144,
            }
    }
}
#[derive(Debug)]
pub struct AgentSettings {
    pub osc52_policy: Osc52Policy,
    pub osc52_allow_providers: BTreeSet<String>,
    pub large_text_threshold_bytes: usize,
    pub settle_ms: BTreeMap<String, u64>,
    pub ring_capacity: usize,
    pub presets: BTreeMap<char, Preset>,
    pub click_mode: ClickMode,
    pub load_link_preview: bool,
}
impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            osc52_policy: Osc52Policy::Ask,
            osc52_allow_providers: BTreeSet::new(),
            large_text_threshold_bytes: 32768,
            settle_ms: [
                ("claude", 1500),
                ("codex", 1500),
                ("cursor", 2000),
                ("default", 1500),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v))
            .collect(),
            ring_capacity: 50,
            presets: BTreeMap::new(),
            click_mode: ClickMode::Menu,
            load_link_preview: true,
        }
    }
}
#[derive(Default, Deserialize)]
struct Delivery {
    large_text_threshold_bytes: Option<usize>,
    #[serde(default)]
    settle_ms: BTreeMap<String, u64>,
}
#[derive(Default, Deserialize)]
struct Karman {
    ring_capacity: Option<usize>,
}
#[derive(Default, Deserialize)]
struct Links {
    click_mode: Option<ClickMode>,
    #[serde(alias = "load_link_preview")]
    load_preview: Option<bool>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Overlay {
    osc52_policy: Option<Osc52Policy>,
    osc52_allow_providers: Option<Vec<String>>,
    load_link_preview: Option<bool>,
    delivery: Delivery,
    karman: Karman,
    links: Links,
    presets: Vec<Preset>,
}
impl AgentSettings {
    pub fn policy_for(&self, provider: &str) -> Osc52Policy {
        if self.osc52_policy == Osc52Policy::Ask && self.osc52_allow_providers.contains(provider) {
            Osc52Policy::Allow
        } else {
            self.osc52_policy
        }
    }
    pub fn resolve(raw: &LayeredRaw) -> Result<Self, &'static str> {
        let mut out = Self::default();
        for (i, table) in [&raw.l1, &raw.l2, &raw.l3].into_iter().enumerate() {
            let Some(value) = table.get("agents") else {
                continue;
            };
            let layer: Overlay = value
                .clone()
                .try_into()
                .map_err(|_| "agents: invalid settings")?;
            // A checked-in project must not grant itself clipboard access.
            if let Some(policy) = layer.osc52_policy {
                if i == 1 && policy != Osc52Policy::Deny {
                    return Err("agents.osc52_policy: use personal settings");
                }
                out.osc52_policy = policy;
            }
            if let Some(names) = layer.osc52_allow_providers {
                if i != 2 || names.iter().any(|s| s.trim().is_empty() || s.trim() != s) {
                    return Err("agents.osc52_allow_providers: use workspace-local provider names");
                }
                out.osc52_allow_providers = names.into_iter().collect();
            }
            if let Some(limit) = layer.delivery.large_text_threshold_bytes {
                if !(1..=16777216).contains(&limit) {
                    return Err("agents.delivery.large_text_threshold_bytes");
                }
                out.large_text_threshold_bytes = limit
            }
            for (name, delay) in layer.delivery.settle_ms {
                if name.trim().is_empty() || delay == 0 {
                    return Err("agents.delivery.settle_ms");
                }
                out.settle_ms.insert(name, delay);
            }
            if let Some(n) = layer.karman.ring_capacity {
                if n == 0 {
                    return Err("agents.karman.ring_capacity");
                }
                out.ring_capacity = n;
            }
            if let Some(mode) = layer.links.click_mode {
                out.click_mode = mode
            }
            if let Some(preview) = layer.links.load_preview.or(layer.load_link_preview) {
                out.load_link_preview = preview;
            }
            let mut seen = BTreeSet::new();
            let mut ids = BTreeSet::new();
            for mut p in layer.presets {
                if !p.validate() || !seen.insert(p.slot) || !ids.insert(p.id.clone()) {
                    return Err("agents.presets");
                }
                if i > 0 {
                    p.origin = Origin::Project
                }
                out.presets.insert(p.slot, p);
            }
        }
        Ok(out)
    }
}
#[test]
fn layers() {
    let mut schema = Schema::new();
    register(&mut schema).unwrap();
    assert_eq!(schema.len(), 8);
    let mut raw = LayeredRaw::new();
    let defaults = AgentSettings::resolve(&raw).unwrap();
    assert_eq!(
        (
            defaults.ring_capacity,
            defaults.large_text_threshold_bytes,
            defaults.settle_ms["cursor"]
        ),
        (50, 32768, 2000)
    );
    assert_eq!(defaults.click_mode, ClickMode::Menu);
    assert!(defaults.load_link_preview);
    raw.l1 = toml::from_str(
        r#"[agents]
load_link_preview=false
[agents.delivery.settle_ms]
other=250
[[agents.presets]]
slot="а"
id="one"
label="title"
kind="shell_command"
text="ls"
"#,
    )
    .unwrap();
    assert!(!AgentSettings::resolve(&raw).unwrap().load_link_preview);
    raw.l2 = toml::from_str(
        r#"[agents.links]
load_preview=true
[[agents.presets]]
slot="а"
id="two"
label="new"
kind="agent_prompt"
text="hello"
"#,
    )
    .unwrap();
    assert!(AgentSettings::resolve(&raw).unwrap().load_link_preview);
    raw.l3 = toml::from_str(
        "agents.osc52_allow_providers=['a']\nagents.links.click_mode='open'\nagents.links.load_preview=false",
    )
    .unwrap();
    let s = AgentSettings::resolve(&raw).unwrap();
    assert_eq!(s.settle_ms["other"], 250);
    assert_eq!(s.settle_ms["default"], 1500);
    assert_eq!(s.presets[&'а'].origin, Origin::Project);
    assert!(!s.presets[&'а'].enter());
    assert_eq!(s.policy_for("a"), Osc52Policy::Allow);
    assert_eq!(s.policy_for("b"), Osc52Policy::Ask);
    assert_eq!(s.click_mode, ClickMode::Open);
    assert!(!s.load_link_preview);
}
#[test]
fn invalid() {
    for field in [
        "osc52_policy='allow'",
        "links.click_mode='bad'",
        "links.load_preview='bad'",
        "load_link_preview=1",
        "karman.ring_capacity=0",
        "delivery.settle_ms.x=-1",
        "delivery.large_text_threshold_bytes=0",
        "osc52_allow_providers=['x']",
    ] {
        let mut raw = LayeredRaw::new();
        raw.l2 = toml::from_str(&format!("agents.{field}")).unwrap();
        assert!(AgentSettings::resolve(&raw).is_err());
    }
}

#[test]
fn shell_lines_are_joined_before_counting_utf16() {
    let resolve = |text: &str| {
        let mut raw = LayeredRaw::new();
        raw.l1 = toml::from_str(&format!(
            r#"[[agents.presets]]
slot="а"
id="one"
label="title"
kind="shell_command"
text={text:?}"#
        ))
        .unwrap();
        AgentSettings::resolve(&raw)
    };
    assert_eq!(
        resolve(" a \n \r\n b\rc  ").unwrap().presets[&'а'].text,
        "a; b; c"
    );
    assert!(resolve(" \r\n \t").is_err());
    let prefix = "😀".repeat(1998);
    assert!(resolve(&format!(" {prefix} \r\n ab ")).is_ok());
    assert!(resolve(&format!("{prefix}\nabc")).is_err());
}
