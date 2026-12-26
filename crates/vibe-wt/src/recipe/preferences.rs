#![deny(unsafe_code)]
//! Repository recipe inputs. Shared documents cannot supply personal scripts or consent.
use super::*;
use std::collections::BTreeMap;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub initial_base_ref: String,
    pub display_name_and_shortcode: BTreeMap<String, String>,
    pub hide_from_sidebar: Option<bool>,
    pub icon_and_color: BTreeMap<String, String>,
    yaml_worktree_defaults: WorktreeDefaults,
    yaml_commands: Commands,
    yaml_issue_command: String,
    yaml_default_tabs: Vec<StartupTab>,
    yaml_scripts: Option<Lifecycle>,
    hook_local_scripts: Option<Lifecycle>,
    hook_command_source_policy: Option<String>,
    hook_setup_run_policy: Option<String>,
    hook_trust_approvals: BTreeMap<String, toml::Value>,
}
impl Preferences {
    pub fn load(root: &Path) -> WtResult<Self> {
        let mut values = toml::Table::new();
        for (file, shared) in [("settings.toml", true), ("settings.local.toml", false)] {
            let Some(text) = storage::read(&root.join(".vibe").join(file), LIMIT)? else {
                continue;
            };
            let doc: toml::Table =
                toml::from_str(&text).map_err(|_| invalid("invalid repository settings"))?;
            if let Some(repo) = doc.get("agents").and_then(|v| v.get("repo")) {
                for (k, v) in repo
                    .as_table()
                    .ok_or_else(|| invalid("expected agents.repo table"))?
                {
                    if !shared
                        || matches!(
                            k.as_str(),
                            "initial_base_ref" | "display_name_and_shortcode" | "icon_and_color"
                        )
                    {
                        values.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        values
            .try_into()
            .map_err(|_| invalid("invalid repository recipe preferences"))
    }
    pub fn base(&self) -> Option<&str> {
        if !self.initial_base_ref.trim().is_empty() {
            return Some(&self.initial_base_ref);
        }
        self.yaml_worktree_defaults
            .base
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    }
    // Local policy may veto the selected scripts, but never substitutes for host consent.
    pub fn check(&self, setup: bool, scripts: &[String]) -> WtResult<()> {
        if setup && !scripts.is_empty() && self.hook_setup_run_policy.as_deref() == Some("ask") {
            return Err(invalid("setup requires explicit run policy"));
        }
        if !self.hook_trust_approvals.is_empty()
            && scripts.iter().any(|s| {
                self.hook_trust_approvals
                    .get(&digest(s.as_bytes()))
                    .and_then(toml::Value::as_bool)
                    == Some(false)
            })
        {
            return Err(invalid("repository script approval revoked"));
        }
        Ok(())
    }
    pub fn apply(&mut self, workspace: Option<Workspace>) -> WtResult<Option<Workspace>> {
        if workspace.is_none()
            && self.yaml_scripts.is_none()
            && self.hook_local_scripts.is_none()
            && self.yaml_commands.0.is_empty()
            && self.yaml_issue_command.is_empty()
            && self.yaml_default_tabs.is_empty()
        {
            return Ok(None);
        }
        let mut w = workspace.unwrap_or_else(|| Workspace {
            workspace_version: 1,
            lifecycle: Lifecycle::default(),
            default_tabs: vec![],
            companions: vec![],
        });
        let mut shared = self.yaml_scripts.take().unwrap_or(w.lifecycle);
        let local = self.hook_local_scripts.take().unwrap_or_default();
        match self
            .hook_command_source_policy
            .as_deref()
            .unwrap_or("shared-only")
        {
            "shared-only" => (),
            "local-only" => shared = local,
            "run-both" => {
                shared.setup.extend(local.setup);
                shared.init.extend(local.init);
                shared.refresh.extend(local.refresh);
                shared.archive.extend(local.archive);
            }
            _ => return Err(invalid("unknown hook command source")),
        }
        match self
            .hook_setup_run_policy
            .as_deref()
            .unwrap_or("run-by-default")
        {
            "run-by-default" => (),
            "skip-by-default" => shared.setup.clear(),
            "ask" => (),
            _ => return Err(invalid("unknown setup run policy")),
        }
        w.lifecycle = shared;
        if self.yaml_commands.0.len() > 256 || self.yaml_default_tabs.len() > 256 {
            return Err(invalid("too many commands or tabs"));
        }
        let mut commands = std::mem::take(&mut self.yaml_commands.0);
        if !self.yaml_issue_command.is_empty() {
            commands.insert(
                "issue".into(),
                CommandSpec::flat(std::mem::take(&mut self.yaml_issue_command)),
            );
        }
        for (id, command) in commands {
            w.companions.retain(|c| c.id != id);
            w.companions.push(Companion {
                label: command
                    .description
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| id.clone()),
                id,
                script: command.command,
            });
        }
        if !self.yaml_default_tabs.is_empty() {
            w.default_tabs.clear();
            for (index, tab) in self.yaml_default_tabs.iter().enumerate() {
                let (title, companion_id) = match tab {
                    StartupTab::Legacy(title) => (
                        title.clone(),
                        w.companions
                            .iter()
                            .any(|c| c.id == *title)
                            .then(|| title.clone()),
                    ),
                    StartupTab::Record {
                        title,
                        color,
                        command,
                    } => {
                        if color.as_ref().is_some_and(|c| {
                            !c.starts_with('#')
                                || !matches!(c.len(), 4 | 7)
                                || !c[1..].bytes().all(|b| b.is_ascii_hexdigit())
                        }) {
                            return Err(invalid("invalid tab color"));
                        }
                        let title = title
                            .clone()
                            .unwrap_or_else(|| format!("Terminal {}", index + 1));
                        let companion = command.as_ref().map(|script| {
                            let id = format!("startup-tab-{index}");
                            w.companions.push(Companion {
                                id: id.clone(),
                                label: title.clone(),
                                script: script.clone(),
                            });
                            id
                        });
                        (title, companion)
                    }
                };
                w.default_tabs.push(Tab {
                    kind: if companion_id.is_some() {
                        "companion"
                    } else {
                        "terminal"
                    }
                    .into(),
                    title,
                    companion_id,
                });
            }
        }
        w.validate()?;
        Ok(Some(w))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct CommandSpec {
    pub command: String,
    pub description: Option<String>,
    pub port: Option<std::num::NonZeroU16>,
    pub icon: Option<String>,
}
impl CommandSpec {
    fn flat(command: String) -> Self {
        Self {
            command,
            description: None,
            port: None,
            icon: None,
        }
    }
}
#[derive(Default)]
struct Commands(BTreeMap<String, CommandSpec>);
impl<'de> Deserialize<'de> for Commands {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Input {
            Named(BTreeMap<String, Entry>),
            List(Vec<Named>),
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Entry {
            Flat(String),
            Record(CommandSpec),
        }
        #[derive(Deserialize)]
        struct Named {
            #[serde(alias = "id")]
            name: String,
            #[serde(flatten)]
            spec: CommandSpec,
        }
        let mut commands = Self::default();
        match Input::deserialize(d)? {
            Input::Named(map) => {
                for (name, value) in map {
                    commands.0.insert(
                        name,
                        match value {
                            Entry::Flat(s) => CommandSpec::flat(s),
                            Entry::Record(c) => c,
                        },
                    );
                }
            }
            Input::List(list) => {
                for item in list {
                    if commands.0.insert(item.name, item.spec).is_some() {
                        return Err(serde::de::Error::custom("duplicate command"));
                    }
                }
            }
        }
        Ok(commands)
    }
}
#[derive(Deserialize)]
#[serde(untagged)]
enum StartupTab {
    Legacy(String),
    Record {
        title: Option<String>,
        color: Option<String>,
        command: Option<String>,
    },
}

/// Resolve presentation metadata alongside the same startup selections used by ScriptPlan.
pub struct LaunchMenu {
    pub commands: BTreeMap<String, CommandSpec>,
    pub tabs: Vec<(Tab, Option<String>)>,
}
pub fn launch_menu(root: &Path, env: &crate::WtEnv) -> WtResult<LaunchMenu> {
    let mut prefs = Preferences::load(root)?;
    let commands = prefs.yaml_commands.0.clone();
    let workspace = import::with_preferences(root, env, &mut prefs)?;
    let tabs = workspace
        .into_iter()
        .flat_map(|w| w.default_tabs)
        .enumerate()
        .map(|(i, tab)| {
            let color = match prefs.yaml_default_tabs.get(i) {
                Some(StartupTab::Record { color, .. }) => color.clone(),
                _ => None,
            };
            (tab, color)
        })
        .collect();
    Ok(LaunchMenu { commands, tabs })
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct WorktreeDefaults {
    base: Option<String>,
    #[serde(alias = "shared_dirs", alias = "shared")]
    pub shared_directories: Vec<String>,
    #[serde(
        alias = "untracked_include",
        alias = "include_untracked",
        alias = "untracked_include_paths"
    )]
    pub untracked_includes: Vec<String>,
}
impl Preferences {
    pub(super) fn defaults(self) -> WtResult<WorktreeDefaults> {
        let d = self.yaml_worktree_defaults;
        if d.shared_directories.len() > 100 || d.untracked_includes.len() > 100 {
            return Err(invalid("too many worktree paths"));
        }
        let mut seen: Vec<&Path> = vec![];
        for s in d.shared_directories.iter().chain(&d.untracked_includes) {
            let p = Path::new(s);
            if !crate::secret_filter::is_safe_relative_path(p)
                || s.contains(['\\', ':'])
                || s.split('/').any(|c| c.eq_ignore_ascii_case(".git"))
                || seen.iter().any(|q| q.starts_with(p) || p.starts_with(q))
            {
                return Err(invalid("unsafe or overlapping worktree paths"));
            }
            seen.push(p);
        }
        Ok(d)
    }
}

#[derive(Deserialize)]
struct Approval {
    #[serde(alias = "hash", alias = "sha256")]
    content_hash: String,
    #[serde(alias = "timestamp", alias = "approved_at_ms")]
    approved_at: u64,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Grants {
    One(Approval),
    Many(Vec<Approval>),
    ByHash(BTreeMap<String, u64>),
}
impl Grants {
    fn allows(&self, hash: &str) -> bool {
        let matches = |a: &Approval| a.approved_at > 0 && a.content_hash == hash;
        match self {
            Self::One(a) => matches(a),
            Self::Many(list) => list.iter().any(matches),
            Self::ByHash(map) => map.get(hash).is_some_and(|t| *t > 0),
        }
    }
}
/// Only host records may authorize execution. Project approvals into an ephemeral
/// store for this selection, never into the persistent, unscoped legacy store.
pub(super) fn approval_store(
    env: &crate::WtEnv,
    key: &str,
    kind: &str,
    scripts: &[String],
) -> WtResult<crate::config::ApprovalsStore> {
    use crate::config::ApprovalsStore;
    let host = crate::repo_settings::Settings::load(env)?;
    if let Some(value) = host.repo("hook_trust_approvals") {
        let ledger: BTreeMap<String, BTreeMap<String, Grants>> = value
            .clone()
            .try_into()
            .map_err(|_| invalid("invalid host hook ledger"))?;
        let mut store = ApprovalsStore::default();
        if let Some(grants) = ledger
            .get(&digest(key.as_bytes()))
            .or_else(|| ledger.get(key))
            .and_then(|kinds| kinds.get(kind))
        {
            for script in scripts {
                if grants.allows(&digest(script.as_bytes())) {
                    store.approve(key, script)?;
                }
            }
        }
        return Ok(store);
    }
    Ok(env
        .approvals_path()
        .map(|p| ApprovalsStore::load(&p))
        .transpose()?
        .unwrap_or_default())
}
