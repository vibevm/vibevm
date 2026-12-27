#![deny(unsafe_code)]
//! Host settings seed event triggers and deletion UI, never launch authority.
use super::*;
use crate::sessions::history::layered_agents;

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
    #[serde(alias = "agent_id")]
    agent: String,
    #[serde(alias = "extra_args", deserialize_with = "arguments")]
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
// Tokenize quoted arguments only; never perform expansion or invoke a shell.
pub(super) fn arguments<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Tokens(Vec<String>),
        Text(String),
    }
    let input = Input::deserialize(d)?;
    let text = match input {
        Input::Tokens(v) => return Ok(v),
        Input::Text(s) => s,
    };
    let mut args = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if quote != Some('\'') => token.push(
                chars
                    .next()
                    .ok_or_else(|| serde::de::Error::custom("unfinished escape"))?,
            ),
            c if quote == Some(c) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(c),
            c if quote.is_none() && c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut token));
                    started = false;
                }
                continue;
            }
            _ => token.push(c),
        }
        started = true;
    }
    if quote.is_some() {
        return Err(serde::de::Error::custom("unfinished quote"));
    }
    if started {
        args.push(token);
    }
    Ok(args)
}
impl Defaults {
    pub fn load() -> Self {
        Self::for_checkout(std::env::current_dir().ok().as_deref())
    }
    pub fn for_checkout(root: Option<&Path>) -> Self {
        Self::resolved(&layered_agents(root)).unwrap_or_default()
    }
    pub fn resolved(agents: &toml::Table) -> Checked<Self> {
        let Some(t) = agents.get("automations") else {
            return Ok(Self::default());
        };
        t.clone()
            .try_into()
            .map_err(|_| "invalid automation defaults")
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
#[test]
fn local_options_do_not_authorize_remote_targets() {
    let source = "+++\nname='build'\nagent='codex'\non=['pr.opened']\nextra_args=['--model','demo']\nreuse_session=true\nworkspace_mode={mode='worktree'}\nrun_target={host_id='local'}\n+++\nCompile";
    let local = Rule::parse(source).unwrap();
    assert_eq!(local.meta().args, ["--model", "demo"]);
    assert!(local.meta().reuse_session);
    assert!(local.local_launch().is_ok());
    let remote = Rule::parse(&source.replace("'local'", "'ssh'")).unwrap();
    assert!(remote.local_launch().is_err());
    assert!(!remote.trusted(&local.trust(Caller::Owner).unwrap()));
}
impl Rule {
    pub fn local_launch(&self) -> Checked<()> {
        let m = self.meta();
        if self.details.get("target").is_some_and(|t| {
            t.iter().any(|(k, v)| {
                !matches!(k.as_str(), "host" | "host_id") || v.as_str() != Some("local")
            })
        }) || m.bot.is_some()
            || m.results_to.is_some()
            || m.target
                .as_deref()
                .is_some_and(|s| !matches!(s, "current" | "local"))
        {
            return Err("Target requires owner host dispatch");
        }
        if self.details.get("workspace").is_some_and(|t| {
            t.keys()
                .any(|k| !matches!(k.as_str(), "mode" | "base_branch"))
        }) || m.workspace.as_deref() == Some("reuse")
        {
            return Err("Workspace requires owner host dispatch");
        }
        if m.setup
            .as_deref()
            .is_some_and(|s| !matches!(s, "skip" | "inherit"))
        {
            return Err("Setup requires owner host dispatch");
        }
        Ok(())
    }
}
