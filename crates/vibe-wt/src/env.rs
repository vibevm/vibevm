//! Isolated process environment reader for `vibe-wt`.
//!
//! This module is the ONLY file in `crates/vibe-wt/src/` permitted to read
//! ambient environment variables (`std::env::var` / `std::env::var_os`). All
//! other modules consume [`WtEnv`] as explicit data so tests stay hermetic.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::env;
use std::path::PathBuf;

/// Snapshot of environment variables relevant to `vibe-wt`.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::env::WtEnv;
///
/// let mut wt_env = WtEnv::empty();
/// wt_env.xdg_config_home = Some(PathBuf::from("/tmp/xdg"));
/// assert_eq!(
///     wt_env.user_config_path(),
///     Some(PathBuf::from("/tmp/xdg/vwt/config.toml"))
/// );
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct WtEnv {
    /// Captured JSONSLUG_MODE, never a request to start a daemon.
    pub jsonslug_mode: Option<String>,
    /// Captured JSONSLUG_RUNTIME_DIR.
    pub jsonslug_runtime_dir: Option<PathBuf>,
    /// Executable search path for sibling delegation.
    pub path: Option<std::ffi::OsString>,
    /// True when this invocation already crossed the standalone delegation boundary.
    pub vwt_delegated: bool,
    /// Effective command/host policy: do not contact remotes.
    pub offline: bool,
    /// Whether VWT_PLAIN explicitly requests agent output.
    pub plain: bool,
    /// Whether NO_COLOR is nonempty.
    pub no_color: bool,
    /// Terminal type, if representable as text.
    pub term: Option<String>,
    /// Zsh configuration directory override.
    pub zdotdir: Option<PathBuf>,
    /// Login shell path.
    pub shell: Option<PathBuf>,
    /// Unverified shell hint for deleted-directory recovery.
    pub repo_root_hint: Option<PathBuf>,
    /// Whether the Orca terminal handle is nonempty; never stores the handle.
    pub orca_handle_present: bool,

    /// Raw path file where `vwt` writes a target directory for shell `cd` (`VWT_DIRECTIVE_CD_FILE`).
    pub directive_cd_file: Option<PathBuf>,
    /// Logical working directory captured by the shell wrapper (`VWT_SHELL_CWD`).
    pub shell_cwd: Option<PathBuf>,
    /// Shell logical working directory (`PWD`) used for symlink prefix preservation.
    pub pwd: Option<PathBuf>,
    /// User home directory (`HOME` or platform home fallback).
    pub home: Option<PathBuf>,
    /// Settings root for VibeVM package libraries.
    pub vibe_settings: Option<PathBuf>,
    /// XDG configuration home override (`XDG_CONFIG_HOME`).
    pub xdg_config_home: Option<PathBuf>,
    /// Explicit user config file path override (`VWT_CONFIG_PATH`).
    pub config_path: Option<PathBuf>,
}

impl WtEnv {
    /// Capture [`WtEnv`] from the current process environment.
    ///
    /// ```
    /// use vibe_wt::env::WtEnv;
    ///
    /// let _env = WtEnv::from_process();
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn from_process() -> Self {
        Self {
            offline: false,
            jsonslug_mode: env::var("JSONSLUG_MODE").ok().filter(|s| !s.is_empty()),
            jsonslug_runtime_dir: non_empty_path("JSONSLUG_RUNTIME_DIR"),
            path: env::var_os("PATH"),
            vwt_delegated: env::var_os("VIBE_VWT_DELEGATED").as_deref()
                == Some(std::ffi::OsStr::new("1")),
            plain: env::var_os("VWT_PLAIN").as_deref() == Some(std::ffi::OsStr::new("1")),
            no_color: env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
            term: env::var("TERM").ok(),
            zdotdir: non_empty_path("ZDOTDIR"),
            shell: non_empty_path("SHELL"),
            repo_root_hint: non_empty_path("VWT_REPO_ROOT"),
            orca_handle_present: env::var_os("ORCA_TERMINAL_HANDLE").is_some_and(|v| !v.is_empty()),
            directive_cd_file: non_empty_path("VWT_DIRECTIVE_CD_FILE"),
            shell_cwd: non_empty_path("VWT_SHELL_CWD"),
            pwd: non_empty_path("PWD"),
            vibe_settings: non_empty_path("VIBE_SETTINGS").or_else(|| {
                let home = non_empty_path("HOME");
                #[cfg(windows)]
                let home = home.or_else(|| non_empty_path("USERPROFILE"));
                home.map(|h| h.join(".vibe"))
            }),
            home: non_empty_path("HOME").or_else(dirs::home_dir),
            xdg_config_home: non_empty_path("XDG_CONFIG_HOME"),
            config_path: non_empty_path("VWT_CONFIG_PATH"),
        }
    }

