#![deny(unsafe_code)]
//! Personal defaults seed new Markdown rules; never overlay already trusted text.
use super::*;
use crate::sessions::history::global_agents;

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Defaults {
    name: String,
    prompt: String,
    agent_and_args: Agent,
    enabled: bool,
    event_triggers: Option<Vec<String>>,
    schedule: Option<String>,
    precheck: Option<String>,
    bot_target: Option<String>,
    run_target: Option<String>,
    tracker_source: Option<String>,
    workspace_mode: Option<String>,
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
impl Defaults {
    pub fn load() -> Self {
        global_agents()
            .and_then(|mut t| t.remove("automations")?.try_into().ok())
            .unwrap_or_default()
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
            schedule: self.schedule.clone(),
            timezone: self.schedule.as_ref().map(|_| "UTC".into()),
            on: self.event_triggers.clone().unwrap_or_else(|| {
                if self.schedule.is_none() {
                    vec!["pr.opened".into()]
                } else {
                    vec![]
                }
            }),
            enabled: self.enabled,
            precheck: self.precheck.clone(),
            bot: self.bot_target.clone(),
            target: self.run_target.clone(),
            tracker: self.tracker_source.clone(),
            workspace: self.workspace_mode.clone(),
            setup: self.setup_decision.clone(),
            reuse_session: self.reuse_session,
            timeout: None,
            grace_minutes: 0,
            results_to: None,
        };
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
        if m.bot.is_some()
            || m.results_to.is_some()
            || m.target.as_deref().is_some_and(|s| s != "current")
        {
            return Err("Target requires owner host dispatch");
        }
        if m.workspace.as_deref().is_some_and(|s| s != "existing") {
            return Err("Workspace requires owner host dispatch");
        }
        if m.setup.as_deref().is_some_and(|s| s != "skip") {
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
