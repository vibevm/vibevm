//! Path template expansion (`sanitize_hash`) and machine-local `approvals.toml` store.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{WtError, WtResult};

const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Template variables supplied to [`expand_worktree_path`].
///
/// ```
/// use vibe_wt::config::{TemplateVars, expand_worktree_path};
///
/// let vars = TemplateVars {
///     repo: "demo",
///     repo_path: "/ws/demo",
///     branch: "feat/login",
///     slot: Some(2),
/// };
/// let expanded = expand_worktree_path("../{repo}-{slot}-{branch_sanitized}", &vars);
/// assert!(expanded.starts_with("../demo-2-feat-login-"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct TemplateVars<'a> {
    /// Repository short name (`{repo}`).
    pub repo: &'a str,
    /// Repository root path string (`{repo_path}`).
    pub repo_path: &'a str,
    /// Raw git branch name (`{branch}`).
    pub branch: &'a str,
    /// Monotonic slot integer (`{slot}`).
    pub slot: Option<u32>,
}

/// Collision-safe, Windows-reserved-name-safe branch sanitizer (`sanitize_hash`).
///
/// Preserves clean ASCII branch names verbatim, while appending a deterministic
/// 6-hex SHA-256 suffix whenever sanitization alters characters, truncates long
/// names, or neutralizes a Windows reserved device name (`CON`, `NUL`, `COM1`, ...).
///
/// ```
/// use vibe_wt::config::sanitize_branch_name;
///
/// assert_eq!(sanitize_branch_name("main"), "main");
/// assert_ne!(sanitize_branch_name("feat/a-b"), sanitize_branch_name("feat-a/b"));
/// assert_ne!(sanitize_branch_name("CON").to_ascii_uppercase(), "CON");
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn sanitize_branch_name(branch: &str) -> String {
    let mut cleaned = String::with_capacity(branch.len());
    let mut altered = false;
    for ch in branch.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            cleaned.push(ch);
        } else {
            cleaned.push('-');
            altered = true;
        }
    }
    let trimmed = cleaned.trim_matches(['.', '-', ' ']);
    if trimmed.len() != cleaned.len() || trimmed.is_empty() {
        altered = true;
    }
    let mut base = if trimmed.is_empty() {
        "branch".to_owned()
    } else {
        trimmed.to_owned()
    };

    if is_windows_reserved_name(&base) {
        base = format!("b-{base}");
        altered = true;
    }
    if base.len() > 64 {
        base.truncate(64);
        altered = true;
    }
    if !altered {
        return base;
    }
    let digest = Sha256::digest(branch.as_bytes());
    let suffix = format!("{:02x}{:02x}{:02x}", digest[0], digest[1], digest[2]);
    format!("{base}-{suffix}")
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    WINDOWS_RESERVED_NAMES.iter().any(|r| *r == upper)
}

/// Expand `{repo}`, `{repo_path}`, `{branch}`, `{branch_sanitized}`, and `{slot}`
/// tokens inside `template`.
///
/// ```
/// use vibe_wt::config::{TemplateVars, expand_worktree_path};
///
/// let vars = TemplateVars {
///     repo: "app",
///     repo_path: "/src/app",
///     branch: "main",
///     slot: Some(0),
/// };
/// assert_eq!(expand_worktree_path("../{repo}.{branch_sanitized}", &vars), "../app.main");
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn expand_worktree_path(template: &str, vars: &TemplateVars<'_>) -> String {
    let sanitized = sanitize_branch_name(vars.branch);
    let slot_str = vars
        .slot
        .map(|s| s.to_string())
        .unwrap_or_else(|| "0".to_owned());
    template
        .replace("{repo_path}", vars.repo_path)
        .replace("{repo}", vars.repo)
        .replace("{branch_sanitized}", &sanitized)
        .replace("{branch}", vars.branch)
        .replace("{slot}", &slot_str)
}

