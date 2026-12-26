#![deny(unsafe_code)]
//! Only host-owned preferences may supply executable or permission defaults.
use super::{launch::Request, options::PermissionMode, preflight::Search};
use crate::Tier1Agent as Agent;
use serde_json::Value;

pub(crate) fn global() -> Value {
    crate::sessions::history::global_agents()
        .and_then(|v| serde_json::to_value(v).ok())
        .unwrap_or_default()
}
impl Search {
    pub fn with_settings(mut self, s: &Value) -> Self {
        for a in Agent::ALL {
            if s["per_agent_availability"][a.slug()] == false {
                self.disabled.insert(a);
            }
            if let Some(name) = s["command_override"][a.slug()]
                .as_str()
                .filter(|n| !n.trim().is_empty())
            {
                self.overrides.insert(a, name.into());
            }
        }
        self
    }
}
impl Request {
    pub fn with_settings(&self, a: Agent, s: &Value) -> Result<Self, &'static str> {
        let mut r = self.clone();
        let key = a.slug();
        if s["per_agent_availability"][key] == false {
            return Err("agent disabled");
        }
        if let Some(args) = s["default_args"].as_array() {
            let mut defaults = Vec::new();
            for arg in args {
                defaults.push(arg.as_str().ok_or("invalid default argument")?.to_owned());
            }
            defaults.append(&mut r.user_args);
            r.user_args = defaults;
        }
        if let Some(env) = s["default_env"].as_object() {
            for (k, v) in env {
                if k.is_empty() || k.contains(['=', '\0']) || k.starts_with("VIBE_") {
                    return Err("invalid default environment key");
                }
                r.explicit_env.entry(k.clone()).or_insert(
                    v.as_str()
                        .filter(|v| !v.contains('\0'))
                        .ok_or("invalid default environment value")?
                        .into(),
                );
            }
        }
        if r.preferences.permission_mode == PermissionMode::Default {
            let mode = s["permission_overrides"]
                .get(key)
                .unwrap_or(&s["permission_default"]);
            if !mode.is_null() {
                r.preferences.permission_mode = serde_json::from_value(mode.clone())
                    .map_err(|_| "invalid permission preference")?;
            }
        }
        if a == Agent::Codex
            && s["cli_update_mode"] == "auto"
            && !r
                .user_args
                .iter()
                .any(|arg| arg.starts_with("check_for_update_on_startup="))
        {
            r.user_args
                .extend(["-c".into(), "check_for_update_on_startup=true".into()]);
        }
        let choice = &s["launch_choices"][key];
        for (field, target) in [
            ("model", &mut r.preferences.model),
            ("effort", &mut r.preferences.effort),
            ("speed", &mut r.preferences.speed),
        ] {
            if target.is_none() {
                *target = choice[field].as_str().map(String::from);
            }
        }
        Ok(r)
    }
}
