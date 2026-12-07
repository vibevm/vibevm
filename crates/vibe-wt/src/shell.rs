//! Raw-path `VWT_DIRECTIVE_CD_FILE` protocol, logical `$PWD` symlink mapping,
//! `VWT_SHELL_CWD` subdir preservation, and hardened shell-init wrapper scripts.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::canonicalize_with_parents;

/// Supported interactive shells for `vwt shell-init`.
///
/// ```
/// use std::str::FromStr;
/// use vibe_wt::shell::ShellKind;
///
/// assert_eq!(ShellKind::from_str("pwsh").unwrap(), ShellKind::Pwsh);
/// assert_eq!(ShellKind::Bash.to_string(), "bash");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ShellKind {
    /// GNU Bash (`builtin cd --`).
    Bash,
    /// Zsh (`builtin cd --`).
    Zsh,
    /// Fish (`builtin cd --`).
    Fish,
    /// PowerShell (`Set-Location -LiteralPath`, simple function without `[CmdletBinding()]`).
    Pwsh,
}

impl ShellKind {
    /// Canonical lowercase name of this shell.
    ///
    /// ```
    /// use vibe_wt::shell::ShellKind;
    ///
    /// assert_eq!(ShellKind::Fish.as_str(), "fish");
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::Pwsh => "pwsh",
        }
    }
}

impl fmt::Display for ShellKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ShellKind {
    type Err = WtError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bash" => Ok(Self::Bash),
            "zsh" => Ok(Self::Zsh),
            "fish" => Ok(Self::Fish),
            "pwsh" | "powershell" => Ok(Self::Pwsh),
            _ => Err(WtError::InvalidInput {
                field: "shell".to_owned(),
                reason: format!("unsupported shell `{s}`; expected bash, zsh, fish, or pwsh"),
            }),
        }
    }
}

/// Write a literal destination directory path to `VWT_DIRECTIVE_CD_FILE`.
///
/// The directive file contains ONLY the raw path string — zero shell escaping,
/// zero `cd` command syntax, and zero `eval` surface.
///
/// ```
/// use vibe_wt::shell::write_cd_directive;
///
/// let dir = tempfile::tempdir().unwrap();
/// let cd_file = dir.path().join("cd-directive");
/// write_cd_directive(&cd_file, dir.path()).unwrap();
/// assert_eq!(std::fs::read_to_string(&cd_file).unwrap(), dir.path().to_string_lossy());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn write_cd_directive(directive_file: &Path, target_dir: &Path) -> WtResult<()> {
    let raw = target_dir.to_string_lossy();
    if raw.contains('\n') || raw.contains('\r') || raw.contains('\0') {
        return Err(WtError::InvalidInput {
            field: "target_dir".to_owned(),
            reason: "directory path must not contain control newlines or NUL bytes".to_owned(),
        });
    }
    fs::write(directive_file, raw.as_bytes()).map_err(|err| WtError::io(directive_file, err))
}

/// Clear `VWT_DIRECTIVE_CD_FILE` if it points to a directory that no longer exists
/// (for example when a child hook removed its own worktree). Returns `Ok(true)`
/// if a stale directive was withdrawn.
///
/// ```
/// use vibe_wt::shell::{withdraw_missing_cd_target, write_cd_directive};
///
/// let dir = tempfile::tempdir().unwrap();
/// let cd_file = dir.path().join("cd");
/// let missing = dir.path().join("deleted-wt");
/// write_cd_directive(&cd_file, &missing).unwrap();
/// assert!(withdraw_missing_cd_target(&cd_file).unwrap());
/// assert_eq!(std::fs::read_to_string(&cd_file).unwrap(), "");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn withdraw_missing_cd_target(directive_file: &Path) -> WtResult<bool> {
    let raw = match fs::read_to_string(directive_file) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(WtError::io(directive_file, err)),
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    if !Path::new(trimmed).exists() {
        fs::write(directive_file, b"").map_err(|err| WtError::io(directive_file, err))?;
        return Ok(true);
    }
    Ok(false)
}

