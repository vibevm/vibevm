#![deny(unsafe_code)]
use super::rpc::Code;
use crate::accounts::{
    claude_home::{Homes, Reset},
    rotation::{Account, Cut, Registry},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

pub(crate) const METHODS: &[&str] = &[
    "sessions.create",
    "sessions.append",
    "sessions.resume",
    "sessions.list",
    "sessions.search",
    "sessions.journal",
    "sessions.spend_summary",
    "accounts.register",
    "accounts.list",
    "accounts.reorder",
    "accounts.pause",
    "accounts.rotate",
    "accounts.claude_home",
    "accounts.reset_grant",
    "accounts.usage",
    "backends.acp_status",
    "backends.registry_lookup",
    "backends.third_party_specs",
];

pub(crate) fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, Code> {
    p[key]
        .as_str()
        .filter(|v| !v.trim().is_empty() && v.len() <= 4096 && !v.chars().any(char::is_control))
        .ok_or("invalid_argument")
}
fn identifier<'a>(p: &'a Value, key: &str) -> Result<&'a str, Code> {
    text(p, key)
        .ok()
        .filter(|v| {
            v.len() <= 128
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
        .ok_or("invalid_argument")
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Accounts {
    pub pools: BTreeMap<String, Registry>,
    homes: BTreeMap<String, bool>,
}
impl Accounts {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let path = dir.join("accounts.json");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        if !path.symlink_metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (version, mut data): (u8, Self) = serde_json::from_slice(&std::fs::read(path)?)?;
        if version != 1 || !data.pools.iter().all(|(k, r)| r.valid(k)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let settings = crate::catalog::settings::global();
        for reg in data.pools.values_mut() {
            reg.configure(&settings["accounts"], 0);
        }
        Ok(data)
    }
    fn save(&self, dir: &Path) -> io::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tmp.as_file()
                .set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        serde_json::to_writer(&mut tmp, &(1, self))?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join("accounts.json"))?;
        Ok(())
    }
    pub fn active(&self, provider: &str) -> &str {
        self.pools
            .get(provider)
            .map_or("system", |r| &r.active().id)
    }
    pub fn home(&self, dir: &Path, id: &str) -> Result<Option<PathBuf>, Code> {
        if !self.homes.contains_key(id) {
            return Ok(None);
        }
        let root = dir.canonicalize().map_err(|_| "storage")?;
        Homes::new(&root).map_err(|_| "invalid_home")?;
        let path = root.join(format!("claude-{id}"));
        if !path.is_dir()
            || path.canonicalize().map_err(|_| "invalid_home")? != path
            || path.parent() != Some(root.as_path())
        {
            return Err("invalid_home");
        }
        Ok(Some(path))
    }
    pub fn call(&mut self, dir: &Path, method: &str, p: &Value, now: u64) -> Result<Value, Code> {
        let ru = p["ru"] == true;
        if method == "accounts.reset_grant" {
            let n = p["remaining"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("invalid_argument")?;
            return Ok(
                match crate::accounts::settings::reset_decision(
                    &crate::catalog::settings::global()["accounts"],
                    p,
                    n,
                    ru,
                ) {
                    Reset::Denied => json!({"decision":"denied"}),
                    Reset::ChooseKind => json!({"decision":"choose_kind"}),
                    Reset::Confirm(message) => json!({"decision":"confirm","message":message}),
                    Reset::Spend => json!({"decision":"spend"}),
                },
            );
        }
        if method == "accounts.list" && p.get("provider").is_none() {
            return Ok(
                json!({"providers":self.pools.keys().map(|name|(name,self.view(name))).collect::<BTreeMap<_,_>>() }),
            );
        }
        let provider = if method == "accounts.claude_home" {
            "claude"
        } else {
            identifier(p, "provider")?
        };
        if method == "accounts.list" {
            return Ok(self.view(provider));
        }
        let mut next = self.clone();
        let mut created = None;
        let mut result = match method {
            "accounts.register" => {
                let id = identifier(p, "id")?;
                let account = Account {
                    id: id.into(),
                    label: text(p, "label")?.into(),
                    runtime: p["runtime"].as_str().unwrap_or("local").into(),
                    paused: false,
                    subscription: p["subscription"] == true,
                    authenticated_ms: now,
                    signed_out_ms: None,
                    cooldown_ms: 0,
                    windows: serde_json::from_value(p.get("windows").cloned().unwrap_or(json!([])))
                        .map_err(|_| "invalid_argument")?,
                };
                if let Some(reg) = next.pools.get_mut(provider) {
                    if !reg.register(account) {
                        return Err("duplicate_account");
                    }
                } else {
                    next.pools.insert(
                        provider.into(),
                        Registry::new(provider, vec![account], id).ok_or("invalid_argument")?,
                    );
                }
                if let Some(auto) = p["automatic"].as_bool() {
                    next.pools.get_mut(provider).unwrap().automatic = auto;
                }
                json!({})
            }
            "accounts.claude_home" => {
                let id = identifier(p, "id")?;
                let a = next
                    .pools
                    .get(provider)
                    .and_then(|r| r.accounts().iter().find(|a| a.id == id))
                    .ok_or("unknown_account")?;
                let shared = match p.get("shared_history") {
                    Some(v) => v.as_bool().ok_or("invalid_argument")?,
                    None => next.homes.get(id).copied().unwrap_or(false),
                };
                let path = if let Some(path) = next.home(dir, id)? {
                    path
                } else {
                    let path = Homes::new(dir)
                        .and_then(|mut h| h.register(id, &a.label, id))
                        .map_err(|_| "invalid_home")?;
                    created = Some(path.clone());
                    path
                };
                next.homes.insert(id.into(), shared);
                json!({"CLAUDE_CONFIG_DIR":path,"shared_history":shared})
            }
            _ => {
                let reg = next.pools.get_mut(provider).ok_or("unknown_provider")?;
                if method == "accounts.rotate" {
                    let cut = Cut {
                        source: text(p, "source")?.into(),
                        observed_ms: p["observed_ms"].as_u64().unwrap_or(now),
                        reset_ms: p["reset_ms"].as_u64().ok_or("invalid_argument")?,
                        verified_subscription: p["verified_subscription"] == true,
                    };
                    let card = reg
                        .plan(&cut, now)
                        .and_then(|s| reg.commit(s, now))
                        .ok_or("rotation_unavailable")?;
                    let minutes = card.reset_ms / 60000 % 1440;
                    let fallback = format!("{:02}:{:02} UTC", minutes / 60, minutes % 60);
                    let message = card.render(ru, p["local_time"].as_str().unwrap_or(&fallback));
                    json!({"card":{"from":card.from,"to":card.to,"reset_ms":card.reset_ms,"message":message}})
                } else {
                    let id = identifier(p, "id")?;
                    if !reg.accounts().iter().any(|a| a.id == id) {
                        return Err("unknown_account");
                    }
                    match method {
                        "accounts.pause" => {
                            reg.pause(id, p["paused"].as_bool().ok_or("invalid_argument")?)
                        }
                        "accounts.reorder" => {
                            let moved = match text(p, "direction")? {
                                "up" => reg.move_up(id),
                                "down" => reg.move_down(id),
                                _ => return Err("invalid_argument"),
                            };
                            if !moved {
                                return Err("priority_boundary");
                            }
                        }
                        _ => return Err("method_not_found"),
                    }
                    json!({})
                }
            }
        };
        if next.save(dir).is_err() {
            if let Some(path) = created {
                let _ = std::fs::remove_dir(path);
            }
            return Err("storage");
        }
        *self = next;
        result
            .as_object_mut()
            .unwrap()
            .extend(self.view(provider).as_object().unwrap().clone());
        Ok(result)
    }
    fn view(&self, name: &str) -> Value {
        let Some(r) = self.pools.get(name) else {
            return json!({"accounts":[],"active":null});
        };
        json!({"accounts":r.accounts(),"active":r.active().id,"automatic":r.automatic,"priority_visible":r.priority_visible()})
    }
}

#[test]
fn reset_preference_requires_one_kind() {
    let mut a = Accounts::default();
    for (skip, kinds, decision) in [
        (false, 1, "confirm"),
        (true, 1, "spend"),
        (true, 2, "choose_kind"),
    ] {
        let p = json!({"skip_claude_reset_confirm":skip,"remaining":1,"kinds":kinds});
        assert_eq!(
            a.call(Path::new("."), "accounts.reset_grant", &p, 0)
                .unwrap()["decision"],
            decision
        );
    }
}
