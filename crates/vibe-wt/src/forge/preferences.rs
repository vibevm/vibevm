#![deny(unsafe_code)]
//! Plans consume a trusted, resolved `agents.git` table, never checkout configuration.
use super::{
    CliTransport, ForgeError, ProcessCli,
    drafts::{Drafts, Error, Model, Prepared},
    workflow::{self, State},
};
use crate::git::worktree_add_args;
use std::{path::Path, time::Duration};

#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct GitPreferences {
    branch_prefix_strategy: String,
    #[serde(rename = "branch-prefix")]
    prefix: Option<String>,
    auto_rename_branch_from_work: bool,
    compare_against_upstream: bool,
    update_local_base_branch: bool,
    ai_actions_enabled: bool,
    ai_action_recipes: Drafts,
    pr_default_draft: bool,
    pr_default_open_after_create: bool,
    pr_default_use_template: bool,
    pr_auto_refresh: String,
    pr_bot_author_overrides: Vec<String>,
    source_control_view_mode: String,
    source_control_group_order: Vec<String>,
    github_cli_timeout: Option<u64>,
    worktree_create_timeout: Option<u64>,
    bypass_concurrency_queue: bool,
    skip_background_ref_pack: bool,
}

pub struct CreatePlan {
    pub argv: Vec<String>,
    timeout: Duration,
    queued: bool,
    pack: bool,
}
impl CreatePlan {
    /// Callers supply their ordinary queue, execution and maintenance schedulers.
    pub fn dispatch<T>(
        &self,
        enqueue: impl FnOnce(&[String], Duration) -> Result<T, ForgeError>,
        immediate: impl FnOnce(&[String], Duration) -> Result<T, ForgeError>,
        background: impl FnOnce(&[&str]),
    ) -> Result<T, ForgeError> {
        let result = if self.queued {
            enqueue(&self.argv, self.timeout)
        } else {
            immediate(&self.argv, self.timeout)
        }?;
        if self.pack {
            background(&["pack-refs", "--all"])
        }
        Ok(result)
    }
}