/// Logical-vs-physical symlink prefix mapping derived from `$PWD`.
///
/// When the user enters a repository through a symlinked parent directory,
/// preserving the logical prefix prevents the shell prompt from abruptly
/// jumping to the physical mount path on `vwt switch`.
///
/// ```
/// use std::path::Path;
/// use vibe_wt::shell::SymlinkMapping;
///
/// let mapping = SymlinkMapping::from_pair(Path::new("/link/ws/repo"), Path::new("/mnt/disk/ws/repo")).unwrap();
/// assert_eq!(
///     mapping.to_logical(Path::new("/mnt/disk/ws/repo.feat")),
///     Path::new("/link/ws/repo.feat")
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SymlinkMapping {
    logical_prefix: PathBuf,
    physical_prefix: PathBuf,
}

impl SymlinkMapping {
    /// Detect a [`SymlinkMapping`] from [`WtEnv::pwd`] and the current physical directory.
    ///
    /// ```
    /// use vibe_wt::env::WtEnv;
    /// use vibe_wt::shell::SymlinkMapping;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let env = WtEnv::empty();
    /// assert!(SymlinkMapping::from_env(&env, dir.path()).is_none());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn from_env(env: &WtEnv, current_physical_dir: &Path) -> Option<Self> {
        let pwd = env.pwd.as_deref()?;
        let canon_pwd = canonicalize_with_parents(pwd);
        let canon_cur = canonicalize_with_parents(current_physical_dir);
        if canon_pwd != canon_cur {
            return None;
        }
        Self::from_pair(pwd, &canon_cur)
    }

    /// Build a [`SymlinkMapping`] by stripping shared trailing path components
    /// between `logical` and `physical`. Returns `None` if both paths are identical.
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::shell::SymlinkMapping;
    ///
    /// assert!(SymlinkMapping::from_pair(Path::new("/a/b"), Path::new("/a/b")).is_none());
    /// let m = SymlinkMapping::from_pair(Path::new("/sym/sub/wt"), Path::new("/real/sub/wt")).unwrap();
    /// assert_eq!(m.to_logical(Path::new("/real/sub/other")), Path::new("/sym/sub/other"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn from_pair(logical: &Path, physical: &Path) -> Option<Self> {
        if logical == physical {
            return None;
        }
        let mut l_comps: Vec<_> = logical.components().collect();
        let mut p_comps: Vec<_> = physical.components().collect();
        while l_comps.len() > 1 && p_comps.len() > 1 && l_comps.last() == p_comps.last() {
            l_comps.pop();
            p_comps.pop();
        }
        let logical_prefix: PathBuf = l_comps.into_iter().collect();
        let physical_prefix: PathBuf = p_comps.into_iter().collect();
        if logical_prefix == physical_prefix {
            None
        } else {
            Some(Self {
                logical_prefix,
                physical_prefix,
            })
        }
    }

    /// Map `physical_path` back onto the user's logical symlink prefix when applicable.
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::shell::SymlinkMapping;
    ///
    /// let m = SymlinkMapping::from_pair(Path::new("/sym/repo"), Path::new("/real/repo")).unwrap();
    /// assert_eq!(m.to_logical(Path::new("/real/other")), Path::new("/sym/other"));
    /// assert_eq!(m.to_logical(Path::new("/elsewhere")), Path::new("/elsewhere"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn to_logical(&self, physical_path: &Path) -> PathBuf {
        match physical_path.strip_prefix(&self.physical_prefix) {
            Ok(rel) => self.logical_prefix.join(rel),
            Err(_) => physical_path.to_path_buf(),
        }
    }
}

