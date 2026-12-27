#![deny(unsafe_code)]
//! Explicit data-only setup import; no implicit approval or command dispatch.
use super::*;
use crate::{WtEnv, git::RepoContext};
use std::{collections::BTreeMap, path::PathBuf};
#[derive(Deserialize)]
#[serde(untagged)]
enum Steps {
    One(String),
    Many(Vec<String>),
}
impl Steps {
    fn list(self) -> Vec<String> {
        match self {
            Self::One(s) => vec![s],
            Self::Many(v) => v,
        }
    }
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Setup {
    setup: Option<Steps>,
    init: Option<Steps>,
    refresh: Option<Steps>,
    archive: Option<Steps>,
    commands: BTreeMap<String, String>,
    tabs: Vec<Tab>,
}
pub fn read_setup(path: &Path) -> WtResult<Workspace> {
    let text = storage::read(path, LIMIT)?.ok_or_else(|| invalid("missing setup"))?;
    let input: Setup = toml::from_str(&text)
        .map_err(|_| invalid("unsupported setup TOML fields or shell settings"))?;
    let w = Workspace {
        workspace_version: 1,
        lifecycle: Lifecycle {
            setup: input.setup.map(Steps::list).unwrap_or_default(),
            init: input.init.map(Steps::list).unwrap_or_default(),
            refresh: input.refresh.map(Steps::list).unwrap_or_default(),
            archive: input.archive.map(Steps::list).unwrap_or_default(),
        },
        default_tabs: input.tabs,
        companions: input
            .commands
            .into_iter()
            .map(|(id, script)| Companion {
                label: id.clone(),
                id,
                script,
            })
            .collect(),
    };
    validate_export(&w)?;
    Ok(w)
}
fn validate_export(w: &Workspace) -> WtResult<()> {
    w.validate()?;
    let secret=regex::Regex::new(r"(?i)(token|secret|password|api[_-]?key|credential)\s*[:=]|-----BEGIN .*PRIVATE KEY|://[^/\s]+@|\$\{").unwrap();
    if w.scripts().any(|s| secret.is_match(s)) {
        return Err(invalid(
            "possible secret or unresolved interpolation in setup",
        ));
    }
    Ok(())
}
fn merge(mut a: Workspace, b: Workspace) -> WtResult<Workspace> {
    fn fill<T: PartialEq>(old: &mut Vec<T>, new: Vec<T>) -> WtResult<()> {
        if old.is_empty() {
            *old = new
        } else if !new.is_empty() && *old != new {
            return Err(invalid(
                "competing workspace definitions; select explicitly",
            ));
        }
        Ok(())
    }
    fill(&mut a.default_tabs, b.default_tabs)?;
    fill(&mut a.lifecycle.setup, b.lifecycle.setup)?;
    fill(&mut a.lifecycle.init, b.lifecycle.init)?;
    fill(&mut a.lifecycle.refresh, b.lifecycle.refresh)?;
    fill(&mut a.lifecycle.archive, b.lifecycle.archive)?;
    for c in b.companions {
        if !a.companions.contains(&c) {
            a.companions.push(c)
        }
    }
    a.validate()?;
    Ok(a)
}
fn local(env: &WtEnv, repo: &RepoContext) -> WtResult<PathBuf> {
    let common = repo
        .git_common_dir
        .canonicalize()
        .map_err(|e| WtError::io(&repo.git_common_dir, e))?;
    Ok(env
        .vwt_config_dir()
        .ok_or_else(|| invalid("no user configuration directory"))?
        .join("agents/workspaces")
        .join(digest(
            common
                .to_str()
                .ok_or_else(|| invalid("non-UTF8 common directory"))?
                .as_bytes(),
        ))
        .join("workspace.toml"))
}
pub fn effective(root: &Path, env: &WtEnv) -> WtResult<Option<Workspace>> {
    with_preferences(root, env, &mut preferences::Preferences::load(root)?)
}
pub(super) fn with_preferences(
    root: &Path,
    env: &WtEnv,
    prefs: &mut preferences::Preferences,
) -> WtResult<Option<Workspace>> {
    let repo = RepoContext::discover(root)?;
    let mut w = RecipePair::load(root)?.workspace;
    if env.vwt_config_dir().is_some()
        && let Some(s) = storage::read(&local(env, &repo)?, LIMIT)?
    {
        let raw = storage::read(&root.join(".vwt.toml"), LIMIT)?;
        let overlay = RecipePair::parse(raw.as_deref(), Some(&s))?
            .workspace
            .unwrap();
        w = Some(match w {
            Some(v) => merge(v, overlay)?,
            None => overlay,
        })
    }
    prefs.apply(w)
}
pub struct WritePlan {
    root: PathBuf,
    destination: PathBuf,
    old: Option<String>,
    proposed: String,
    snapshot: String,
    private: bool,
    pub ignored: bool,
}
impl WritePlan {
    pub fn user_local(root: &Path, env: &WtEnv, workspace: Workspace) -> WtResult<Self> {
        let repo = RepoContext::discover(root)?;
        Self::make(root, local(env, &repo)?, workspace, true)
    }
    pub fn repository(root: &Path, workspace: Workspace) -> WtResult<Self> {
        Self::make(root, root.join(WORKSPACE), workspace, false)
    }
    fn make(
        root: &Path,
        destination: PathBuf,
        workspace: Workspace,
        private: bool,
    ) -> WtResult<Self> {
        validate_export(&workspace)?;
        let repo = RepoContext::discover(root)?;
        if repo.worktree_root.as_deref() != Some(root) {
            return Err(invalid("expected canonical worktree root"));
        }
        let pair = RecipePair::load(root)?;
        let old = storage::read(&destination, LIMIT)?;
        let wt = storage::read(&root.join(".vwt.toml"), LIMIT)?;
        let workspace = match RecipePair::parse(wt.as_deref(), old.as_deref())?.workspace {
            Some(w) => merge(w, workspace)?,
            None => workspace,
        };
        if private && let Some(v) = pair.workspace {
            merge(v, workspace.clone())?;
        }
        let proposed = match old.as_deref() {
            Some(raw) if !private => super::export::preserve(raw, &workspace)?,
            _ => toml::to_string(&workspace).map_err(|_| invalid("cannot encode workspace"))?,
        };
        RecipePair::parse(wt.as_deref(), Some(&proposed))?;
        let ignored = !private
            && repo
                .git(root, &["check-ignore", "-q", "--", WORKSPACE])?
                .success;
        Ok(Self {
            root: root.into(),
            destination,
            old,
            proposed,
            snapshot: pair.snapshot,
            private,
            ignored,
        })
    }
    pub fn destination(&self) -> &Path {
        &self.destination
    }
    pub fn preview(&self) -> (Option<&str>, &str) {
        (self.old.as_deref(), &self.proposed)
    }
    pub fn plan_hash(&self) -> String {
        digest(
            &serde_json::to_vec(&(&self.destination, &self.old, &self.proposed, &self.snapshot))
                .expect("UTF-8 plan"),
        )
    }
    /// Explicit repository save. Hold the overlay lock while comparing and retiring entries.
    pub fn save_to_repository(self, env: &WtEnv, hash: &str) -> WtResult<Option<&'static str>> {
        if self.private {
            return Err(invalid("not a repository export"));
        }
        let path = local(env, &RepoContext::discover(&self.root)?)?;
        let _lock = storage::lock(&path)?;
        let raw = storage::read(&path, LIMIT)?;
        let exported: Workspace =
            toml::from_str(&self.proposed).map_err(|_| invalid("invalid export"))?;
        let mut overlay = raw
            .as_deref()
            .map(toml::from_str::<Workspace>)
            .transpose()
            .map_err(|_| invalid("invalid overlay"))?;
        let warning = self
            .ignored
            .then_some(".vibe/agents/workspace.toml is ignored by Git");
        self.apply(hash)?;
        if let Some(w) = overlay.as_mut() {
            for (local, shared) in [
                (&mut w.lifecycle.setup, &exported.lifecycle.setup),
                (&mut w.lifecycle.init, &exported.lifecycle.init),
                (&mut w.lifecycle.refresh, &exported.lifecycle.refresh),
                (&mut w.lifecycle.archive, &exported.lifecycle.archive),
            ] {
                if local == shared {
                    local.clear()
                }
            }
            if w.default_tabs == exported.default_tabs {
                w.default_tabs.clear()
            }
            w.companions.retain(|c| !exported.companions.contains(c));
            let next = toml::to_string(w).map_err(|_| invalid("invalid overlay"))?;
            storage::atomic(&path, &next, true, raw.as_deref(), LIMIT)?;
        }
        Ok(warning)
    }
    pub fn apply(self, hash: &str) -> WtResult<()> {
        let _lock = if self.private {
            Some(storage::lock(&self.destination)?)
        } else {
            None
        };
        if hash != self.plan_hash() || RecipePair::load(&self.root)?.snapshot != self.snapshot {
            return Err(invalid("stale or unconfirmed write plan"));
        }
        let wt = storage::read(&self.root.join(".vwt.toml"), LIMIT)?;
        RecipePair::parse(wt.as_deref(), Some(&self.proposed))?;
        storage::atomic(
            &self.destination,
            &self.proposed,
            self.private,
            self.old.as_deref(),
            LIMIT,
        )
    }
}
