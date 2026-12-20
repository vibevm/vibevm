#![deny(unsafe_code)]
//! 4-tier configuration loading, path template expansion, and hook approvals store.
//!
//! Precedence from highest to lowest:
//! `CLI > per-worktree .vwt.local.toml > per-project .vwt.toml > per-user ~/.config/vwt/config.toml`.
//! Bare repositories without a checked-out default worktree fall back to reading
//! `<default-branch>:.vwt.toml` via `git show`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

mod approvals;
pub mod git_settings;
pub use git_settings::*;
mod user_prefs;
pub use user_prefs::{HistoryPrefs, SyncSourceMtime, UserPrefs, load_user_prefs};

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vibe_reflink::LinkMode;

use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::RepoContext;
use crate::slots::DEFAULT_PORT_STRIDE;

pub use approvals::{ApprovalsStore, TemplateVars, expand_worktree_path, sanitize_branch_name};

/// Default worktree path template for standard repositories.
pub const DEFAULT_TEMPLATE_STANDARD: &str = "../{repo}.{branch_sanitized}";

/// Default worktree path template for hidden bare repositories (`.bare` / `.git`).
pub const DEFAULT_TEMPLATE_HIDDEN_BARE: &str = "../{branch_sanitized}";

/// Per-path hydration rule declared via `[[hydrate]]` in `.vwt.toml`.
///
/// ```
/// use vibe_reflink::LinkMode;
/// use vibe_wt::config::HydrateRule;
///
/// let rule = HydrateRule {
///     path: "target".to_owned(),
///     mode: LinkMode::Reflink,
/// };
/// assert_eq!(rule.mode, LinkMode::Reflink);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HydrateRule {
    /// Relative path or glob pattern inside the worktree.
    pub path: String,
    /// Linking mode applied to matching entries.
    #[serde(default)]
    pub mode: LinkMode,
}

/// Lifecycle hook command templates declared in configuration.
///
/// ```
/// use vibe_wt::config::HooksConfig;
///
/// let hooks = HooksConfig::default();
/// assert!(hooks.post_init.is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HooksConfig {
    /// Commands executed before switching worktrees.
    pub pre_switch: Vec<String>,
    /// Commands executed after switching worktrees.
    pub post_switch: Vec<String>,
    /// Commands executed before initializing/hydrating a worktree.
    pub pre_init: Vec<String>,
    /// Commands executed after initializing/hydrating a worktree.
    pub post_init: Vec<String>,
    /// Commands executed before merging a worktree branch.
    pub pre_merge: Vec<String>,
    /// Commands executed after merging a worktree branch.
    pub post_merge: Vec<String>,
    /// Commands executed before removing a worktree.
    pub pre_remove: Vec<String>,
    /// Commands executed after removing a worktree.
    pub post_remove: Vec<String>,
}

/// Named lifecycle commands, before template expansion.
/// ```
/// let _: Option<vibe_wt::config::ResourceSpec> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ResourceSpec {
    pub name: String,
    pub up: String,
    pub down: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}
impl ResourceSpec {
    /// Exact approval keys, including significant surrounding whitespace.
    /// ```
    /// use vibe_wt::config::ResourceSpec;
    /// let r=ResourceSpec{name:"db".into(),up:" up ".into(),down:"stop".into(),check:None};
    /// assert_eq!(r.approval_commands(), [" up ","stop"]);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn approval_commands(&self) -> Vec<&str> {
        [
            Some(self.up.as_str()),
            Some(self.down.as_str()),
            self.check.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .collect()
    }
}

/// Partial TOML configuration layer representing a single precedence tier.
///
/// ```
/// use vibe_wt::config::WtConfigLayer;
///
/// let layer: WtConfigLayer = toml::from_str("port_stride = 200\n").unwrap();
/// assert_eq!(layer.port_stride, Some(200));
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct WtConfigLayer {
    /// Worktree path template override.
    pub worktree_path_template: Option<String>,
    /// Default linking strategy for hydration.
    pub default_link_mode: Option<LinkMode>,
    /// Port offset stride per slot (default 100).
    pub port_stride: Option<u16>,
    /// Override donor timestamp synchronization.
    pub sync_source_mtime: Option<SyncSourceMtime>,
    /// Per-rule hydration strategy overrides.
    pub hydrate: Vec<HydrateRule>,
    /// Explicit or implicit cache flag for each declared rule.
    pub hydrate_cache_overrides: Vec<(String, bool)>,
    /// Lifecycle hook templates.
    pub hooks: HooksConfig,
    /// Resources in declaration order.
    pub resources: Vec<ResourceSpec>,
}