/// Preserve the user's relative subdirectory across a worktree switch using `VWT_SHELL_CWD`.
///
/// If `shell_cwd` sits inside `source_worktree` at relative path `R` and
/// `target_worktree.join(R)` exists as a directory, returns `target_worktree.join(R)`;
/// otherwise returns `target_worktree`.
///
/// ```
/// use vibe_wt::shell::preserve_subdir;
///
/// let dir = tempfile::tempdir().unwrap();
/// let src = dir.path().join("wt-a");
/// let dst = dir.path().join("wt-b");
/// std::fs::create_dir_all(src.join("crates/core")).unwrap();
/// std::fs::create_dir_all(dst.join("crates/core")).unwrap();
/// let resolved = preserve_subdir(&src.join("crates/core"), &src, &dst);
/// assert!(resolved.ends_with("wt-b/crates/core"));
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn preserve_subdir(
    shell_cwd: &Path,
    source_worktree: &Path,
    target_worktree: &Path,
) -> PathBuf {
    let canon_cwd = canonicalize_with_parents(shell_cwd);
    let canon_src = canonicalize_with_parents(source_worktree);
    let canon_dst = canonicalize_with_parents(target_worktree);
    if let Ok(rel) = canon_cwd.strip_prefix(&canon_src)
        && !rel.as_os_str().is_empty()
    {
        let candidate = canon_dst.join(rel);
        if candidate.is_dir() {
            return candidate;
        }
    }
    canon_dst
}

/// Generate the shell wrapper script for `shell` wrapping command name `cmd_name`.
///
/// Security and ergonomics invariants:
/// - Zero `eval` and zero exec-directive files (reads raw path from `VWT_DIRECTIVE_CD_FILE`).
/// - Short-circuits immediately when `COMPLETE` is set.
/// - Bash, Zsh, and Fish invoke `builtin cd -- ...` (immune to `zoxide` / `cd` aliases).
/// - PowerShell emits a **simple function ONLY** (NO `[CmdletBinding()]`), uses
///   `Set-Location -LiteralPath`, checks `$?`, updates `$global:LASTEXITCODE`,
///   and NEVER calls `return $exitCode`.
///
/// ```
/// use vibe_wt::shell::{ShellKind, shell_init};
///
/// let bash = shell_init(ShellKind::Bash, "vwt").unwrap();
/// assert!(bash.contains("builtin cd --"));
/// assert!(!bash.contains("eval"));
///
/// let pwsh = shell_init(ShellKind::Pwsh, "vwt").unwrap();
/// assert!(!pwsh.contains("[CmdletBinding()]"));
/// assert!(pwsh.contains("Set-Location -LiteralPath"));
/// assert!(pwsh.contains("$global:LASTEXITCODE"));
/// assert!(!pwsh.contains("return $exitCode"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn shell_init(shell: ShellKind, cmd_name: &str) -> WtResult<String> {
    validate_cmd_name(cmd_name)?;
    Ok(match shell {
        ShellKind::Bash => render_bash(cmd_name),
        ShellKind::Zsh => render_zsh(cmd_name),
        ShellKind::Fish => render_fish(cmd_name),
        ShellKind::Pwsh => render_pwsh(cmd_name),
    })
}

fn validate_cmd_name(cmd_name: &str) -> WtResult<()> {
    if cmd_name.is_empty()
        || !cmd_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || cmd_name.starts_with('-')
    {
        return Err(WtError::InvalidInput {
            field: "cmd_name".to_owned(),
            reason: format!(
                "command name `{cmd_name}` must be a non-empty ASCII identifier using [A-Za-z0-9_-]"
            ),
        });
    }
    Ok(())
}

fn render_bash(cmd: &str) -> String {
    format!(
        r#"{cmd}() {{
    if [[ -n "${{COMPLETE:-}}" ]]; then
        command {cmd} "$@"
        return $?
    fi
    local __vwt_cd_file __vwt_exit __vwt_cd_target
    __vwt_cd_file="$(mktemp "${{TMPDIR:-/tmp}}/vwt-cd.XXXXXX")" || return 1
    VWT_DIRECTIVE_CD_FILE="$__vwt_cd_file" VWT_SHELL_CWD="$PWD" command {cmd} "$@"
    __vwt_exit=$?
    if [[ -s "$__vwt_cd_file" ]]; then
        IFS= read -r __vwt_cd_target < "$__vwt_cd_file"
        if [[ -n "$__vwt_cd_target" ]]; then
            builtin cd -- "$__vwt_cd_target" || {{ rm -f -- "$__vwt_cd_file"; return 1; }}
        fi
    fi
    rm -f -- "$__vwt_cd_file"
    return $__vwt_exit
}}
"#
    )
}

