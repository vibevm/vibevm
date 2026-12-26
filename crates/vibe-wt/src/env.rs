#![deny(unsafe_code)]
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
#[derive(Clone, Default, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct WtEnv {
    /// Passive RUSTUP_TOOLCHAIN marker.
    pub rustup_toolchain: Option<String>,
    /// Passive RUSTUP_HOME marker.
    pub rustup_home: Option<PathBuf>,
    /// Passive MBX_ROOT marker.
    pub mbx_root: Option<PathBuf>,
    /// Passive SCCACHE_DIR marker.
    pub sccache_dir: Option<PathBuf>,
    /// Passive RUSTC_WRAPPER marker.
    pub rustc_wrapper: Option<String>,
    /// Passive CARGO_TARGET_DIR marker.
    pub cargo_target_dir: Option<PathBuf>,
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
    /// User data directory override (`XDG_DATA_HOME`).
    pub xdg_data_home: Option<PathBuf>,
    /// Explicit user config file path override (`VWT_CONFIG_PATH`).
    pub config_path: Option<PathBuf>,
    pub https_proxy: Option<String>,
    pub https_proxy_var: Option<&'static str>,
    pub all_proxy: Option<String>,
    pub all_proxy_var: Option<&'static str>,
    pub no_proxy: Option<String>,
    pub ssl_cert_file: Option<PathBuf>,
    /// Inherited worktree lease capabilities; never log these.
    pub lease_owners: Option<String>,
    pub git_ssl_cainfo: Option<PathBuf>,
}
impl std::fmt::Debug for WtEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WtEnv")
            .field(
                "lease_owners",
                &self.lease_owners.as_ref().map(|_| "[REDACTED]"),
            )
            .field("jsonslug_mode", &self.jsonslug_mode)
            .field("jsonslug_runtime_dir", &self.jsonslug_runtime_dir)
            .field("path", &self.path)
            .field("vwt_delegated", &self.vwt_delegated)
            .field("offline", &self.offline)
            .field("plain", &self.plain)
            .field("no_color", &self.no_color)
            .field("term", &self.term)
            .field("zdotdir", &self.zdotdir)
            .field("shell", &self.shell)
            .field("repo_root_hint", &self.repo_root_hint)
            .field("orca_handle_present", &self.orca_handle_present)
            .field("directive_cd_file", &self.directive_cd_file)
            .field("shell_cwd", &self.shell_cwd)
            .field("pwd", &self.pwd)
            .field("cargo_target_dir", &self.cargo_target_dir)
            .field("rustc_wrapper", &self.rustc_wrapper)
            .field("sccache_dir", &self.sccache_dir)
            .field("mbx_root", &self.mbx_root)
            .field("rustup_home", &self.rustup_home)
            .field("rustup_toolchain", &self.rustup_toolchain)
            .field("home", &self.home)
            .field("vibe_settings", &self.vibe_settings)
            .field("xdg_config_home", &self.xdg_config_home)
            .field("xdg_data_home", &self.xdg_data_home)
            .field("config_path", &self.config_path)
            .field(
                "https_proxy",
                &self
                    .https_proxy
                    .as_deref()
                    .map(crate::forge::redact_proxy_url),
            )
            .field("https_proxy_var", &self.https_proxy_var)
            .field(
                "all_proxy",
                &self
                    .all_proxy
                    .as_deref()
                    .map(crate::forge::redact_proxy_url),
            )
            .field("all_proxy_var", &self.all_proxy_var)
            .field("no_proxy", &self.no_proxy)
            .field("ssl_cert_file", &self.ssl_cert_file)
            .field("git_ssl_cainfo", &self.git_ssl_cainfo)
            .finish()
    }
}

impl WtEnv {
    /// Append the new capability while preserving recent distinct ancestors.
    /// ```
    /// assert_eq!(vibe_wt::WtEnv::empty().merged_lease_owners("proof"), "proof");
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn merged_lease_owners(&self, owner_proof: &str) -> String {
        let mut entries = Vec::new();
        let proof = owner_proof.trim();
        for entry in self
            .lease_owners
            .as_deref()
            .unwrap_or_default()
            .rsplit(|c: char| c == ',' || c.is_whitespace())
        {
            if !entry.is_empty() && entry != proof && !entries.contains(&entry) {
                entries.push(entry);
                if entries.len() == 63 {
                    break;
                }
            }
        }
        entries.reverse();
        if !proof.is_empty() {
            entries.push(proof);
        }
        entries.join(",")
    }