/// Highest-precedence CLI flag overrides.
///
/// ```
/// use vibe_reflink::LinkMode;
/// use vibe_wt::config::CliConfigOverrides;
///
/// let cli = CliConfigOverrides {
///     default_link_mode: Some(LinkMode::Symlink),
///     ..CliConfigOverrides::default()
/// };
/// assert_eq!(cli.default_link_mode, Some(LinkMode::Symlink));
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct CliConfigOverrides {
    /// Explicit worktree path template from CLI.
    pub worktree_path_template: Option<String>,
    /// Explicit default link mode from CLI.
    pub default_link_mode: Option<LinkMode>,
    /// Explicit port stride from CLI.
    pub port_stride: Option<u16>,
    /// Override donor timestamp synchronization.
    pub sync_source_mtime: Option<SyncSourceMtime>,
}

/// Effective merged configuration produced from the 4-tier cascade.
///
/// ```
/// use vibe_reflink::LinkMode;
/// use vibe_wt::config::{DEFAULT_TEMPLATE_HIDDEN_BARE, ResolvedConfig};
///
/// let cfg = ResolvedConfig::defaults_for(true);
/// assert_eq!(cfg.worktree_path_template, DEFAULT_TEMPLATE_HIDDEN_BARE);
/// assert_eq!(cfg.default_link_mode, LinkMode::Auto);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ResolvedConfig {
    /// Active worktree path template.
    pub worktree_path_template: String,
    /// Active default linking mode.
    pub default_link_mode: LinkMode,
    /// Active port stride per slot.
    pub port_stride: u16,
    /// Effective donor timestamp policy.
    pub sync_source_mtime: SyncSourceMtime,
    /// Paths explicitly designated as caches.
    pub hydrate_cache_paths: Vec<String>,
    /// Effective per-rule hydration overrides.
    pub hydrate: Vec<HydrateRule>,
    /// Effective lifecycle hook templates.
    pub hooks: HooksConfig,
    /// Resources in declaration order.
    pub resources: Vec<ResourceSpec>,
}

impl ResolvedConfig {
    /// Construct baseline defaults tailored to standard vs hidden `.bare/` repos.
    ///
    /// ```
    /// use vibe_wt::config::{DEFAULT_TEMPLATE_STANDARD, ResolvedConfig};
    ///
    /// let cfg = ResolvedConfig::defaults_for(false);
    /// assert_eq!(cfg.worktree_path_template, DEFAULT_TEMPLATE_STANDARD);
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn defaults_for(is_hidden_bare: bool) -> Self {
        Self {
            worktree_path_template: if is_hidden_bare {
                DEFAULT_TEMPLATE_HIDDEN_BARE.to_owned()
            } else {
                DEFAULT_TEMPLATE_STANDARD.to_owned()
            },
            default_link_mode: LinkMode::Auto,
            port_stride: DEFAULT_PORT_STRIDE,
            hydrate: Vec::new(),
            hydrate_cache_paths: Vec::new(),
            sync_source_mtime: SyncSourceMtime::Auto,
            hooks: HooksConfig::default(),
            resources: Vec::new(),
        }
    }

