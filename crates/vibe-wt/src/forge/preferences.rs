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
    #[serde(
        rename = "branch_prefix",
        alias = "custom_prefix",
        alias = "branch-prefix"
    )]
    prefix: Option<String>,
    auto_rename_branch_from_work: bool,
    compare_against_upstream: bool,
    update_local_base_branch: bool,
    ai_actions_enabled: bool,
    ai_action_recipes: Drafts,
    pr_default_draft: bool,
    pr_default_open_after_create: bool,
    pr_default_use_template: bool,
    pr_auto_refresh: Cadence,
    pr_bot_author_overrides: Vec<String>,
    source_control_view_mode: String,
    #[serde(alias = "group_order")]
    source_control_group_order: GroupOrder,
    github_cli_timeout: Option<u64>,
    worktree_create_timeout: Option<u64>,
    bypass_concurrency_queue: bool,
    skip_background_ref_pack: bool,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Cadence {
    Mode(String),
    Seconds(u64),
    Enabled(bool),
}
impl Default for Cadence {
    fn default() -> Self {
        Self::Mode("normal".into())
    }
}
impl Cadence {
    fn interval(&self) -> Option<u64> {
        match self {
            Self::Mode(m) if matches!(m.as_str(), "off" | "disabled") => Some(0),
            Self::Mode(m) => m.parse().ok(),
            Self::Seconds(n) => Some(*n),
            Self::Enabled(false) => Some(0),
            Self::Enabled(true) => None,
        }
    }
}
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum GroupOrder {
    Scalar(String),
    Legacy(Vec<String>),
}
impl Default for GroupOrder {
    fn default() -> Self {
        Self::Scalar("changes-first".into())
    }
}
impl GroupOrder {
    fn first(&self) -> Option<&String> {
        match self {
            Self::Scalar(v) => Some(v),
            Self::Legacy(v) => v.first(),
        }
    }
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
        self.dispatch_checked(enqueue, immediate, background)
    }
    pub(crate) fn dispatch_checked<T, E>(
        &self,
        enqueue: impl FnOnce(&[String], Duration) -> Result<T, E>,
        immediate: impl FnOnce(&[String], Duration) -> Result<T, E>,
        background: impl FnOnce(&[&str]),
    ) -> Result<T, E> {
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
    pub fn normalize_poll(cadence: &mut toml::Value) -> Option<u64> {
        let seconds = cadence
            .as_integer()
            .and_then(|n| u64::try_from(n).ok())
            .or_else(|| cadence.as_str()?.parse::<u64>().ok())
            .or_else(|| {
                (cadence.as_bool() == Some(false) || cadence.as_str() == Some("disabled"))
                    .then_some(0)
            });
        if let Some(n) = seconds {
            *cadence = if n == 0 { "off" } else { "normal" }.into();
        }
        seconds
    }
    pub(crate) fn for_checkout(
        env: &crate::WtEnv,
        root: &std::path::Path,
    ) -> crate::WtResult<Self> {
        let mut prefs = Self::host(env)?;
        // Only this shared key can overlay host Git preferences.
        for file in ["settings.local.toml", "settings.toml"] {
            let path = root.join(".vibe").join(file);
            let Some(raw) = crate::recipe::storage::read(&path, 4 * 1024 * 1024)? else {
                continue;
            };
            let doc: toml::Table = toml::from_str(&raw)
                .map_err(|_| crate::recipe::invalid("invalid checkout settings"))?;
            if let Some(value) = doc
                .get("agents")
                .and_then(|a| a.get("git")?.get("pr_bot_author_overrides"))
            {
                prefs.pr_bot_author_overrides = value
                    .clone()
                    .try_into()
                    .map_err(|_| crate::recipe::invalid("invalid bot author list"))?;
                break;
            }
        }
        Ok(prefs)
    }
    /// Resolve machine-owned Git execution preferences without checkout overrides.
    pub fn host(env: &crate::WtEnv) -> crate::WtResult<Self> {
        let settings = crate::repo_settings::Settings::load(env)?;
        let mut table = toml::Table::new();
        for k in [
            "github_cli_timeout",
            "worktree_create_timeout",
            "bypass_concurrency_queue",
            "skip_background_ref_pack",
            "pr_bot_author_overrides",
            "pr_auto_refresh",
        ] {
            if let Some(value) = settings.get("git", k) {
                table.insert(k.into(), value.clone());
            }
        }
        let mut prefs: Self = table
            .try_into()
            .map_err(|_| crate::recipe::invalid("invalid host git settings"))?;
        for key in [
            "VIBE_WORKTREE_CREATE_TIMEOUT_MS",
            "VIBE_WORKTREE_CREATE_TIMEOUT",
        ] {
            if let Ok(value) = std::env::var(key) {
                prefs.worktree_create_timeout = Some(
                    value
                        .parse()
                        .map_err(|_| crate::recipe::invalid("invalid worktree timeout"))?,
                );
                break;
            }
        }
        prefs.bypass_concurrency_queue |=
            std::env::var("VIBE_BYPASS_CONCURRENCY_QUEUE").as_deref() == Ok("1");
        prefs.skip_background_ref_pack |=
            std::env::var("VIBE_SKIP_BACKGROUND_REF_PACK").as_deref() == Ok("1");
        Ok(prefs)
    }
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
        if self.branch_prefix_strategy == "custom-prefix" && prefix.is_empty() {
            return Err(ForgeError::Invalid);
        }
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
    // Offline preview has no fresh runnable-model catalog. Only a pinned model
    // can be previewed; never invoke a provider or use prompt text as PR copy.
    pub(super) fn preview_recipe(
        &self,
        repo: &crate::RepoContext,
        root: &Path,
        branch: &str,
        base: &str,
        review: bool,
    ) -> Result<Option<Prepared>, Error> {
        if !self.ai_actions_enabled {
            return Ok(None);
        }
        let kind = if review { "pr" } else { "commit" };
        let prompt = self
            .ai_action_recipes
            .prompts
            .get(kind)
            .ok_or(Error::EmptyPrompt)?;
        let diff = if prompt.contains("patch") || prompt.contains("diff") {
            super::drafts::preview_patch(repo, root, base, review)
        } else {
            String::new()
        };
        self.prepare(
            kind,
            &[&self.ai_action_recipes.target],
            &[],
            u64::MAX,
            &[
                ("branch", branch),
                ("base", base),
                ("patch", &diff),
                ("diff", &diff),
            ],
        )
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
        let overrides = self
            .pr_bot_author_overrides
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && s.chars().count() <= 255)
            .take(500)
            .map(str::to_ascii_lowercase)
            .collect::<std::collections::HashSet<_>>();
        authors
            .iter()
            .filter_map(|&(login, bot)| {
                let name = login.trim();
                if bot || name.is_empty() || name.chars().count() > 255 {
                    return None;
                }
                let key = name.to_ascii_lowercase();
                (!key.ends_with("[bot]")
                    && !matches!(
                        key.as_str(),
                        "coderabbitai"
                            | "coderabbit"
                            | "copilot-pull-request-reviewer"
                            | "github-copilot"
                            | "cursor[bot]"
                            | "greptile-apps"
                            | "dependabot"
                            | "renovate"
                            | "github-actions"
                            | "sourcery-ai"
                            | "codecov"
                            | "reviewdog"
                    )
                    && !overrides.contains(&key))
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
        let interval = self.pr_auto_refresh.interval();
        if interval == Some(0) && !watched || state == State::Merged && settled {
            return None;
        }
        if let Some(n @ 1..) = interval {
            return Some(Duration::from_secs(n.clamp(15, 86400)));
        }
        let factor = if interval == Some(0)
            || matches!(&self.pr_auto_refresh,Cadence::Mode(m) if m=="minimal")
        {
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
    pub fn source_control_tree(&self) -> bool {
        self.source_control_view_mode == "tree"
    }
    pub fn staged_first(&self) -> bool {
        matches!(
            self.source_control_group_order.first().map(String::as_str),
            Some("staged" | "staged-first")
        )
    }
    pub fn changes(&self, changes: &[&str], staged: &[&str]) -> Vec<String> {
        let mut groups = [("changes", changes), ("staged", staged)];
        if self.staged_first() {
            groups.reverse()
        }
        let mut rows = vec![];
        for (group, files) in groups {
            if files.is_empty() {
                continue;
            }
            rows.push(group.to_owned());
            if !self.source_control_tree() {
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
        run(
            program,
            args,
            super::cli::cli_deadline(program, self.github_cli_timeout),
        )
    }
}
impl CliTransport for GitPreferences {
    fn run(&self, program: &str, args: &[String]) -> Result<Vec<u8>, ForgeError> {
        self.dispatch_cli(program, args, ProcessCli::run_bounded)
    }
}

#[test]
fn forge_refresh_modes_and_bounds() {
    for (raw, expected) in [
        ("'normal'", Some(60)),
        ("'minimal'", Some(600)),
        ("'off'", None),
        ("0", None),
        ("false", None),
        ("1", Some(15)),
        ("45", Some(45)),
        ("999999", Some(86400)),
    ] {
        let prefs: GitPreferences = toml::from_str(&format!("pr_auto_refresh={raw}")).unwrap();
        assert_eq!(
            prefs
                .next_poll(State::Ready, true, false, false)
                .map(|d| d.as_secs()),
            expected
        );
        if expected.is_none() {
            assert_eq!(
                prefs.next_poll(State::Ready, true, true, false),
                Some(Duration::from_secs(600))
            );
        }
        assert_eq!(prefs.next_poll(State::Merged, true, true, true), None);
    }
}
