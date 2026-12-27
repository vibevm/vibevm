#![deny(unsafe_code)]
use crate::automations::{Caller, Checked, atomic, digest, safe_name, split};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
mod memory;
pub use memory::*;
fn owner(c: Caller) -> Checked<()> {
    (c == Caller::Owner)
        .then_some(())
        .ok_or("Person only: bot settings")
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub agent: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}
#[derive(Debug)]
pub struct Bot {
    definition: Definition,
    instructions: String,
    hash: String,
}
impl Bot {
    pub fn parse(text: &str, user_level: bool) -> Checked<Self> {
        let (definition, instructions) = split::<Definition>(text)?;
        if !safe_name(&definition.name)
            || !safe_name(&definition.agent)
            || definition.skills.iter().any(|v| !safe_name(v))
            || !user_level && definition.profile.is_some()
        {
            return Err("invalid bot definition");
        }
        Ok(Self {
            definition,
            instructions,
            hash: digest(text),
        })
    }
    pub fn definition(&self) -> &Definition {
        &self.definition
    }
    pub fn trust(&self, c: Caller) -> Checked<String> {
        owner(c)?;
        Ok(self.hash.clone())
    }
    pub fn instructions(&self, receipt: &str) -> Checked<&str> {
        if receipt != self.hash {
            return Err("Trust this text");
        }
        Ok(&self.instructions)
    }
    pub fn template(mut def: Definition, id: &str, seed: &str) -> Checked<String> {
        let (body, skills): (&str, &[&str]) = match id {
            "release" => (
                "Review release readiness. Report blockers before publishing.",
                &["changelog", "ci"],
            ),
            "review" => (
                "Review changes and report actionable findings.",
                &["review", "ci"],
            ),
            _ => ("", &[]),
        };
        def.skills.retain(|v| skills.contains(&v.as_str()));
        let text = format!(
            "+++\n{}+++\n{}\n{}",
            toml::to_string(&def).map_err(|_| "invalid template")?,
            body,
            seed
        );
        Self::parse(&text, false)?;
        Ok(text)
    }
    /// Directory is the host-resolved .vibe/agents/bots authority, not request data.
    pub fn save(
        dir: &Path,
        c: Caller,
        text: &str,
        create: bool,
        user: bool,
        installed: impl FnOnce(&Definition) -> bool,
    ) -> Checked<String> {
        owner(c)?;
        preferences::Bots::check_host()?;
        let bot = Self::parse(text, user)?;
        if !installed(&bot.definition) {
            return Err("unavailable agent or profile");
        }
        atomic(
            &dir.join(format!("{}.md", bot.definition.name)),
            text,
            create,
        )
        .map_err(|_| "cannot save bot")?;
        bot.trust(c)
    }
    pub fn delete(&self, dir: &Path, c: Caller, confirmed: bool, drafts: bool) -> Checked<()> {
        owner(c)?;
        if drafts || !confirmed {
            return Err("confirm deletion; memory stays");
        }
        let path = dir.join(format!("{}.md", self.definition.name));
        if digest(&fs::read_to_string(&path).map_err(|_| "missing bot")?) != self.hash {
            return Err("definition changed");
        }
        fs::remove_file(path).map_err(|_| "cannot delete bot")
    }
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Thread {
    pub title: String,
    pub messages: Vec<Message>,
    pub draft: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Message {
    pub bot: bool,
    pub text: String,
    pub time: String,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Home {
    pub thread: Thread,
    pub sides: Vec<Thread>,
    pub mail: Vec<String>,
    pub sleeping: bool,
    pub configured: bool,
    pub archived: Vec<Thread>,
}
impl Home {
    pub fn send(&mut self, time: &str) -> Checked<()> {
        self.send_with(time, &preferences::Bots::load())
    }
    pub fn send_with(&mut self, time: &str, settings: &preferences::Bots) -> Checked<()> {
        settings.enabled()?;
        if self.thread.draft.trim().is_empty() {
            return Err("empty draft");
        }
        self.sleeping = false;
        self.thread.messages.push(Message {
            bot: false,
            text: std::mem::take(&mut self.thread.draft),
            time: time.into(),
        });
        Ok(())
    }
    pub fn reply(&mut self, time: &str, text: String) {
        self.configured = true;
        self.thread.messages.push(Message {
            bot: true,
            text,
            time: time.into(),
        })
    }
    pub fn receive(&mut self, mail: String) {
        self.mail.push(mail);
        self.sleeping = false;
    }
    pub fn sleep(&mut self, c: Caller) -> Checked<()> {
        owner(c)?;
        self.sleeping = true;
        Ok(())
    }
    pub fn reset(&mut self, c: Caller, confirmed: bool) -> Checked<()> {
        owner(c)?;
        if !confirmed || !self.thread.draft.is_empty() {
            return Err("confirm new chat without drafts");
        }
        self.archived.push(std::mem::take(&mut self.thread));
        Ok(())
    }
    pub fn close_side(&mut self, c: Caller, index: usize, confirmed: bool) -> Checked<()> {
        owner(c)?;
        if !confirmed || index >= self.sides.len() {
            return Err("confirm stop");
        };
        self.archived.push(self.sides.remove(index));
        Ok(())
    }
    pub fn save(&self, path: &Path) -> Checked<()> {
        atomic(
            path,
            &serde_json::to_string(self).map_err(|_| "chat serialization")?,
            false,
        )
        .map_err(|_| "chat save")
    }
    pub fn load(path: &Path) -> Checked<Self> {
        serde_json::from_slice(&fs::read(path).map_err(|_| "chat read")?)
            .map_err(|_| "invalid chat")
    }
}

pub mod preferences;
