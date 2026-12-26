#![deny(unsafe_code)]
//! Host-side bot defaults. Authority remains with the launch profile and catalog.
use super::*;
use crate::{
    automations::{Rule, Schedule},
    chat::preferences::{Chat, Composer},
    sessions::history::global_agents,
};
use toml::{Table, Value};

pub struct Bots {
    agents: Table,
    bots: Table,
}
impl Bots {
    pub fn load() -> Self {
        Self::resolved(global_agents().unwrap_or_default())
    }
    pub fn resolved(mut agents: Table) -> Self {
        let bots = match agents.remove("bots") {
            Some(Value::Table(t)) => t,
            _ => Table::new(),
        };
        Self { agents, bots }
    }
    fn on(&self, key: &str) -> bool {
        self.bots.get(key).and_then(Value::as_bool) == Some(true)
    }
    fn text(&self, key: &str) -> Option<&str> {
        self.bots.get(key)?.as_str()
    }
    pub(crate) fn check_host() -> Checked<()> {
        let agents = global_agents().unwrap_or_default();
        if agents.get("bots").and_then(|b| b.get("enabled")).is_some() {
            Self::resolved(agents).enabled()
        } else {
            Ok(())
        }
    }
    fn enabled(&self) -> Checked<()> {
        self.on("enabled").then_some(()).ok_or("bots disabled")
    }
    /// A change of agent must be reviewed before any new definition is saved.
    pub fn create(
        &self,
        c: Caller,
        dir: &Path,
        seed: &str,
        previous: Option<&Definition>,
        review: impl FnOnce(&str, &str) -> bool,
        installed: impl FnOnce(&Definition) -> bool,
    ) -> Checked<String> {
        owner(c)?;
        self.enabled()?;
        let launch = self
            .bots
            .get("bot_agent_and_launch")
            .ok_or("missing agent")?;
        let def = Definition {
            name: self.text("bot_name").ok_or("missing name")?.into(),
            agent: launch
                .get("agent")
                .and_then(Value::as_str)
                .ok_or("missing agent")?
                .into(),
            profile: launch
                .get("profile")
                .and_then(Value::as_str)
                .map(str::to_owned),
            skills: previous.map(|p| p.skills.clone()).unwrap_or_default(),
        };
        if let Some(old) = previous
            && old.agent != def.agent
            && !review(&old.agent, &def.agent)
        {
            return Err("review agent change");
        }
        let text = format!(
            "+++\n{}+++\n{}",
            toml::to_string(&def).map_err(|_| "invalid bot")?,
            seed
        );
        Bot::save(dir, c, &text, true, true, installed)
    }
    /// Only filter already authorized projects; selection is not a grant.
    pub fn import_skills(
        &self,
        authorized: &[String],
        mut import: impl FnMut(&str),
    ) -> Checked<()> {
        self.enabled()?;
        if let Some(values) = self
            .bots
            .get("bot_skill_projects")
            .and_then(Value::as_array)
        {
            for project in authorized {
                if values.iter().any(|v| v.as_str() == Some(project)) {
                    import(project)
                }
            }
        }
        Ok(())
    }
    pub fn submit(
        &self,
        home: &mut Home,
        time: &str,
        busy: bool,
        steer: bool,
        queue: &mut std::collections::VecDeque<String>,
    ) -> Checked<()> {
        self.enabled()?;
        if home.thread.draft.trim().is_empty() {
            return Err("empty draft");
        }
        if home.sleeping {
            queue.push_back(std::mem::take(&mut home.thread.draft));
            return Err("bot sleeping");
        }
        let mut state = Composer {
            draft: std::mem::take(&mut home.thread.draft),
            pending: std::mem::take(queue),
            scroll_back: 0,
        };
        let chat = Chat::resolved(self.agents.clone());
        let mut result = Ok(());
        chat.deliver(&mut state, busy, steer, |draft, _| {
            home.thread.draft = draft.into();
            result = home.send(time);
            result.is_ok()
        });
        home.thread.draft = state.draft;
        *queue = state.pending;
        result
    }
    pub fn notify(&self, bot: &str, event: &str, notify: impl FnOnce()) {
        if !self.on("enabled") {
            return;
        }
        let Some(attention) = self.agents.get("attention") else {
            return;
        };
        if attention.get("enabled").and_then(Value::as_bool) == Some(false) {
            return;
        }
        let rule = attention
            .get("rules")
            .and_then(Value::as_array)
            .and_then(|rules| {
                rules.iter().find(|r| {
                    r.get("match")
                        .and_then(|m| m.get("agent"))
                        .and_then(Value::as_str)
                        == Some(bot)
                })
            });
        if rule
            .and_then(|r| r.get("notify"))
            .or_else(|| attention.get("notify"))
            .and_then(Value::as_array)
            .is_some_and(|events| events.iter().any(|v| v.as_str() == Some(event)))
        {
            notify()
        }
    }
    /// Pass only host-approved servers to the agent; transport and secrets never come from the bot.
    pub fn attach_servers(
        &self,
        bot: &Bot,
        authorized: &[String],
        mut attach: impl FnMut(&str),
    ) -> Checked<()> {
        self.enabled()?;
        let enabled = self
            .agents
            .get("mcp")
            .and_then(|v| v.get("per_agent_enablement"))
            .and_then(|v| v.get(&bot.definition.agent));
        for server in authorized {
            if enabled.and_then(|v| v.get(server)).and_then(Value::as_bool) == Some(true) {
                attach(server)
            }
        }
        Ok(())
    }
    /// A host can further restrict a profile. No mode or grants are added to the definition.
    pub fn admit(&self, bot: &Bot, profile_allows: bool, action: &str) -> Checked<()> {
        self.enabled()?;
        if !profile_allows
            || self
                .bots
                .get("bot_permissions")
                .and_then(|v| v.get(&bot.definition.name))
                .and_then(|v| v.get(action))
                .and_then(Value::as_bool)
                == Some(false)
        {
            return Err("not permitted");
        }
        Ok(())
    }
    /// Materialize reviewable rule templates, not a second scheduler. A scan must be
    /// routed to the host's read-only launch path, never the generic local launcher.
    pub fn templates(&self, c: Caller, bot: &Bot) -> Checked<Vec<String>> {
        owner(c)?;
        self.enabled()?;
        let mut out = Vec::new();
        let mut add = |kind: &str, schedule: &str, prompt: &str| -> Checked<()> {
            Schedule::parse(schedule, "UTC")?;
            let mut t = Table::new();
            for (key, value) in [
                ("name", format!("{}-{kind}", bot.definition.name)),
                ("agent", bot.definition.agent.clone()),
                ("bot", bot.definition.name.clone()),
                ("schedule", schedule.into()),
                ("timezone", "UTC".into()),
            ] {
                t.insert(key.into(), Value::String(value));
            }
            t.insert("enabled".into(), Value::Boolean(true));
            let source = format!(
                "+++\n{}+++\n{prompt}",
                toml::to_string(&t).map_err(|_| "invalid template")?
            );
            Rule::parse(&source)?;
            out.push(source);
            Ok(())
        };
        if self.on("bot_proactive_scan_enabled") {
            let days = self
                .bots
                .get("bot_proactive_scan_weekdays")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|v| {
                            v.as_str()
                                .filter(|s| {
                                    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())
                                })
                                .ok_or("invalid weekday")
                        })
                        .collect::<Checked<Vec<_>>>()
                })
                .transpose()?
                .unwrap_or_default()
                .join(",")
                .to_ascii_uppercase();
            let days = if days.is_empty() { "*" } else { &days };
            let cadence = self
                .bots
                .get("bot_proactive_scan_cadence")
                .and_then(Value::as_integer)
                .unwrap_or(60);
            let clock = match cadence {
                1..=59 => format!("*/{cadence} *"),
                60 => "0 *".into(),
                1440 => "0 9".into(),
                n if n > 60 && n < 1440 && n % 60 == 0 => format!("0 */{}", n / 60),
                _ => return Err("unsupported scan cadence"),
            };
            let focus = self.text("bot_proactive_scan_focus").unwrap_or("");
            if focus.chars().count() > 500 {
                return Err("focus too long");
            }
            add(
                "scan",
                &format!("{clock} * * {days}"),
                &format!("Read-only scan: {focus}"),
            )?;
        }
        if self.on("bot_memory_upkeep_enabled") {
            add(
                "upkeep",
                self.text("bot_memory_upkeep_schedule").unwrap_or("weekly"),
                "Review memory and propose corrections.",
            )?
        }
        Ok(out)
    }
}
