#![deny(unsafe_code)]
//! Host-owned planning inputs. Never consult a checkout for launch consent or account data.
use crate::{
    WtEnv, WtResult,
    recipe::{invalid, storage, task::Member},
};
use std::path::{Path, PathBuf};
const LIMIT: usize = 4 * 1024 * 1024;
#[derive(Default)]
pub struct Settings(toml::Table);
impl Settings {
    pub fn load(env: &WtEnv) -> WtResult<Self> {
        let Some(root) = &env.vibe_settings else {
            return Ok(Self::default());
        };
        let text = storage::read(&root.join("settings.toml"), LIMIT)?.unwrap_or_default();
        let doc: toml::Table =
            toml::from_str(&text).map_err(|_| invalid("invalid host settings"))?;
        Ok(Self(doc))
    }
    /// Overlay only private per-checkout planning keys. Never accept account bindings,
    /// host integrations or automatic trust from repository files.
    pub fn for_checkout(env: &WtEnv, root: &Path) -> WtResult<Self> {
        let mut settings = Self::load(env)?;
        let Some(raw) = storage::read(&root.join(".vibe/settings.local.toml"), LIMIT)? else {
            return Ok(settings);
        };
        let local: toml::Table =
            toml::from_str(&raw).map_err(|_| invalid("invalid local settings"))?;
        if let Some(values) = local
            .get("agents")
            .and_then(|v| v.get("repo"))
            .and_then(|v| v.as_table())
        {
            let mut table = &mut settings.0;
            for k in ["agents", "repo"] {
                table = table
                    .entry(k)
                    .or_insert_with(|| toml::Value::Table(Default::default()))
                    .as_table_mut()
                    .ok_or_else(|| invalid("invalid host settings table"))?;
            }
            for key in [
                "external_worktree_visibility",
                "icon",
                "icon_and_color",
                "fork_sync_mode",
                "hook_agent_startup_policy",
                "windows_project_runtime",
                "workspace_cleanup_policy",
                "worktree_shared_paths",
                "cow",
                "project_members",
            ] {
                if let Some(value) = values.get(key) {
                    table.insert(key.into(), value.clone());
                }
            }
        }
        Ok(settings)
    }
    pub(crate) fn get(&self, group: &str, key: &str) -> Option<&toml::Value> {
        self.0.get("agents")?.get(group)?.get(key)
    }
    pub(crate) fn repo(&self, key: &str) -> Option<&toml::Value> {
        self.get("repo", key)
    }
    pub fn skip_delete_confirm(&self) -> bool {
        self.get("workspaces", "skip_delete_confirm")
            .and_then(toml::Value::as_bool)
            == Some(true)
    }
    /// Preserve other local sources without copying inherited host defaults into L3.
    pub fn local_visibility(path: &Path) -> WtResult<toml::Table> {
        let local = Self::for_checkout(&WtEnv::empty(), path)?;
        match local.repo("external_worktree_visibility") {
            None => Ok(Default::default()),
            Some(v) => v
                .as_table()
                .cloned()
                .ok_or_else(|| invalid("invalid external visibility")),
        }
    }
    pub fn has_icon_override(&self) -> bool {
        self.repo("icon").is_some()
            || self
                .repo("icon_and_color")
                .and_then(|v| v.get("icon"))
                .is_some()
    }
    fn legacy_rule(&self, path: &Path) -> Option<&str> {
        self.get("general", "external_worktrees")?
            .get("roots")?
            .as_array()?
            .iter()
            .rev()
            .find(|r| r.get("path").and_then(toml::Value::as_str).map(Path::new) == Some(path))?
            .get("visibility")?
            .as_str()
    }
    pub fn pending_external_rule(&self, path: &Path) -> Option<&str> {
        if self.repo("external_worktree_visibility").is_some() {
            return None;
        }
        self.legacy_rule(path)
            .filter(|v| matches!(*v, "show" | "hide"))
    }
    pub fn external_rule(&self, path: &Path) -> &str {
        match self.repo("external_worktree_visibility") {
            Some(v) => v.get("external").and_then(toml::Value::as_str),
            None => self.pending_external_rule(path),
        }
        .unwrap_or("inherit")
    }
    /// Call only after the replacement checkout preference was saved successfully.
    pub fn retire_external_rule(&self, env: &WtEnv, path: &Path) -> WtResult<()> {
        if self.legacy_rule(path).is_none() {
            return Ok(());
        }
        let file = env
            .vibe_settings
            .as_ref()
            .ok_or_else(|| invalid("missing settings root"))?
            .join("settings.toml");
        edit_settings(&file, |doc| {
            if let Some(table) = doc
                .get_mut("agents")
                .and_then(|v| v.get_mut("general"))
                .and_then(|v| v.get_mut("external_worktrees"))
                .and_then(toml::Value::as_table_mut)
                && let Some(roots) = table.get_mut("roots").and_then(toml::Value::as_array_mut)
            {
                roots.retain(|r| {
                    r.get("path").and_then(toml::Value::as_str).map(Path::new) != Some(path)
                });
                if roots.is_empty() {
                    table.remove("roots");
                }
            }
            Ok(())
        })
    }
    pub fn unlink_forge(env: &WtEnv, keys: &[&str]) -> WtResult<()> {
        let file = env
            .user_config_path()
            .ok_or_else(|| invalid("missing user config"))?;
        if storage::read(&file, LIMIT)?.is_none() {
            return Ok(());
        }
        edit_settings(&file, |doc| {
            if let Some(rows) = doc.get_mut("forge_repos") {
                rows.as_array_mut()
                    .ok_or_else(|| invalid("invalid forge links"))?
                    .retain(|r| {
                        !r.get("repo")
                            .and_then(toml::Value::as_str)
                            .is_some_and(|s| {
                                keys.iter().any(|key| {
                                    s == *key
                                        || (!Path::new(key).is_absolute()
                                            && s.eq_ignore_ascii_case(key))
                                })
                            })
                    });
            }
            Ok(())
        })
    }
    pub fn visible_in(&self, repo: &Path, path: &Path, managed: bool) -> bool {
        if !managed && let Some(rule) = self.pending_external_rule(repo) {
            return rule == "show";
        }
        self.visible(path, managed)
    }
    pub fn visible(&self, path: &Path, managed: bool) -> bool {
        if managed {
            return true;
        }
        self.repo("external_worktree_visibility")
            .and_then(|v| Self::visibility(v, path))
            .or_else(|| Self::visibility(self.get("general", "external_worktrees")?, path))
            .is_some_and(|s| matches!(s, "show" | "prompt"))
    }
    fn visibility<'a>(v: &'a toml::Value, path: &Path) -> Option<&'a str> {
        let source = if path.components().any(|c| c.as_os_str() == "agent-scratch") {
            "agent-scratch"
        } else {
            "external"
        };
        let rule = v
            .get("roots")
            .and_then(|r| r.as_array())
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let root = Path::new(r.get("path")?.as_str()?);
                (root.is_absolute() && path.starts_with(root))
                    .then_some((root, r.get("visibility")?))
            })
            .max_by_key(|(p, _)| p.components().count())
            .map(|(_, r)| r);
        rule.or_else(|| v.get(source))
            .or_else(|| v.get("external"))
            .and_then(|v| v.as_str())
            .or_else(|| v.as_str())
    }
    pub fn fork_sync(&self, has_upstream_fork: bool, clean_fast_forward: bool) -> SyncAction {
        if !has_upstream_fork {
            return SyncAction::Skip;
        }
        match self.repo("fork_sync_mode").and_then(|v| v.as_str()) {
            Some("off") => SyncAction::Skip,
            Some("safe-auto") if clean_fast_forward => SyncAction::FastForwardOnly,
            _ => SyncAction::Prompt,
        }
    }
    /// A pre-trust request is only eligible after per-launch approval; this never grants consent.
    pub fn launch(
        &self,
        setup_pending: bool,
        global_enabled: bool,
        inherit_pretrust: bool,
        approved: bool,
    ) -> Launch {
        let pretrust = match self.repo("agent_workspace_trust") {
            None => inherit_pretrust,
            Some(v) => v.as_str() == Some("pre-trust"),
        };
        Launch {
            ready: !setup_pending
                || self
                    .repo("hook_agent_startup_policy")
                    .is_none_or(|v| v.as_str() == Some("start-immediately")),
            request_trust: global_enabled && approved && pretrust,
        }
    }
    /// Resolve Windows launch argv, keeping the distribution separate from the command.
    pub fn windows_command(
        &self,
        global: Option<&str>,
        git: bool,
        program: &str,
    ) -> WtResult<Vec<String>> {
        let obj = self.repo("windows_project_runtime");
        let mode = obj
            .and_then(|v| v.get("mode"))
            .and_then(|v| v.as_str())
            .unwrap_or("inherit-global");
        let distro = match mode {
            "inherit-global" => global,
            "windows-host" => None,
            "wsl" => {
                let d = obj
                    .and_then(|v| v.get("distro"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| invalid("missing WSL distribution"))?;
                if git
                    && obj.and_then(|v| v.get("git")).and_then(|v| v.as_str())
                        == Some("windows-host")
                {
                    None
                } else {
                    Some(d)
                }
            }
            _ => return Err(invalid("unknown runtime")),
        };
        match distro {
            None => Ok(vec![program.into()]),
            Some(d)
                if !d.trim().is_empty()
                    && !d.starts_with('-')
                    && !d.chars().any(char::is_control) =>
            {
                Ok(vec![
                    "wsl.exe".into(),
                    "--distribution".into(),
                    d.into(),
                    "--exec".into(),
                    program.into(),
                ])
            }
            _ => Err(invalid("invalid WSL distribution")),
        }
    }
    pub(crate) fn cow(&self) -> WtResult<bool> {
        match self.repo("cow") {
            None => Ok(false),
            Some(value) => value
                .as_bool()
                .ok_or_else(|| invalid("expected boolean cow setting")),
        }
    }
    pub fn shared_paths(
        &self,
        primary: &Path,
        destination: &Path,
        reflink: bool,
    ) -> WtResult<Vec<Share>> {
        let Some(value) = self.repo("worktree_shared_paths") else {
            return Ok(vec![]);
        };
        let mut plan: Vec<Share> = vec![];
        for v in value
            .as_array()
            .ok_or_else(|| invalid("expected shared path list"))?
        {
            let relative = safe_relative(v.as_str().unwrap_or_default())?;
            let source = primary.join(relative);
            let target = destination.join(relative);
            storage::guard(&source)?;
            storage::guard(&target)?;
            if plan
                .iter()
                .any(|p| p.target.starts_with(&target) || target.starts_with(&p.target))
            {
                return Err(invalid("overlapping shared paths"));
            }
            plan.push(Share {
                source,
                target,
                reflink,
            });
        }
        Ok(plan)
    }
    pub fn members(&self) -> WtResult<Vec<Member>> {
        let Some(rows) = self.repo("project_members") else {
            return Ok(vec![]);
        };
        rows.as_array()
            .ok_or_else(|| invalid("expected member list"))?
            .iter()
            .map(|r| {
                let text = |k: &str| r.get(k).and_then(|v| v.as_str());
                let source =
                    PathBuf::from(text("source").or_else(|| text("path")).unwrap_or_default());
                if !source.is_absolute() {
                    return Err(invalid("expected absolute member source"));
                }
                let relative = safe_relative(
                    text("relative")
                        .or_else(|| text("relative_path"))
                        .or_else(|| source.file_name()?.to_str())
                        .unwrap_or_default(),
                )?
                .to_owned();
                let base =
                    text("base")
                        .or_else(|| text("default_base_branch"))
                        .map(|b| match text("default_remote") {
                            Some(remote) => format!("{remote}/{b}"),
                            None => b.to_owned(),
                        });
                Ok(Member {
                    source,
                    relative,
                    base,
                    folder: text("kind") == Some("folder")
                        || r.get("folder").and_then(|v| v.as_bool()) == Some(true),
                })
            })
            .collect()
    }
}
fn edit_settings(
    path: &Path,
    update: impl FnOnce(&mut toml::Table) -> WtResult<()>,
) -> WtResult<()> {
    let _lock = storage::lock(path)?;
    let before = storage::read(path, LIMIT)?;
    let mut doc: toml::Table = toml::from_str(before.as_deref().unwrap_or_default())
        .map_err(|_| invalid("invalid settings"))?;
    let old = doc.clone();
    update(&mut doc)?;
    if doc != old {
        storage::atomic(
            path,
            &toml::to_string(&doc).map_err(|_| invalid("invalid settings"))?,
            true,
            before.as_deref(),
            LIMIT,
        )?;
    }
    Ok(())
}
#[test]
fn repo_settings_personal_confirmation_only() {
    assert!(!Settings::default().skip_delete_confirm());
    let doc = toml::from_str("[agents.workspaces]\nskip_delete_confirm=true").unwrap();
    assert!(Settings(doc).skip_delete_confirm());
}
fn safe_relative(s: &str) -> WtResult<&Path> {
    if s.contains(['\\', ':', '\0'])
        || s.split('/')
            .any(|p| matches!(p, "" | "." | "..") || p.eq_ignore_ascii_case(".git"))
    {
        return Err(invalid("unsafe relative path"));
    }
    Ok(Path::new(s))
}
#[derive(Debug, PartialEq, Eq)]
pub enum SyncAction {
    Skip,
    Prompt,
    FastForwardOnly,
}
#[derive(Debug)]
pub struct Launch {
    pub ready: bool,
    pub request_trust: bool,
}
#[derive(Debug)]
pub struct Share {
    pub source: PathBuf,
    pub target: PathBuf,
    pub reflink: bool,
}