    /// Construct an empty [`WtEnv`] for hermetic unit and integration tests.
    ///
    /// ```
    /// use vibe_wt::env::WtEnv;
    ///
    /// let env = WtEnv::empty();
    /// assert!(env.user_config_path().is_none());
    /// assert!(env.directive_cd_file.is_none());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn empty() -> Self {
        Self {
            offline: false,
            jsonslug_mode: None,
            jsonslug_runtime_dir: None,
            path: None,
            vwt_delegated: false,
            plain: false,
            no_color: false,
            term: None,
            zdotdir: None,
            shell: None,
            repo_root_hint: None,
            orca_handle_present: false,
            directive_cd_file: None,
            shell_cwd: None,
            pwd: None,
            home: None,
            vibe_settings: None,
            xdg_config_home: None,
            config_path: None,
        }
    }

    /// Borrow the captured mode without consulting the process environment.
    pub fn jsonslug_mode(&self) -> Option<&str> {
        self.jsonslug_mode.as_deref()
    }

    /// Borrow the captured runtime path.
    pub fn jsonslug_runtime_dir(&self) -> Option<&std::path::Path> {
        self.jsonslug_runtime_dir.as_deref()
    }

    /// Resolve the per-user `vwt` configuration directory (`$XDG_CONFIG_HOME/vwt`
    /// or `$HOME/.config/vwt`).
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::env::WtEnv;
    ///
    /// let mut env = WtEnv::empty();
    /// env.home = Some(PathBuf::from("/home/alice"));
    /// assert_eq!(
    ///     env.vwt_config_dir(),
    ///     Some(PathBuf::from("/home/alice/.config/vwt"))
    /// );
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn vwt_config_dir(&self) -> Option<PathBuf> {
        if let Some(xdg) = &self.xdg_config_home {
            return Some(xdg.join("vwt"));
        }
        self.home.as_ref().map(|h| h.join(".config").join("vwt"))
    }

    /// Resolve the effective per-user config file (`VWT_CONFIG_PATH` if set,
    /// otherwise `<vwt_config_dir>/config.toml`).
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::env::WtEnv;
    ///
    /// let mut env = WtEnv::empty();
    /// env.config_path = Some(PathBuf::from("/custom/vwt.toml"));
    /// assert_eq!(
    ///     env.user_config_path(),
    ///     Some(PathBuf::from("/custom/vwt.toml"))
    /// );
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn user_config_path(&self) -> Option<PathBuf> {
        if let Some(explicit) = &self.config_path {
            return Some(explicit.clone());
        }
        self.vwt_config_dir().map(|dir| dir.join("config.toml"))
    }

    /// Resolve the machine-local hook approvals file (`<vwt_config_dir>/approvals.toml`).
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::env::WtEnv;
    ///
    /// let mut env = WtEnv::empty();
    /// env.xdg_config_home = Some(PathBuf::from("/cfg"));
    /// assert_eq!(
    ///     env.approvals_path(),
    ///     Some(PathBuf::from("/cfg/vwt/approvals.toml"))
    /// );
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn approvals_path(&self) -> Option<PathBuf> {
        self.vwt_config_dir().map(|dir| dir.join("approvals.toml"))
    }

    /// Resolve the multi-repo registry file (`<vwt_config_dir>/repos.toml`).
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::env::WtEnv;
    ///
    /// let mut env = WtEnv::empty();
    /// env.xdg_config_home = Some(PathBuf::from("/cfg"));
    /// assert_eq!(
    ///     env.repos_registry_path(),
    ///     Some(PathBuf::from("/cfg/vwt/repos.toml"))
    /// );
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn repos_registry_path(&self) -> Option<PathBuf> {
        self.vwt_config_dir().map(|dir| dir.join("repos.toml"))
    }
}

fn non_empty_path(key: &str) -> Option<PathBuf> {
    env::var_os(key).and_then(|val| {
        if val.is_empty() {
            None
        } else {
            Some(PathBuf::from(val))
        }
    })
}

/// A forge credential, intentionally neither printable nor serializable.
///
/// ```
/// use vibe_wt::env::SecretToken;
/// fn authorization_value(token: &SecretToken) -> &str { token.expose() }
/// ```
pub struct SecretToken(String);

impl SecretToken {
    /// Borrow the raw value only when constructing a trusted origin's authorization header.
    ///
    /// ```
    /// use vibe_wt::env::SecretToken;
    /// let borrow: fn(&SecretToken) -> &str = SecretToken::expose;
    /// ```
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// Resolve a supported provider's credential on demand, after checking offline policy.
/// Unknown names (including unrelated environment variables) are never looked up.
///
/// ```
/// assert!(vibe_wt::env::resolve_forge_token("PATH").is_none());
/// ```
pub fn resolve_forge_token(var_name: &str) -> Option<SecretToken> {
    fn read_token(k: &str) -> Option<SecretToken> {
        env::var(k)
            .ok()
            .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
            .map(SecretToken)
    }
    match var_name {
        "GITHUB_TOKEN" => read_token("GITHUB_TOKEN").or_else(|| read_token("GH_TOKEN")),
        "GH_TOKEN" | "GITLAB_TOKEN" | "GITVERSE_TOKEN" | "GITEA_TOKEN" | "AZURE_DEVOPS_EXT_PAT" => {
            read_token(var_name)
        }
        _ => None,
    }
}