    /// Capture [`WtEnv`] from the current process environment.
    ///
    /// ```
    /// use vibe_wt::env::WtEnv;
    ///
    /// let _env = WtEnv::from_process();
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn from_process() -> Self {
        fn pair(keys: [&'static str; 2]) -> (Option<String>, Option<&'static str>) {
            for key in keys {
                if let Ok(raw) = env::var(key)
                    && !raw.trim().is_empty()
                {
                    return (Some(raw.trim().to_owned()), Some(key));
                }
            }
            (None, None)
        }
        let (https_proxy, https_proxy_var) = pair(["HTTPS_PROXY", "https_proxy"]);
        let (all_proxy, all_proxy_var) = pair(["ALL_PROXY", "all_proxy"]);
        Self {
            https_proxy,
            https_proxy_var,
            all_proxy,
            all_proxy_var,
            no_proxy: pair(["NO_PROXY", "no_proxy"]).0,
            ssl_cert_file: non_empty_path("SSL_CERT_FILE"),
            git_ssl_cainfo: non_empty_path("GIT_SSL_CAINFO"),
            offline: false,
            lease_owners: env::var("VWT_LEASE_OWNERS")
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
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
            cargo_target_dir: non_empty_path("CARGO_TARGET_DIR")
                .or_else(|| non_empty_path("CARGO_BUILD_TARGET_DIR")),
            rustc_wrapper: env::var("RUSTC_WRAPPER")
                .ok()
                .or_else(|| env::var("CARGO_BUILD_RUSTC_WRAPPER").ok()),
            sccache_dir: non_empty_path("SCCACHE_DIR"),
            mbx_root: non_empty_path("MBX_ROOT").or_else(|| non_empty_path("MBX_TARGET_DIR")),
            rustup_home: non_empty_path("RUSTUP_HOME"),
            rustup_toolchain: env::var("RUSTUP_TOOLCHAIN").ok(),
            home: non_empty_path("HOME").or_else(dirs::home_dir),
            xdg_config_home: non_empty_path("XDG_CONFIG_HOME"),
            xdg_data_home: non_empty_path("XDG_DATA_HOME"),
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
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub const fn empty() -> Self {
        Self {
            offline: false,
            lease_owners: None,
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
            cargo_target_dir: None,
            rustc_wrapper: None,
            sccache_dir: None,
            mbx_root: None,
            rustup_home: None,
            rustup_toolchain: None,
            home: None,
            vibe_settings: None,
            xdg_config_home: None,
            xdg_data_home: None,
            config_path: None,
            https_proxy: None,
            https_proxy_var: None,
            all_proxy: None,
            all_proxy_var: None,
            no_proxy: None,
            ssl_cert_file: None,
            git_ssl_cainfo: None,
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

    /// Resolve persistent user data independently of the configuration directory.
    #[must_use]
    pub fn vwt_data_dir(&self) -> Option<PathBuf> {
        if let Some(base) = &self.xdg_data_home {
            return Some(base.join("vwt"));
        }
        self.home.as_ref().map(|base| base.join(".local/share/vwt"))
    }

    /// Local history root for files outside a Git worktree.
    #[must_use]
    pub fn history_nogit_dir(&self) -> Option<PathBuf> {
        self.vwt_data_dir().map(|base| base.join("history/nogit"))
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

    /// Resolve the machine-local hook approvals file (`host settings.toml`).
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::env::WtEnv;
    ///
    /// let mut env = WtEnv::empty();
    /// env.xdg_config_home = Some(PathBuf::from("/cfg"));
    /// assert_eq!(
    ///     env.approvals_path(),
    ///     Some(PathBuf::from("/cfg/vwt/settings.toml"))
    /// );
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn approvals_path(&self) -> Option<PathBuf> {
        self.vibe_settings
            .clone()
            .or_else(|| self.vwt_config_dir())
            .map(|dir| dir.join("settings.toml"))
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
    /// Only for explicit host-owned references after forge origin validation.
    pub(crate) fn registered_env(name: &str) -> Option<Self> {
        env::var(name).ok().and_then(Self::validated)
    }

    pub(crate) fn validated(value: String) -> Option<Self> {
        (!value.trim().is_empty() && !value.chars().any(char::is_control)).then_some(Self(value))
    }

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

#[test]
fn history_data_directory_precedence() {
    let mut env = WtEnv::empty();
    env.xdg_config_home = Some("config".into());
    assert_eq!(env.vwt_data_dir(), None);
    assert_eq!(env.history_nogit_dir(), None);
    env.home = Some("home".into());
    assert_eq!(env.vwt_data_dir(), Some("home/.local/share/vwt".into()));
    assert_eq!(
        env.history_nogit_dir(),
        Some("home/.local/share/vwt/history/nogit".into())
    );
    env.xdg_data_home = Some("data".into());
    assert_eq!(env.vwt_data_dir(), Some("data/vwt".into()));
    env.home = None;
    assert_eq!(
        env.history_nogit_dir(),
        Some("data/vwt/history/nogit".into())
    );
}