/// The catalog's projects map is an inventory, not a group. Only migrate explicit groups.
/// Preserve unrelated catalog records and never remove a group before its durable write.
pub fn project_members(env: &WtEnv, state: &Path) -> WtResult<Vec<Member>> {
    let settings = Settings::load(env)?;
    if settings.repo("project_members").is_some() {
        return settings.members();
    }
    let file = state.join("agents/projects.json");
    if !file.exists() {
        return Ok(vec![]);
    }
    let _catalog = storage::lock(&file)?;
    let Some(old) = storage::read(&file, LIMIT)? else {
        return Ok(vec![]);
    };
    let mut data: serde_json::Value =
        serde_json::from_str(&old).map_err(|_| invalid("invalid catalog"))?;
    let Some(group) = data
        .as_object_mut()
        .and_then(|o| o.remove("project_members"))
    else {
        return Ok(vec![]);
    };
    let path = env
        .vibe_settings
        .as_ref()
        .ok_or_else(|| invalid("missing settings root"))?
        .join("settings.toml");
    let _lock = storage::lock(&path)?;
    let before = storage::read(&path, LIMIT)?;
    let mut doc: toml::Table = toml::from_str(before.as_deref().unwrap_or_default())
        .map_err(|_| invalid("invalid settings"))?;
    let mut table = &mut doc;
    for key in ["agents", "repo"] {
        table = table
            .entry(key)
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .ok_or_else(|| invalid("invalid settings table"))?;
    }
    if table.contains_key("project_members") {
        return Settings(doc).members();
    }
    table.insert(
        "project_members".into(),
        toml::Value::try_from(group).map_err(|_| invalid("invalid group"))?,
    );
    let result = Settings(doc.clone()).members()?;
    storage::atomic(
        &path,
        &toml::to_string(&doc).map_err(|_| invalid("invalid settings"))?,
        true,
        before.as_deref(),
        LIMIT,
    )?;
    storage::atomic(&file, &data.to_string(), true, Some(&old), LIMIT)?;
    Ok(result)
}
