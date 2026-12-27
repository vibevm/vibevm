#![deny(unsafe_code)]
use crate::vault::Failure;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
pub type Env = BTreeMap<String, String>;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Build,
    Runtime,
    Both,
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Declaration {
    pub required: bool,
    pub stage: Stage,
}
#[derive(Default, Clone)]
pub struct Project {
    pub defaults: Env,
    pub members: Vec<String>,
    pub instructions: Option<String>,
    pub disabled_skills: BTreeMap<String, bool>,
    pub mcp: BTreeMap<String, serde_json::Value>,
    pub env: Env,
    pub secrets: BTreeMap<String, Declaration>,
}
pub enum Principal<'a> {
    Terminal,
    Agent,
    Bot {
        owner: bool,
        grants: &'a BTreeSet<String>,
    },
    Chat {
        /// Recheck local checkout eligibility, provider, ready project and recovered session ownership.
        authorized: &'a dyn Fn() -> bool,
    },
}
#[derive(Default)]
pub struct Context {
    pub settings: Project,
    pub missing: Vec<String>,
    pub failed: Vec<String>,
    pub timed_out: bool,
    pub required_pending: bool,
}
impl Context {
    pub fn apply_defaults(&self, target: &mut Env) {
        for (k, v) in &self.settings.env {
            target.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
}
fn allowed(k: &str) -> bool {
    let s = k.trim().to_ascii_uppercase();
    k == k.trim()
        && !s.is_empty()
        && !s.as_bytes()[0].is_ascii_digit()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(
            s.as_str(),
            "PATH"
                | "HOME"
                | "SHELL"
                | "USER"
                | "BASH_ENV"
                | "ENV"
                | "NODE_OPTIONS"
                | "PYTHONPATH"
                | "COMSPEC"
                | "SYSTEMROOT"
                | "USERPROFILE"
                | "PATHEXT"
                | "PWD"
                | "PROXY"
                | "BASE_URL"
        )
        && !s.ends_with("_PROXY")
        && !s.ends_with("_BASE_URL")
        && !["VIBE_", "VIBEVM_", "LD_", "DYLD_", "GIT_"]
            .iter()
            .any(|p| s.starts_with(p))
}
/// Resolve only by trusted host-side name bindings; declarations cannot carry checkout-supplied refs.
pub type Provider = dyn Fn(&str, &Declaration) -> Result<Option<String>, Failure> + Send + Sync;
type Key = (String, Declaration);
type Flight = Arc<Mutex<Option<(Instant, String)>>>;
/// One resolver per project and authority domain. Invalidate on provider or settings changes.
pub struct Resolver {
    provider: Arc<Provider>,
    entries: Mutex<(u64, BTreeMap<Key, Flight>)>,
}
impl Resolver {
    pub fn new(provider: Arc<Provider>) -> Self {
        Self {
            provider,
            entries: Mutex::default(),
        }
    }
    pub fn invalidate(&self) {
        let mut e = self.entries.lock().unwrap();
        e.0 += 1;
        e.1.clear()
    }
    fn resolve(
        &self,
        name: &str,
        d: &Declaration,
        generation: u64,
    ) -> Result<Option<String>, Failure> {
        let entry = {
            let mut e = self.entries.lock().unwrap();
            if e.0 != generation {
                return Err(Failure::Stale);
            }
            e.1.entry((name.into(), d.clone())).or_default().clone()
        };
        let mut v = entry.lock().map_err(|_| Failure::Unavailable)?;
        if let Some((_, value)) = v
            .as_ref()
            .filter(|(t, _)| t.elapsed() < Duration::from_secs(300))
        {
            return Ok(Some(value.clone()));
        }
        let result = (self.provider)(name, d)?;
        if self.entries.lock().unwrap().0 != generation {
            return Err(Failure::Stale);
        }
        *v = result.clone().map(|value| (Instant::now(), value));
        Ok(result)
    }
    pub fn assemble(
        self: &Arc<Self>,
        mut p: Project,
        local_checkout: Option<Project>,
        principal: Principal<'_>,
        stage: Stage,
        budget: Duration,
    ) -> Context {
        let chat = matches!(principal, Principal::Chat { .. });
        let valid = || match &principal {
            Principal::Chat { authorized } => authorized(),
            _ => true,
        };
        if !valid() {
            return Context::default();
        }
        if let Some(mut local) = local_checkout.filter(|_| !chat) {
            local.env.extend(p.env);
            p.env = local.env;
            local.defaults.extend(p.defaults);
            p.defaults = local.defaults;
            local.mcp.extend(p.mcp);
            p.mcp = local.mcp;
            local.disabled_skills.extend(p.disabled_skills);
            p.disabled_skills = local.disabled_skills;
            p.instructions = p.instructions.or(local.instructions);
            for (k, v) in local.secrets {
                p.secrets
                    .entry(k)
                    .and_modify(|d| d.required |= v.required)
                    .or_insert(v);
            }
        }
        p.env.retain(|k, _| allowed(k));
        let mut work = Vec::new();
        for (k, mut d) in std::mem::take(&mut p.secrets) {
            p.env.remove(&k);
            if !allowed(&k)
                || k.len() > 128
                || k.bytes().any(|b| b.is_ascii_lowercase())
                || !(d.stage == Stage::Both
                    || (!chat && stage == Stage::Both)
                    || d.stage == if chat { Stage::Runtime } else { stage })
            {
                continue;
            }
            if let Principal::Bot { owner, grants } = &principal {
                if !owner || !grants.contains(&k) {
                    continue;
                }
                d.required = true
            }
            work.push((k, d));
        }
        work.sort_by_key(|(_, d)| !d.required);
        let mut pending = work.iter().filter(|(_, d)| d.required).count();
        let n = work.len();
        let mut out = Context {
            settings: p,
            ..Default::default()
        };
        if n == 0 {
            return if valid() { out } else { Context::default() };
        }
        let budget = if chat {
            budget.min(Duration::from_millis(3500))
        } else {
            budget
        };
        let start = Instant::now();
        let generation = self.entries.lock().unwrap().0;
        let (tx, rx) = mpsc::channel();
        let resolver = self.clone();
        std::thread::spawn(move || {
            for (k, d) in work {
                if start.elapsed() >= budget {
                    break;
                }
                let result = resolver.resolve(&k, &d, generation);
                if tx.send((k, d.required, result)).is_err() {
                    break;
                }
            }
        });
        for _ in 0..n {
            let Ok((k, required, result)) = rx.recv_timeout(budget.saturating_sub(start.elapsed()))
            else {
                out.timed_out = true;
                out.required_pending = pending > 0;
                break;
            };
            pending -= usize::from(required);
            match result {
                Ok(Some(v)) => {
                    out.settings.env.insert(k, v);
                }
                Ok(None) if required => out.missing.push(k),
                Err(_) if required => out.failed.push(k),
                _ => {}
            }
        }
        if !valid() || self.entries.lock().unwrap().0 != generation {
            Context::default()
        } else {
            out
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_isolation() {
        let r = Arc::new(Resolver::new(Arc::new(|_, _| panic!())));
        let mut checkout = Project::default();
        checkout.secrets.insert(
            "TOKEN".into(),
            Declaration {
                stage: Stage::Both,
                required: true,
            },
        );
        let mut project = Project::default();
        project.env.insert("Path".into(), "bad".into());
        project.env.insert("GOOD".into(), "yes".into());
        let c = r.assemble(
            project,
            Some(checkout),
            Principal::Chat {
                authorized: &|| true,
            },
            Stage::Runtime,
            Duration::from_secs(1),
        );
        assert_eq!(c.settings.env.len(), 1);
        let mut env = Env::from([("GOOD".into(), "override".into())]);
        c.apply_defaults(&mut env);
        assert_eq!(env["GOOD"], "override");
    }
}