fn render_zsh(cmd: &str) -> String {
    format!(
        r#"{cmd}() {{
    if [[ -n "${{COMPLETE:-}}" ]]; then
        command {cmd} "$@"
        return $?
    fi
    local __vwt_cd_file __vwt_exit __vwt_cd_target
    __vwt_cd_file="$(mktemp "${{TMPDIR:-/tmp}}/vwt-cd.XXXXXX")" || return 1
    VWT_DIRECTIVE_CD_FILE="$__vwt_cd_file" VWT_SHELL_CWD="$PWD" command {cmd} "$@"
    __vwt_exit=$?
    if [[ -s "$__vwt_cd_file" ]]; then
        IFS= read -r __vwt_cd_target < "$__vwt_cd_file"
        if [[ -n "$__vwt_cd_target" ]]; then
            builtin cd -- "$__vwt_cd_target" || {{ rm -f -- "$__vwt_cd_file"; return 1; }}
        fi
    fi
    rm -f -- "$__vwt_cd_file"
    return $__vwt_exit
}}
"#
    )
}

fn render_fish(cmd: &str) -> String {
    format!(
        r#"function {cmd}
    if set -q COMPLETE; and test -n "$COMPLETE"
        command {cmd} $argv
        return $status
    end
    set -l __vwt_cd_file (mktemp (set -q TMPDIR; and echo "$TMPDIR"; or echo "/tmp")"/vwt-cd.XXXXXX")
    or return 1
    env VWT_DIRECTIVE_CD_FILE="$__vwt_cd_file" VWT_SHELL_CWD="$PWD" command {cmd} $argv
    set -l __vwt_exit $status
    if test -s "$__vwt_cd_file"
        set -l __vwt_cd_target (head -n 1 -- "$__vwt_cd_file")
        if test -n "$__vwt_cd_target"
            builtin cd -- "$__vwt_cd_target"
            or begin
                rm -f -- "$__vwt_cd_file"
                return 1
            end
        end
    end
    rm -f -- "$__vwt_cd_file"
    return $__vwt_exit
end
"#
    )
}

fn render_pwsh(cmd: &str) -> String {
    format!(
        r#"function {cmd} {{
    $vwtBin = (Get-Command -Name '{cmd}' -CommandType Application | Select-Object -First 1).Source
    if ($env:COMPLETE) {{
        & $vwtBin @args
        return
    }}
    $cdFile = [System.IO.Path]::GetTempFileName()
    $prevCdFile = $env:VWT_DIRECTIVE_CD_FILE
    $prevShellCwd = $env:VWT_SHELL_CWD
    $exitCode = 0
    try {{
        $env:VWT_DIRECTIVE_CD_FILE = $cdFile
        $env:VWT_SHELL_CWD = (Get-Location).ProviderPath
        & $vwtBin @args
        $exitCode = $LASTEXITCODE
        if (Test-Path -LiteralPath $cdFile) {{
            $cdTarget = [System.IO.File]::ReadAllText($cdFile).TrimEnd("`r", "`n")
            if ($cdTarget.Length -gt 0) {{
                Set-Location -LiteralPath $cdTarget
                if (-not $? -and $exitCode -eq 0) {{
                    $exitCode = 1
                }}
            }}
        }}
    }} finally {{
        if ($null -eq $prevCdFile) {{ Remove-Item Env:VWT_DIRECTIVE_CD_FILE -ErrorAction SilentlyContinue }} else {{ $env:VWT_DIRECTIVE_CD_FILE = $prevCdFile }}
        if ($null -eq $prevShellCwd) {{ Remove-Item Env:VWT_SHELL_CWD -ErrorAction SilentlyContinue }} else {{ $env:VWT_SHELL_CWD = $prevShellCwd }}
        Remove-Item -LiteralPath $cdFile -Force -ErrorAction SilentlyContinue
    }}
    $global:LASTEXITCODE = $exitCode
}}
"#
    )
}
