#![deny(unsafe_code)]
use super::*;

#[derive(Default)]
pub(super) struct Facts {
    pub origin: Option<String>,
    pub pr: Option<String>,
    pub model: Option<String>,
    pub other_device: bool,
}
#[derive(Default)]
pub(super) struct ViewSettings {
    values: toml::Table,
    default_branch: Option<String>,
}
impl ViewSettings {
    pub(super) fn flag(&self, key: &str) -> bool {
        self.values
            .get(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }
    fn text(&self, key: &str) -> &str {
        self.values
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
    }
    fn card(&self, key: &str) -> bool {
        self.values
            .get("card_properties")
            .and_then(|v| v.as_array())
            .is_some_and(|items| items.iter().any(|item| item.as_str() == Some(key)))
    }
}
impl Sidebar {
    #[cfg(test)]
    pub(super) fn configure(&mut self, values: &toml::Table) {
        self.configure_with_fallback(values, None);
    }
    pub(super) fn configure_with_fallback(
        &mut self,
        values: &toml::Table,
        fallback: Option<Vec<u8>>,
    ) {
        let Some(t) = values.get("workspaces").and_then(|v| v.as_table()) else {
            self.template.load(fallback);
            return;
        };
        self.view.values = t.clone();
        self.sort = match self.view.text("sort_by") {
            "name" => Sort::Name,
            "created" => Sort::Created,
            "manual" => Sort::Manual,
            "smart" => Sort::Smart,
            "project" => Sort::Project,
            "recent" | "" => Sort::Recent,
            _ => Sort::Recent,
        };
        self.group = match self.view.text("group_by") {
            "project" => Group::Project,
            "pr-status" => Group::PrStatus,
            "status" => Group::Status,
            "attention" => Group::Attention,
            "host" => Group::Host,
            _ => Group::None,
        };
        self.hide_sleeping = self.view.flag("hide_sleeping");
        let raw = t.get("card_template").and_then(|value| match value {
            toml::Value::Table(map) if !map.is_empty() => serde_json::to_vec(map).ok(),
            toml::Value::String(raw) if !raw.is_empty() => Some(raw.as_bytes().to_vec()),
            _ => None,
        });
        self.template.load(raw.or(fallback));
    }
    pub(in crate::commands::workspace_tui::worktrees) fn fast_remove(
        &self,
        m: &WorktreeModel,
        i: Option<usize>,
    ) -> bool {
        self.view.flag("skip_delete_confirm")
            && m.warning.is_none()
            && i.and_then(|i| m.nodes.get(i)).is_some_and(|n| {
                !n.primary
                    && self.visible(n)
                    && (!self.hide_sleeping || !self.sleeping.contains(&n.key.path))
                    && n.children.is_empty()
                    && !n.detached
                    && self.classify(n) == Picker::Selectable
            })
    }
    pub(super) fn visible(&self, n: &inventory::Node) -> bool {
        let v = &self.view;
        let f = self.facts.get(&n.key.path);
        if v.flag("hide_detached_head") && n.detached
            || v.flag("hide_other_devices") && f.is_some_and(|r| r.other_device)
            || v.flag("hide_default_branch")
                && self
                    .view
                    .default_branch
                    .as_ref()
                    .is_some_and(|b| n.branch.as_ref() == Some(b))
        {
            return false;
        }
        match f.and_then(|r| r.origin.as_deref()) {
            Some("automation") => !v.flag("hide_automation_generated"),
            Some("bot") => !v.flag("hide_bot_created"),
            Some("cli") => !v.flag("hide_cli_created"),
            _ => true,
        }
    }
    pub(super) fn default_branch(&mut self, branch: Option<String>) {
        self.view.default_branch = branch;
    }
    pub(super) fn decorate(&self, n: &inventory::Node, mut title: String) -> String {
        let v = &self.view;
        if v.card("branch")
            && let Some(branch) = &n.branch
            && !title.ends_with(branch)
        {
            title += &format!(" · {branch}")
        }
        if v.card("inline-agents")
            && let Some(agent) = self.marks.get(&n.key.path)
        {
            if v.text("inline_agent_detail") == "full" {
                title += &format!(" · {}", agent.mark);
            }
            if v.flag("show_agent_models")
                && let Some(model) = self.facts.get(&n.key.path).and_then(|f| f.model.as_deref())
            {
                title += &format!(" · {model}");
            }
        }
        title
    }
}

impl Sidebar {
    /// Supplemental display only: comparison preferences must never alter removal evidence.
    pub(in crate::commands::workspace_tui::worktrees) fn enrich_snapshot(
        &self,
        report: &mut vibe_wt::PlaceQuickPreview,
        l: UiLang,
    ) {
        let details = self.supplemental_details(report, l);
        if details.is_empty() {
            return;
        }
        let summary = report.diffstat_summary.get_or_insert_with(String::new);
        for item in details {
            if !summary.is_empty() {
                summary.push('\n')
            }
            summary.push_str(&repos::safe_text(&item));
        }
    }
    fn supplemental_details(&self, p: &vibe_wt::PlaceQuickPreview, l: UiLang) -> Vec<String> {
        let mut lines = vec![];
        let path = &p.worktree_path;
        let Ok(repo) = vibe_wt::RepoContext::discover(path) else {
            return lines;
        };
        if let Some(base) = p.target_branch.as_deref()
            && let Ok(upstream) =
                repo.git_checked(path, &["rev-parse", "--abbrev-ref", "@{upstream}"])
        {
            let target = self.git.diff(base, Some(upstream.trim()))[1];
            if target != base
                && let Ok(stat) = repo.git_checked(
                    path,
                    &["diff", "--no-ext-diff", "--shortstat", target, "HEAD", "--"],
                )
            {
                lines.push(format!(
                    "{} {target}: {}",
                    l.tr("Changes vs", "Изменения относительно"),
                    stat.trim()
                ));
            }
        }
        if p.dirty_count > 0
            && let Ok(out) = repo.git(path, &["status", "--porcelain=v1", "-z", "--no-renames"])
            && out.success
        {
            let raw = String::from_utf8_lossy(&out.stdout);
            let mut changes = vec![];
            let mut staged = vec![];
            for row in raw.split('\0').take(100) {
                let Some(name) = row.get(3..) else { continue };
                let xy = row.as_bytes();
                if xy[1] != b' ' {
                    changes.push(name)
                }
                if !matches!(xy[0], b' ' | b'?') {
                    staged.push(name)
                }
            }
            lines.extend(self.git.changes(&changes, &staged).into_iter().take(12));
        }
        if self.cleanup
            && let Some(policy) = &self.cleanup_policy
            && let Some(target) = p.target_branch.as_deref()
            && let Ok(rows) = repo.list_worktrees()
            && let Some(wt) = rows.iter().find(|r| &r.path == path)
        {
            use vibe_wt::lifetime::cleanup::{Candidate, Member, evaluate_cleanup_plan};
            let mut member = Member {
                repo: repo.git_common_dir.display().to_string(),
                ..Default::default()
            };
            if member.inspect(&repo, wt, target).is_ok() {
                member.unchanged = p.ahead_of_target == 0 && p.dirty_count == 0;
                let origin = self.facts.get(path).and_then(|f| f.origin.as_deref());
                let candidate = Candidate {
                    id: format!("local:{}", path.display()),
                    members: vec![member],
                    created_ms: self.created.get(path).copied().unwrap_or(self.now),
                    active_ms: self.marks.get(path).map_or(0, |a| a.started),
                    automation: origin == Some("automation"),
                    bot: origin == Some("bot"),
                    worker: origin == Some("worker"),
                    ..Default::default()
                };
                if let Some(row) =
                    evaluate_cleanup_plan(&[candidate], policy, self.now, true).first()
                {
                    lines.push(format!(
                        "{}: {:?}",
                        l.tr("Host policy preview", "Предпросмотр правил хоста"),
                        row.decision
                    ));
                }
            }
        }
        lines
    }
}

impl Sidebar {
    pub(super) fn pr(&self, n: &inventory::Node) -> &str {
        self.facts
            .get(&n.key.path)
            .and_then(|f| f.pr.as_deref())
            .unwrap_or("—")
    }
    pub(super) fn load_facts(&mut self, model: &WorktreeModel, common: &std::path::Path) {
        let family = vibe_wt::family::FamilyStore::new(common).read().ok();
        self.facts = model
            .nodes
            .iter()
            .map(|n| {
                let pr = n
                    .branch
                    .as_deref()
                    .and_then(|b| {
                        family
                            .as_ref()?
                            .branches
                            .get(&format!("refs/heads/{b}"))?
                            .remote_cache
                            .as_ref()?
                            .pull_request
                            .as_ref()
                    })
                    .filter(|p| {
                        p.last_error.is_none() && n.head.as_deref() == Some(p.head_oid.as_str())
                    })
                    .map(|p| p.state.clone());
                (
                    n.key.path.clone(),
                    Facts {
                        pr,
                        ..Default::default()
                    },
                )
            })
            .collect();
    }
    pub(super) fn refresh_facts(
        &mut self,
        model: &WorktreeModel,
        rows: &[vibe_agents::AgentStatusRecord],
    ) {
        for f in self.facts.values_mut() {
            f.model = None;
            f.origin = None;
            f.other_device = false;
        }
        for r in rows {
            if r.quarantine.is_some() {
                continue;
            }
            let path = std::path::Path::new(&r.owner.workspace.worktree_id);
            if !model.nodes.iter().any(|n| n.key.path == path) {
                continue;
            }
            let f = self.facts.entry(path.into()).or_default();
            if r.owner.workspace.host.0 != "local" {
                f.other_device = true;
                continue;
            }
            let d = &r.lead.details;
            if !r.ended
                && let Some(model) = &d.model
            {
                f.model = Some(model.chars().filter(|c| !c.is_control()).take(80).collect());
            }
            for id in [
                d.agent_type.as_deref().unwrap_or_default(),
                &r.owner.id.0,
                &r.owner.launch_token,
            ] {
                let kind = id
                    .split(|c| matches!(c, ':' | '-' | '_' | '/'))
                    .next()
                    .unwrap_or_default();
                match kind {
                    "automation" | "bot" | "cli" | "worker" => f.origin = Some(kind.into()),
                    "placement" => f.origin = Some("worker".into()),
                    _ => continue,
                }
                break;
            }
        }
    }
}