    /// Resolve configuration across all 4 tiers with bare-repo `git show` fallback.
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::config::{CliConfigOverrides, ResolvedConfig};
    /// use vibe_wt::env::WtEnv;
    /// use vibe_wt::git::RepoContext;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
    /// let repo = RepoContext::discover(dir.path()).unwrap();
    /// let cfg = ResolvedConfig::load(&repo, Some(dir.path()), &WtEnv::empty(), &CliConfigOverrides::default()).unwrap();
    /// assert_eq!(cfg.port_stride, 100);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn load(
        repo: &RepoContext,
        worktree_dir: Option<&Path>,
        env: &WtEnv,
        cli: &CliConfigOverrides,
    ) -> WtResult<Self> {
        let mut resolved = Self::defaults_for(repo.is_hidden_bare);

        if let Some(user_path) = env.user_config_path()
            && let Some(layer) = read_optional_layer(&user_path)?
        {
            resolved.apply_layer(layer);
        }

        if let Some(project_layer) = load_project_layer(repo, worktree_dir, env.offline)? {
            resolved.apply_layer(project_layer);
        }

        let local_root = worktree_dir.or(repo.worktree_root.as_deref());
        if let Some(wt_dir) = local_root {
            let local_path = wt_dir.join(".vwt.local.toml");
            if let Some(layer) = read_optional_layer(&local_path)? {
                resolved.apply_layer(layer);
            }
        }

        Ok(resolved.overrides(cli))
    }
    fn overrides(mut self, cli: &CliConfigOverrides) -> Self {
        if let Some(tpl) = &cli.worktree_path_template {
            self.worktree_path_template = tpl.clone();
        }
        if let Some(mode) = cli.default_link_mode {
            self.default_link_mode = mode;
        }
        if let Some(stride) = cli.port_stride {
            self.port_stride = stride;
        }

        if let Some(policy) = cli.sync_source_mtime {
            self.sync_source_mtime = policy;
        }
        self
    }
    pub(crate) fn load_for_planned_destination(
        repo: &RepoContext,
        commit_oid: &str,
        dirty_parent_overlay: Option<&Path>,
        env: &WtEnv,
        cli: &CliConfigOverrides,
    ) -> WtResult<Self> {
        let inspect = |rel: &str| -> WtResult<Option<WtConfigLayer>> {
            if let Some(p) = dirty_parent_overlay
                && !crate::family::transfer::git(
                    p,
                    None,
                    &[
                        "status",
                        "--porcelain=v1",
                        "-z",
                        "--untracked-files=all",
                        "--",
                        rel,
                    ],
                )?
                .is_empty()
            {
                let path = p.join(rel);
                match fs::symlink_metadata(&path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(WtError::io(&path, e)),
                    Ok(m) if m.is_file() => {
                        let raw = fs::read_to_string(&path).map_err(|e| WtError::io(&path, e))?;
                        return parse_planned(&raw, path).map(Some);
                    }
                    _ => {
                        return Err(WtError::ConfigParse {
                            path,
                            message: "expected regular file".into(),
                        });
                    }
                }
            }
            read_checked_blob_at_commit(repo, commit_oid, rel)?
                .map(|s| parse_planned(&s, rel.into()))
                .transpose()
        };
        let mut cfg = Self::defaults_for(repo.is_hidden_bare);
        if let Some(path) = env.user_config_path()
            && let Some(l) = read_optional_layer(&path)?
        {
            cfg.apply_layer(l)
        }
        let project = match inspect(".vwt.toml")? {
            Some(l) => Some(l),
            None => load_project_layer(repo, None, env.offline)?,
        };
        for layer in [project, inspect(".vwt.local.toml")?].into_iter().flatten() {
            cfg.apply_layer(layer)
        }
        Ok(cfg.overrides(cli))
    }

    fn apply_layer(&mut self, layer: WtConfigLayer) {
        if let Some(tpl) = layer.worktree_path_template {
            self.worktree_path_template = tpl;
        }
        if let Some(mode) = layer.default_link_mode {
            self.default_link_mode = mode;
        }
        if let Some(stride) = layer.port_stride {
            self.port_stride = stride;
        }
        if let Some(policy) = layer.sync_source_mtime {
            self.sync_source_mtime = policy;
        }
        for rule in layer.hydrate {
            if let Some(existing) = self.hydrate.iter_mut().find(|r| r.path == rule.path) {
                existing.mode = rule.mode;
            } else {
                self.hydrate.push(rule);
            }
        }
        for (path, cache) in layer.hydrate_cache_overrides {
            if !cache {
                self.hydrate_cache_paths.retain(|p| p != &path);
            } else if !self.hydrate_cache_paths.contains(&path) {
                self.hydrate_cache_paths.push(path);
            }
        }
        merge_hooks(&mut self.hooks, layer.hooks);
        for resource in layer.resources {
            if let Some(old) = self.resources.iter_mut().find(|r| r.name == resource.name) {
                *old = resource;
            } else {
                self.resources.push(resource);
            }
        }
    }
}

