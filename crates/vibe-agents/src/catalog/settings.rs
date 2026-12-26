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
use std::{collections::BTreeMap, path::Path};
pub(crate) fn for_workspace(cwd: &Path) -> Value {
    use crate::sessions::history::{agents_at, layered_agents};
    let mut prefs = layered_agents(Some(cwd));
    // Only the catalog ID is a checkout choice. Even settings.local.toml can
    // arrive in a clone: never merge executable, environment or permission keys.
    'roots: for root in cwd.ancestors() {
        for name in [".vibe", ".vibevm"] {
            let dir = root.join(name);
            match dir.symlink_metadata() {
                Ok(m) if m.is_dir() => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                _ => break 'roots,
            }
            for file in ["settings.toml", "settings.local.toml"] {
                let file = dir.join(file);
                if file.symlink_metadata().is_ok_and(|m| m.is_file())
                    && let Some(layer) = agents_at(&file)
                    && let Some(id) = layer.get("default_agent").and_then(toml::Value::as_str)
                    && (matches!(id, "none" | "automatic" | "auto")
                        || Agent::ALL.iter().any(|a| a.slug() == id))
                {
                    prefs.insert("default_agent".into(), id.into());
                }
            }
            break 'roots;
        }
        if root.join(".git").exists() {
            break;
        }
    }
    serde_json::to_value(prefs).unwrap_or_default()
}

