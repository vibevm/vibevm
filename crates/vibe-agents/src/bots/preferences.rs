#![deny(unsafe_code)]
//! Host-side bot defaults. Authority remains with the launch profile and catalog.
use super::*;
use crate::{
    automations::{Rule, Schedule},
    chat::preferences::{Chat, Composer},
    sessions::history::{agents_at, global_agents, layered_agents},
};
use toml::{Table, Value};

fn local_timezone() -> String {
    std::env::var("TZ")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| {
            let path = std::fs::read_link("/etc/localtime").ok()?;
            Some(path.to_str()?.split_once("zoneinfo/")?.1.to_owned())
        })
        .unwrap_or_else(|| "UTC".into())
}

pub struct Bots {
    agents: Table,
    bots: Table,
}
impl Bots {
    pub fn load() -> Self {
        Self::resolved(global_agents().unwrap_or_default())
    }
    pub fn for_workspace(root: &Path) -> Self {
        let mut prefs = Self::load();
        let mut layered = layered_agents(Some(root));
        layered.remove("bots");
        layered.remove("bots_enabled");
        prefs.agents.extend(layered);
        let dir = root.join(".vibe");
        let file = dir.join("settings.local.toml");
        if !dir.is_symlink()
            && !file.is_symlink()
            && file.is_file()
            && let Some(layer) = agents_at(&file)
        {
            if let Some(flag) = layer.get("bots_enabled").and_then(Value::as_bool) {
                prefs.bots.insert("enabled".into(), flag.into());
            }
            if let Some(local) = layer.get("bots").and_then(Value::as_table) {
                for key in [
                    "enabled",
                    "bot_name",
                    "bot_agent_and_launch",
                    "bot_permissions",
                    "bot_skill_projects",
                    "bot_proactive_scan_enabled",
                    "bot_proactive_scan_cadence",
                    "bot_proactive_scan_focus",
                    "bot_proactive_scan_weekdays",
                    "bot_memory_upkeep_enabled",
                    "bot_memory_upkeep_schedule",
                ] {
                    if let Some(value) = local.get(key) {
                        prefs.bots.insert(key.into(), value.clone());
                    }
                }
            }
        }
        prefs
    }
    pub(crate) fn creation_name(&self) -> Checked<&str> {
        self.text("bot_name").ok_or("missing name")
    }
    pub fn resolved(mut agents: Table) -> Self {
        let bots = match agents.remove("bots") {
            Some(Value::Table(t)) => t,
            _ => Table::new(),
        };
        Self { agents, bots }
    }
    fn on(&self, key: &str) -> bool {
        self.bots
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(key == "bot_proactive_scan_weekdays")
    }
    fn text(&self, key: &str) -> Option<&str> {
        self.bots.get(key)?.as_str()
    }
    pub(crate) fn check_host() -> Checked<()> {
        Self::load().enabled()
    }
    pub fn enabled(&self) -> Checked<()> {
        self.bots
            .get("enabled")
            .or_else(|| self.agents.get("bots_enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
            .then_some(())
            .ok_or("bots disabled")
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
            result = home.send_with(time, self);
            result.is_ok()
        });
        home.thread.draft = state.draft;
        *queue = state.pending;
        result
    }
    pub fn notify(&self, bot: &str, event: &str, notify: impl FnOnce()) {
        if self.enabled().is_err() {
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
        let events = rule
            .and_then(|r| r.get("notify"))
            .or_else(|| attention.get("notify"));
        if events.is_some_and(|v| {
            v.get(event).and_then(Value::as_bool) == Some(true)
                || v.as_array()
                    .is_some_and(|events| events.iter().any(|v| v.as_str() == Some(event)))
        }) {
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
            .and_then(|v| v.get("per_agent_enablement"));
        // The register stores disabled agent IDs; older tables opt in per server.
        if let Some(disabled) = enabled.and_then(Value::as_array) {
            if disabled
                .iter()
                .all(|v| v.as_str().is_some_and(|id| id != bot.definition.agent))
            {
                for server in authorized {
                    attach(server);
                }
            }
            return Ok(());
        }
        let enabled = enabled.and_then(|v| v.get(&bot.definition.agent));
        for server in authorized {
            if enabled.and_then(|v| v.get(server)).and_then(Value::as_bool) == Some(true) {
                attach(server)
            }
        }
        Ok(())
    }
    pub fn permission_mode(&self) -> Checked<&str> {
        let mode = match self.bots.get("bot_permissions") {
            None => "inherit",
            Some(value) => value.as_str().ok_or("invalid permission mode")?,
        };
        let mode = if mode == "inherit" {
            self.agents
                .get("permission_default")
                .and_then(Value::as_str)
                .unwrap_or("own")
        } else {
            mode
        };
        match mode {
            "own" | "ask" | "accept-edits" | "auto" | "full-access" => Ok(mode),
            _ => Err("invalid permission mode"),
        }
    }
    /// A mode never grants authority beyond the launch profile.
    pub fn admit(&self, _bot: &Bot, profile_allows: bool, action: &str) -> Checked<()> {
        self.enabled()?;
        let allowed = match self.permission_mode()? {
            "ask" => action == "read",
            "accept-edits" => matches!(action, "read" | "edit"),
            _ => true,
        };
        (profile_allows && allowed)
            .then_some(())
            .ok_or("not permitted")
    }
    /// Materialize reviewable rule templates, not a second scheduler. A scan must be
    /// routed to the host's read-only launch path, never the generic local launcher.
    pub fn templates(&self, c: Caller, bot: &Bot) -> Checked<Vec<String>> {
        owner(c)?;
        self.enabled()?;
        let mut out = Vec::new();
        let timezone = local_timezone();
        let mut add = |kind: &str, schedule: &str, prompt: &str| -> Checked<()> {
            Schedule::parse(schedule, &timezone)?;
            let mut t = Table::new();
            for (key, value) in [
                ("name", format!("{}-{kind}", bot.definition.name)),
                ("agent", bot.definition.agent.clone()),
                ("bot", bot.definition.name.clone()),
                ("schedule", schedule.into()),
                ("timezone", timezone.clone()),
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
            let days = if self.on("bot_proactive_scan_weekdays") {
                "MON-FRI"
            } else {
                "*"
            };
            let clock = match self
                .text("bot_proactive_scan_cadence")
                .unwrap_or("every 4 hours")
            {
                "every 4 hours" => "0 8,12,16,20",
                "every 2 hours" => "0 8,10,12,14,16,18,20",
                "twice daily" => "0 8,13",
                "mornings" => "0 8",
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
            let schedule = self.bots.get("bot_memory_upkeep_schedule");
            let field = |key: &str| schedule.and_then(|v| v.get(key)).and_then(Value::as_str);
            let day = match field("frequency").unwrap_or("daily") {
                "daily" => "*",
                "weekly" => "MON",
                _ => return Err("invalid frequency"),
            };
            let (h, m) = field("time")
                .unwrap_or("03:00")
                .split_once(":")
                .ok_or("invalid time")?;
            if h.len() != 2
                || !h.bytes().all(|b| b.is_ascii_digit())
                || h > "23"
                || !matches!(m, "00" | "30")
            {
                return Err("invalid time");
            }
            add(
                "upkeep",
                &format!("{m} {h} * * {day}"),
                "Review memory and propose corrections.",
            )?
        }
        Ok(out)
    }
}

#[test]
fn local_switch_cannot_grant_host_authority() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".vibe");
    std::fs::create_dir(&dir).unwrap();
    let host = Bots::for_workspace(tmp.path());
    let opposite = host.enabled().is_err();
    let data = format!("[agents.bots]\nenabled={opposite}\nbot_permissions=\"full-access\"");
    std::fs::write(dir.join("settings.toml"), &data).unwrap();
    assert_eq!(Bots::for_workspace(tmp.path()).enabled(), host.enabled());
    std::fs::write(dir.join("settings.local.toml"), data).unwrap();
    let local = Bots::for_workspace(tmp.path());
    assert_eq!(local.enabled().is_ok(), opposite);
    assert_eq!(local.permission_mode(), Ok("full-access"));
}