#[derive(Default)]
pub struct Composer {
    pub title: String,
    pub body: String,
    pub draft: bool,
    opened: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Destination {
    Review,
    Stay,
}
impl GitPreferences {
    /// Editable suggestion; explicit user input always wins.
    pub fn branch_prefix(&self, username: &str, windows: bool) -> Result<String, ForgeError> {
        let raw = match self.branch_prefix_strategy.as_str() {
            "none" => "",
            "custom-prefix" => self.prefix.as_deref().ok_or(ForgeError::Invalid)?,
            "" => self.prefix.as_deref().unwrap_or(username),
            "git-username" => username,
            _ => return Err(ForgeError::Invalid),
        };
        let prefix = raw
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join("-"))
            .collect::<Vec<_>>()
            .join("/");
        if !prefix.is_empty()
            && (crate::git::validate_branch_name(&prefix).is_err()
                || prefix.split('/').any(|s| {
                    s.starts_with('.') || s.ends_with(".lock") || windows && s.ends_with('.')
                })
                || prefix
                    .chars()
                    .any(|c| c.is_ascii_control() || " ~^:?*[\\".contains(c)))
        {
            return Err(ForgeError::Invalid);
        }
        Ok(prefix)
    }
    pub fn create(
        &self,
        path: &Path,
        username: &str,
        feature: &str,
        base: &str,
        windows: bool,
    ) -> Result<CreatePlan, ForgeError> {
        let prefix = self.branch_prefix(username, windows)?;
        let branch = if prefix.is_empty() {
            feature.into()
        } else {
            format!("{prefix}/{feature}")
        };
        if branch.split('/').any(|s| {
            s.is_empty()
                || s.starts_with('.')
                || s.ends_with(".lock")
                || windows && s.ends_with('.')
        }) || branch.ends_with('.')
            || branch
                .chars()
                .any(|c| c.is_ascii_control() || " ~^:?*[\\".contains(c))
        {
            return Err(ForgeError::Invalid);
        }
        Ok(CreatePlan {
            argv: worktree_add_args(path, &branch, Some(base), true)
                .map_err(|_| ForgeError::Invalid)?,
            timeout: Duration::from_millis(
                self.worktree_create_timeout
                    .unwrap_or(180000)
                    .clamp(180000, 1800000),
            ),
            queued: !self.bypass_concurrency_queue,
            pack: !self.skip_background_ref_pack,
        })
    }
    pub fn diff<'a>(&self, base: &'a str, upstream: Option<&'a str>) -> [&'a str; 4] {
        let target = upstream
            .filter(|s| self.compare_against_upstream && !s.is_empty() && !s.starts_with('-'))
            .unwrap_or(base);
        ["diff", target, "HEAD", "--"]
    }
    /// Only propose a compare-and-swap after a verified ancestry and checkout check.
    pub fn base_update(
        &self,
        branch: &str,
        old: &str,
        new: &str,
        ancestor: bool,
        checked_out: bool,
    ) -> Option<Vec<String>> {
        let oid = |s: &str| {
            matches!(s.len(), 40 | 64)
                && s.bytes().all(|c| c.is_ascii_hexdigit())
                && s.bytes().any(|c| c != b'0')
        };
        (self.update_local_base_branch
            && ancestor
            && !checked_out
            && old != new
            && oid(old)
            && oid(new)
            && old.len() == new.len()
            && crate::git::validate_branch_name(branch).is_ok())
        .then(|| {
            vec![
                "update-ref".into(),
                format!("refs/heads/{branch}"),
                new.into(),
                old.into(),
            ]
        })
    }
    pub fn prepare(
        &self,
        kind: &str,
        targets: &[&str],
        models: &[Model<'_>],
        age: u64,
        vars: &[(&str, &str)],
    ) -> Result<Option<Prepared>, Error> {
        if !self.ai_actions_enabled || kind == "branch" && !self.auto_rename_branch_from_work {
            return Ok(None);
        }
        self.ai_action_recipes
            .prepare(targets, models, age, kind, vars)
            .map(Some)
    }
    pub fn open(
        &self,
        form: &mut Composer,
        supports_draft: bool,
        template: Option<(&Path, &str)>,
        generate: impl FnOnce() -> Option<(String, String)>,
    ) {
        if form.opened {
            return;
        }
        form.opened = true;
        form.draft = supports_draft && self.pr_default_draft;
        if self.ai_actions_enabled
            && form.title.is_empty()
            && form.body.is_empty()
            && let Some((title, body)) = generate()
        {
            form.title = title;
            form.body = body;
        }
        if self.pr_default_use_template
            && form.body.is_empty()
            && let Some((root, path)) = template
            && let Ok(text) = workflow::template(root, path)
        {
            form.body = text;
        }
    }
    pub fn after_submit(&self, success: bool) -> Destination {
        if success && self.pr_default_open_after_create {
            Destination::Review
        } else {
            Destination::Stay
        }
    }
    pub fn reviewers<'a>(&self, authors: &[(&'a str, bool)]) -> Vec<&'a str> {
        authors
            .iter()
            .filter_map(|&(name, bot)| {
                (!bot
                    && !self
                        .pr_bot_author_overrides
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(name)))
                .then_some(name)
            })
            .collect()
    }
    pub fn next_poll(
        &self,
        state: State,
        selected: bool,
        watched: bool,
        settled: bool,
    ) -> Option<Duration> {
        if self.pr_auto_refresh == "off" && !watched || state == State::Merged && settled {
            return None;
        }
        let factor = if matches!(self.pr_auto_refresh.as_str(), "off" | "minimal") {
            10
        } else {
            1
        };
        let seconds = match state {
            State::Closed => 900,
            State::Absent if !selected => 900,
            State::Merged => 60,
            _ if selected => 60,
            _ => 120,
        };
        Some(Duration::from_secs(seconds * factor))
    }
    pub fn changes(&self, changes: &[&str], staged: &[&str]) -> Vec<String> {
        let mut groups = [("changes", changes), ("staged", staged)];
        if matches!(
            self.source_control_group_order.first().map(String::as_str),
            Some("staged" | "staged-first")
        ) {
            groups.reverse()
        }
        let mut rows = vec![];
        for (group, files) in groups {
            if files.is_empty() {
                continue;
            }
            rows.push(group.to_owned());
            if self.source_control_view_mode != "tree" {
                rows.extend(files.iter().map(|p| p.to_string()));
                continue;
            }
            let mut sorted = files.to_vec();
            sorted.sort_by_key(|s| s.split('/').collect::<Vec<_>>());
            let mut last = vec![];
            for path in sorted {
                let mut parts = path.split('/').collect::<Vec<_>>();
                let name = parts.pop().unwrap_or_default();
                let shared = parts.iter().zip(&last).take_while(|(a, b)| a == b).count();
                for (depth, dir) in parts.iter().enumerate().skip(shared) {
                    rows.push(format!("{}{dir}/", "  ".repeat(depth)))
                }
                rows.push(format!("{}{name}", "  ".repeat(parts.len())));
                last = parts;
            }
        }
        rows
    }
    pub fn dispatch_cli<T>(
        &self,
        program: &str,
        args: &[String],
        run: impl FnOnce(&str, &[String], Duration) -> T,
    ) -> T {
        let ms = if program == "gh" {
            self.github_cli_timeout.unwrap_or(30000).clamp(1, 86400)
        } else {
            30000
        };
        run(program, args, Duration::from_millis(ms))
    }
}
impl CliTransport for GitPreferences {
    fn run(&self, program: &str, args: &[String]) -> Result<Vec<u8>, ForgeError> {
        self.dispatch_cli(program, args, ProcessCli::run_bounded)
    }
}