pub(crate) fn provider<'a>(p: &'a Value, cwd: &Path) -> Result<&'a str, &'static str> {
    match p.get("provider") {
        None | Some(Value::Null) => (),
        Some(Value::String(id)) if matches!(id.as_str(), "auto" | "automatic" | "default") => (),
        Some(Value::String(id)) => return Ok(id),
        _ => return Err("invalid_argument"),
    }
    let prefs = for_workspace(cwd);
    if prefs["default_agent"] == "none" {
        return Err("no_default_agent");
    }
    if let Some(a) = Agent::ALL
        .into_iter()
        .find(|a| prefs["default_agent"] == a.slug() && !disabled(&prefs, *a))
    {
        return Ok(a.slug());
    }
    let search = Search::local().with_settings(&prefs);
    Agent::ALL
        .into_iter()
        .find(|a| {
            !search.disabled.contains(a)
                && search
                    .check(&crate::launch_seam::LocalProcessExecutor, cwd, *a)
                    .launchable()
        })
        .map(|a| a.slug())
        .ok_or("no_default_agent")
}
fn disabled(s: &Value, a: Agent) -> bool {
    let v = &s["per_agent_availability"];
    v.as_array()
        .is_some_and(|ids| ids.iter().any(|id| id == a.slug()))
        || v[a.slug()] == false
}
pub(crate) fn hooks(s: &Value, a: Agent) -> bool {
    s["status_hooks"] != false && s["hook_consent"][a.slug()] != "declined"
}
// Tokenize only; never pass configured argument strings to a shell.
fn arguments(raw: &str) -> Result<Vec<String>, &'static str> {
    let mut args = Vec::new();
    let mut arg = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = raw.chars().peekable();
    if raw.contains('\0') {
        return Err("invalid default argument");
    }
    while let Some(c) = chars.next() {
        if quote.is_none() && c.is_whitespace() {
            if started {
                args.push(std::mem::take(&mut arg));
                started = false;
            }
            continue;
        }
        started = true;
        if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        } else if c == '\\'
            && quote != Some('\'')
            && (quote.is_none() || matches!(chars.peek(), Some('"' | '\\' | '$' | '`')))
        {
            arg.push(chars.next().ok_or("invalid escape")?);
        } else {
            arg.push(c);
        }
    }
    if quote.is_some() {
        return Err("unclosed quote");
    }
    if started {
        args.push(arg);
    }
    Ok(args)
}
pub(crate) fn environment(a: Agent, s: &Value) -> Result<BTreeMap<String, String>, &'static str> {
    let mut result = BTreeMap::new();
    let all = &s["default_env"];
    let env = all.get(a.slug()).or_else(|| {
        all.as_object()
            .filter(|m| m.values().all(Value::is_string))
            .map(|_| all)
    });
    if let Some(env) = env {
        for (k, v) in env.as_object().ok_or("invalid default environment")? {
            let name = k.to_ascii_uppercase();
            if k.is_empty()
                || k.contains(['=', '\0'])
                || ["VIBE_", "LD_", "DYLD_", "_DYLD_"]
                    .iter()
                    .any(|p| name.starts_with(p))
                || matches!(
                    name.as_str(),
                    "HTTP_PROXY"
                        | "HTTPS_PROXY"
                        | "ALL_PROXY"
                        | "NO_PROXY"
                        | "CODEX_HOME"
                        | "CODEX_APP_SERVER_SOCKET"
                        | "BASH_ENV"
                        | "ENV"
                        | "NODE_OPTIONS"
                        | "PYTHONPATH"
                        | "RUBYOPT"
                        | "PERL5OPT"
                )
            {
                return Err("invalid default environment key");
            }
            result.insert(
                k.clone(),
                v.as_str()
                    .filter(|s| !s.contains('\0'))
                    .ok_or("invalid default environment value")?
                    .into(),
            );
        }
    }
    Ok(result)
}
pub(crate) fn isolate(a: Agent, s: &Value, env: &mut BTreeMap<String, String>) {
    if a == Agent::Codex && s["codex_terminal_server_isolation"] != false {
        env.insert(
            "CODEX_APP_SERVER_SOCKET".into(),
            std::env::temp_dir()
                .join(format!("vibe-codex-{}.sock", super::probe::token()))
                .to_string_lossy()
                .into_owned(),
        );
    }
}
// Only the canonical host-managed slot may opt into provider self-updates.
fn managed(a: Agent, exe: &Path) -> bool {
    let Some(root) = crate::sessions::history::host_dir() else {
        return false;
    };
    let slot = root.join("managed").join("bin").join(format!(
        "{}{}",
        a.slug(),
        std::env::consts::EXE_SUFFIX
    ));
    exe == slot && exe.canonicalize().is_ok_and(|p| p == slot)
}
pub(crate) fn update_policy(
    a: Agent,
    s: &Value,
    exe: &Path,
    args: &mut Vec<String>,
    env: &mut BTreeMap<String, String>,
) -> bool {
    let mode = s["cli_update_mode"].as_str().unwrap_or("remind");
    let auto = mode == "auto" && managed(a, exe);
    let switch = match a {
        Agent::Claude => Some(("DISABLE_AUTOUPDATER", "1")),
        Agent::OpenCode => Some(("OPENCODE_DISABLE_AUTOUPDATE", "true")),
        Agent::Agy => Some(("AGY_CLI_DISABLE_AUTO_UPDATE", "true")),
        Agent::Pi => Some(("PI_SKIP_VERSION_CHECK", "1")),
        _ => None,
    };
    if let Some((key, value)) = switch {
        if auto {
            env.remove(key);
        } else {
            env.insert(key.into(), value.into());
        }
    }
    if a == Agent::Codex {
        let setting = "check_for_update_on_startup=";
        if let Some(arg) = args.iter_mut().find(|x| x.starts_with(setting)) {
            if auto || mode == "off" {
                *arg = format!("{setting}{auto}");
            }
        } else {
            args.splice(0..0, ["-c".into(), format!("{setting}{auto}")]);
        }
    }
    mode != "off" && !auto
}
impl Search {
    pub fn with_settings(mut self, s: &Value) -> Self {
        for a in Agent::ALL {
            if disabled(s, a) {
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
        if disabled(s, a) {
            return Err("agent disabled");
        }
        if let Some(raw) = s["default_args"].get(key).and_then(Value::as_str) {
            let mut defaults = arguments(raw)?;
            defaults.append(&mut r.user_args);
            r.user_args = defaults;
        } else if let Some(args) = s["default_args"].as_array() {
            let defaults = args
                .iter()
                .map(|arg| {
                    arg.as_str()
                        .map(str::to_owned)
                        .ok_or("invalid default argument")
                })
                .collect::<Result<Vec<_>, _>>()?;
            r.user_args.splice(..0, defaults);
        }
        for (k, v) in environment(a, s)? {
            r.explicit_env.entry(k).or_insert(v);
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn register_launch_preferences() {
        let prefs = json!({"default_args":{"codex":"--name \"two words\""},"default_env":{"codex":{"SAFE":"yes"}},"per_agent_availability":["claude"],"status_hooks":false});
        let r = Request::default()
            .with_settings(Agent::Codex, &prefs)
            .unwrap();
        assert_eq!(r.user_args, ["--name", "two words"]);
        assert_eq!(r.explicit_env["SAFE"], "yes");
        assert!(
            Request::default()
                .with_settings(Agent::Claude, &prefs)
                .is_err()
        );
        assert!(!hooks(&prefs, Agent::Codex));
        for k in ["LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "VIBE_LAUNCH_TOKEN"] {
            assert!(
                environment(Agent::Codex, &json!({"default_env":{"codex":{(k):"bad"}}})).is_err()
            );
        }
        let mut env = BTreeMap::new();
        isolate(Agent::Codex, &prefs, &mut env);
        let first = env.clone();
        isolate(Agent::Codex, &prefs, &mut env);
        assert_ne!(first, env);
        env.clear();
        isolate(
            Agent::Codex,
            &json!({"codex_terminal_server_isolation":false}),
            &mut env,
        );
        assert!(env.is_empty());
    }
    #[test]
    fn user_binaries_never_opt_into_auto_updates() {
        for a in Agent::ALL {
            for mode in ["off", "remind", "auto"] {
                let mut env = BTreeMap::new();
                let mut args = Vec::new();
                assert_eq!(
                    update_policy(
                        a,
                        &json!({"cli_update_mode":mode}),
                        Path::new(a.slug()),
                        &mut args,
                        &mut env
                    ),
                    mode != "off"
                );
                assert!(
                    !args
                        .iter()
                        .any(|arg| arg == "check_for_update_on_startup=true")
                );
                if a == Agent::Claude {
                    assert_eq!(env["DISABLE_AUTOUPDATER"], "1");
                }
            }
        }
    }
}