/// Machine-local hook approval store persisted to `approvals.toml` separately
/// from portable user config. Refuses any wildcard (`*`) repository key.
///
/// ```
/// use vibe_wt::config::ApprovalsStore;
///
/// let mut store = ApprovalsStore::default();
/// assert!(store.approve("repo/*", "echo hi").is_err());
/// store.approve("/ws/demo/.git", "cargo check").unwrap();
/// assert!(store.is_approved("/ws/demo/.git", "cargo check"));
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ApprovalsStore {
    /// Exact repository key -> approved raw command templates.
    pub projects: BTreeMap<String, Vec<String>>,
}

impl ApprovalsStore {
    /// Load `approvals.toml` from `path`, returning an empty store when absent.
    ///
    /// ```
    /// use vibe_wt::config::ApprovalsStore;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let store = ApprovalsStore::load(&dir.path().join("approvals.toml")).unwrap();
    /// assert!(store.projects.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn load(path: &Path) -> WtResult<Self> {
        match fs::read_to_string(path) {
            Ok(raw) => toml::from_str(&raw).map_err(|err| WtError::ConfigParse {
                path: path.to_path_buf(),
                message: err.to_string(),
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(WtError::io(path, err)),
        }
    }

    /// Record approval of `command_template` under exact `repo_key`.
    /// Rejects any `repo_key` containing `*`.
    ///
    /// ```
    /// use vibe_wt::config::ApprovalsStore;
    ///
    /// let mut store = ApprovalsStore::default();
    /// store.approve("exact-repo-id", "npm ci").unwrap();
    /// assert!(store.is_approved("exact-repo-id", "npm ci"));
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn approve(&mut self, repo_key: &str, command_template: &str) -> WtResult<()> {
        validate_repo_approval_key(repo_key)?;
        let entries = self
            .projects
            .entry(approval_domain(repo_key, command_template))
            .or_default();
        if !entries.iter().any(|c| c == command_template) {
            entries.push(command_template.to_owned());
        }
        Ok(())
    }

    /// Return `true` when `command_template` is explicitly approved for exact `repo_key`.
    ///
    /// ```
    /// use vibe_wt::config::ApprovalsStore;
    ///
    /// let store = ApprovalsStore::default();
    /// assert!(!store.is_approved("/repo", "rm -rf /"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn is_approved(&self, repo_key: &str, command_template: &str) -> bool {
        if repo_key.contains('*') {
            return false;
        }
        self.projects
            .get(&approval_domain(repo_key, command_template))
            .is_some_and(|cmds| cmds.iter().any(|c| c == command_template))
    }

    /// Both dialects belong to this project, but execution approvals stay separate.
    pub(crate) fn project_domains(repo: &str) -> [String; 2] {
        [repo.to_owned(), jinja_domain(repo)]
    }

    /// Persist `approvals.toml` to `path`, refusing if any key contains `*`.
    ///
    /// ```
    /// use vibe_wt::config::ApprovalsStore;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let path = dir.path().join("approvals.toml");
    /// let mut store = ApprovalsStore::default();
    /// store.projects.insert("*".to_owned(), vec!["echo hi".to_owned()]);
    /// assert!(store.save(&path).is_err());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn save(&self, path: &Path) -> WtResult<()> {
        for key in self.projects.keys() {
            validate_repo_approval_key(key)?;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
        }
        let encoded = toml::to_string_pretty(self).map_err(|err| WtError::ConfigSerialize {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        fs::write(path, encoded).map_err(|err| WtError::io(path, err))
    }
}

fn validate_repo_approval_key(repo_key: &str) -> WtResult<()> {
    if repo_key.trim().is_empty() || repo_key.contains('*') {
        return Err(WtError::ApprovalWildcardRejected {
            repo_key: repo_key.to_owned(),
        });
    }
    Ok(())
}

// Separate map namespace: raw legacy approvals cannot alias a newly executable dialect.
fn approval_domain(repo: &str, raw: &str) -> String {
    if crate::template::is_jinja(raw) {
        jinja_domain(repo)
    } else {
        repo.into()
    }
}

fn jinja_domain(repo: &str) -> String {
    format!(
        "jinja-3.1/shell-v1/{}/{}\0{repo}",
        std::env::consts::OS,
        repo.len()
    )
}
