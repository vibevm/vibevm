#![deny(unsafe_code)]
//! Host settings seed event triggers and deletion UI, never launch authority.
use super::*;
use crate::sessions::history::global_agents;

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Defaults {
    name: String,
    prompt: String,
    agent_and_args: Agent,
    enabled: Option<bool>,
    event_triggers: Option<Vec<Trigger>>,
    schedule: Option<toml::Value>,
    precheck: Option<toml::Value>,
    bot_target: Option<toml::Value>,
    run_target: Option<toml::Value>,
    tracker_source: Option<toml::Value>,
    workspace_mode: Option<toml::Value>,
    setup_decision: Option<String>,
    reuse_session: bool,
    skip_delete_confirm: bool,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Agent {
    agent: String,
    args: Vec<String>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Trigger {
    Legacy(String),
    Record {
        #[serde(alias = "trigger", alias = "name")]
        event: String,
    },
}
impl Defaults {
    pub fn load() -> Self {
        let agents = global_agents().unwrap_or_default();
        let automation = agents.get("automations");
        Self {
            event_triggers: automation
                .and_then(|t| t.get("event_triggers")?.clone().try_into().ok()),
            skip_delete_confirm: automation
                .and_then(|t| t.get("skip_delete_confirm")?.as_bool())
                .unwrap_or(false),
            ..Self::default()
        }
    }
    pub fn initial_name(&self) -> String {
        self.name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(64)
            .collect()
    }
    pub fn delete(&self, c: Caller, path: &Path, source: &str, confirmed: bool) -> Checked<bool> {
        person(c)?;
        if !confirmed && !self.skip_delete_confirm {
            return Ok(false);
        }
        if !path.symlink_metadata().is_ok_and(|m| m.is_file())
            || std::fs::read_to_string(path).as_deref().ok() != Some(source)
        {
            return Err("rule changed");
        }
        std::fs::remove_file(path).map_err(|_| "delete failed")?;
        Ok(true)
    }
    pub fn draft(&self, c: Caller, name: &str, placeholder: &str) -> Checked<String> {
        person(c)?;
        let meta = RuleMeta {
            name: name.into(),
            agent: if self.agent_and_args.agent.is_empty() {
                "claude".into()
            } else {
                self.agent_and_args.agent.clone()
            },
            args: self.agent_and_args.args.clone(),
            schedule: None,
            timezone: self
                .schedule
                .as_ref()
                .filter(|v| v.is_str())
                .map(|_| "UTC".into()),
            on: self
                .event_triggers
                .as_ref()
                .map(|list| {
                    list.iter()
                        .map(|t| match t {
                            Trigger::Legacy(event) | Trigger::Record { event } => event.clone(),
                        })
                        .collect()
                })
                .unwrap_or_else(|| {
                    if self.schedule.is_none() {
                        vec!["pr.opened".into()]
                    } else {
                        vec![]
                    }
                }),
            enabled: self.enabled.unwrap_or(true),
            precheck: None,
            bot: None,
            target: None,
            tracker: None,
            workspace: None,
            setup: self.setup_decision.clone(),
            reuse_session: self.reuse_session,
            timeout: None,
            grace_minutes: 0,
            results_to: None,
        };
        let mut meta = toml::Table::try_from(meta).map_err(|_| "invalid defaults")?;
        meta.remove("grace_minutes");
        for (key, value) in [
            ("schedule", &self.schedule),
            ("precheck", &self.precheck),
            ("run_target", &self.run_target),
            ("bot_target", &self.bot_target),
            ("tracker_source", &self.tracker_source),
            ("workspace_mode", &self.workspace_mode),
        ] {
            if let Some(value) = value {
                meta.insert(key.into(), value.clone());
            }
        }
        let prompt = if self.prompt.trim().is_empty() {
            placeholder
        } else {
            &self.prompt
        };
        let text = format!(
            "+++\n{}+++\n{prompt}\n",
            toml::to_string(&meta).map_err(|_| "invalid defaults")?
        );
        Rule::parse(&text)?;
        Ok(text)
    }
}
impl Rule {
    /// A local new-agent launch cannot honor remote routing, setup or session reuse.
    /// Refuse rather than silently dropping any of these decisions or forwarding raw flags.
    pub fn local_launch(&self) -> Checked<()> {
        let m = self.meta();
        if self.details.contains_key("target")
            || m.bot.is_some()
            || m.results_to.is_some()
            || m.target.as_deref().is_some_and(|s| s != "current")
        {
            return Err("Target requires owner host dispatch");
        }
        if self.details.get("workspace").is_some_and(|v| v.len() > 1)
            || m.workspace.as_deref().is_some_and(|s| s != "existing")
        {
            return Err("Workspace requires owner host dispatch");
        }
        if m.setup
            .as_deref()
            .is_some_and(|s| !matches!(s, "skip" | "inherit"))
        {
            return Err("Setup requires owner host dispatch");
        }
        if m.reuse_session {
            return Err("Reuse requires owner host dispatch");
        }
        if !m.args.is_empty() {
            return Err("Arguments require owner host dispatch");
        }
        Ok(())
    }
}