fn merge_hooks(dst: &mut HooksConfig, src: HooksConfig) {
    if !src.pre_switch.is_empty() {
        dst.pre_switch = src.pre_switch;
    }
    if !src.post_switch.is_empty() {
        dst.post_switch = src.post_switch;
    }
    if !src.pre_init.is_empty() {
        dst.pre_init = src.pre_init;
    }
    if !src.post_init.is_empty() {
        dst.post_init = src.post_init;
    }
    if !src.pre_merge.is_empty() {
        dst.pre_merge = src.pre_merge;
    }
    if !src.post_merge.is_empty() {
        dst.post_merge = src.post_merge;
    }
    if !src.pre_remove.is_empty() {
        dst.pre_remove = src.pre_remove;
    }
    if !src.post_remove.is_empty() {
        dst.post_remove = src.post_remove;
    }
}

fn load_project_layer(
    repo: &RepoContext,
    worktree_dir: Option<&Path>,
    offline: bool,
) -> WtResult<Option<WtConfigLayer>> {
    if let Some(wt_dir) = worktree_dir
        && let Some(layer) = read_optional_layer(&wt_dir.join(".vwt.toml"))?
    {
        return Ok(Some(layer));
    }
    if let Some(layer) = read_optional_layer(&repo.repo_root.join(".vwt.toml"))? {
        return Ok(Some(layer));
    }
    if repo.is_bare {
        let default_branch = repo.default_branch_with_offline(offline)?.branch;
        let oid = repo.git_checked(
            &repo.git_common_dir,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("refs/heads/{default_branch}^{{commit}}"),
            ],
        )?;
        if let Some(raw) = read_checked_blob_at_commit(repo, &oid, ".vwt.toml")? {
            let virtual_path = PathBuf::from(format!("{default_branch}:.vwt.toml"));
            let parsed: WtConfigLayer =
                toml::from_str(&raw).map_err(|err| WtError::ConfigParse {
                    path: virtual_path,
                    message: err.to_string(),
                })?;
            return Ok(Some(parsed));
        }
    }
    Ok(None)
}

fn read_optional_layer(path: &Path) -> WtResult<Option<WtConfigLayer>> {
    read_optional(path)
}
fn read_optional<ConfigDocument: serde::de::DeserializeOwned>(
    path: &Path,
) -> WtResult<Option<ConfigDocument>> {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let parsed: ConfigDocument =
                toml::from_str(&raw).map_err(|err| WtError::ConfigParse {
                    path: path.to_path_buf(),
                    message: err.to_string(),
                })?;
            Ok(Some(parsed))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(WtError::io(path, err)),
    }
}

/// Protocol chosen by the user, never by the checkout.
/// ```
/// let _ = vibe_wt::config::ForgeKindConfig::Azure.into_forge();
/// ```
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ForgeKindConfig {
    Github,
    Gitlab,
    Gitverse,
    Gitea,
    Azure,
}
impl ForgeKindConfig {
    /// ```
    /// let _ = vibe_wt::config::ForgeKindConfig::Github.into_forge();
    /// ```
    pub fn into_forge(self) -> crate::forge::Forge {
        use crate::forge::Forge;
        match self {
            Self::Github => Forge::GitHub,
            Self::Gitlab => Forge::GitLab,
            Self::Gitverse => Forge::GitVerse,
            Self::Gitea => Forge::Gitea,
            Self::Azure => Forge::Azure,
        }
    }
}
/// Exact HTTPS authority and optional trusted API prefix.
/// ```
/// let _: Option<vibe_wt::config::ForgeBindingConfig> = None;
/// ```
#[derive(Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ForgeBindingConfig {
    pub host: String,
    pub kind: ForgeKindConfig,
    #[serde(default)]
    pub api_url: Option<String>,
}
#[derive(Deserialize, Default)]
struct UserForgesDoc {
    #[serde(default)]
    forges: Vec<ForgeBindingConfig>,
}
/// Read bindings independently of the merged project configuration.
/// ```
/// assert!(vibe_wt::config::load_trusted_user_forges(&vibe_wt::WtEnv::empty()).unwrap().is_empty());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn load_trusted_user_forges(env: &WtEnv) -> WtResult<Vec<ForgeBindingConfig>> {
    let Some(path) = env.user_config_path() else {
        return Ok(vec![]);
    };
    Ok(read_optional::<UserForgesDoc>(&path)?
        .unwrap_or_default()
        .forges)
}

fn parse_planned(raw: &str, path: PathBuf) -> WtResult<WtConfigLayer> {
    toml::from_str(raw).map_err(|e| WtError::ConfigParse {
        path,
        message: e.to_string(),
    })
}
use crate::ops_switch::resources::read_checked_blob_at_commit;
