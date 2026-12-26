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
    yaml_worktree_defaults: BTreeMap<String, toml::Value>,
    yaml_commands: BTreeMap<String, String>,
    yaml_issue_command: String,
    yaml_default_tabs: Vec<String>,
    yaml_scripts: Option<Lifecycle>,
    hook_local_scripts: Option<Lifecycle>,
    hook_command_source_policy: Option<String>,
    hook_setup_run_policy: Option<String>,
    hook_trust_approvals: BTreeMap<String, bool>,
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
                            "initial_base_ref"
                                | "display_name_and_shortcode"
                                | "hide_from_sidebar"
                                | "icon_and_color"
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
            .get("base")
            .and_then(toml::Value::as_str)
            .filter(|s| !s.trim().is_empty())
    }
    // Local policy may veto the selected scripts, but never substitutes for host consent.
    pub fn check(&self, setup: bool, scripts: &[String]) -> WtResult<()> {
        if setup && !scripts.is_empty() && self.hook_setup_run_policy.as_deref() == Some("ask") {
            return Err(invalid("setup requires explicit run policy"));
        }
        if !self.hook_trust_approvals.is_empty()
            && scripts
                .iter()
                .any(|s| self.hook_trust_approvals.get(&digest(s.as_bytes())) == Some(&false))
        {
            return Err(invalid("repository script approval revoked"));
        }
        Ok(())
    }
    pub fn apply(&mut self, workspace: Option<Workspace>) -> WtResult<Option<Workspace>> {
        if workspace.is_none()
            && self.yaml_scripts.is_none()
            && self.hook_local_scripts.is_none()
            && self.yaml_commands.is_empty()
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
        let issue = (!self.yaml_issue_command.is_empty()).then_some((
            "issue".to_owned(),
            std::mem::take(&mut self.yaml_issue_command),
        ));
        for (id, script) in std::mem::take(&mut self.yaml_commands)
            .into_iter()
            .chain(issue)
        {
            w.companions.retain(|c| c.id != id);
            w.companions.push(Companion {
                label: id.clone(),
                id,
                script,
            });
        }
        if !self.yaml_default_tabs.is_empty() {
            w.default_tabs = std::mem::take(&mut self.yaml_default_tabs)
                .into_iter()
                .map(|title| {
                    let companion = w.companions.iter().any(|c| c.id == title);
                    Tab {
                        kind: if companion { "companion" } else { "terminal" }.into(),
                        companion_id: companion.then(|| title.clone()),
                        title,
                    }
                })
                .collect();
        }
        w.validate()?;
        Ok(Some(w))
    }
}
