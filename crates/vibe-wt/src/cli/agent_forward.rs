//! One-hop standalone delegation to the installed `vibe` binary.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");

use super::WtCli;
use crate::{WtEnv, WtError, WtResult};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

/// Native launcher arguments for `wt agent`.
/// ```
/// use vibe_wt::cli::agent_forward::AgentForwardArgs;
/// let args = AgentForwardArgs { args: vec!["codex".into()] };
/// assert_eq!(args.args[0], "codex");
/// ```
#[derive(Debug, Clone, clap::Args)]
pub struct AgentForwardArgs {
    /// Launcher, worktree selectors, and native arguments.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<OsString>,
}

/// Identify a standalone agent invocation without decoding or parsing its tail.
/// ```
/// use vibe_wt::cli::agent_forward::agent_index;
/// assert_eq!(agent_index(&["--quiet".into(), "agent".into()]), Some(1));
/// ```
pub fn agent_index(argv: &[OsString]) -> Option<usize> {
    let i = first_command(argv);
    (argv.get(i)?.as_encoded_bytes() == b"agent").then_some(i)
}

/// First argument not consumed by standalone global options.
fn first_command(argv: &[OsString]) -> usize {
    let mut i = 0;
    while i < argv.len() {
        let token = argv[i].as_encoded_bytes();
        match token {
            s if s.len() > 1 && s[0] == b'-' && s[1..].iter().all(|c| b"qvy".contains(c)) => i += 1,
            b"-C" | b"--chdir" | b"--config" => i += 2,
            b"-y" | b"--yes" | b"--quiet" | b"-q" | b"--plain" | b"--simple" | b"--no-color"
            | b"--offline" | b"--json" | b"--verbose" | b"-v" => i += 1,
            s if s.starts_with(b"--chdir=")
                || s.starts_with(b"--config=")
                || s.starts_with(b"-C") =>
            {
                i += 1
            }
            _ => break,
        }
    }
    i
}

/// Locate a top-level launch mode, leaving native arguments intact for forwarding.
/// ```
/// use vibe_wt::cli::agent_forward::mode_index;
/// assert_eq!(mode_index(&["--quiet".into(), "+full".into()]), Some(1));
/// ```
pub fn mode_index(argv: &[OsString]) -> Option<usize> {
    let i = first_command(argv);
    let token = argv.get(i)?.as_encoded_bytes();
    (matches!(token, b"+full" | b"+zen" | b"+simple" | b"--default-mode")
        || token.starts_with(b"--default-mode="))
    .then_some(i)
}

pub(crate) fn global_flags(cli: &WtCli) -> Vec<OsString> {
    let mut flags = Vec::new();
    for (flag, path) in [("-C", &cli.chdir), ("--config", &cli.config)] {
        if let Some(p) = path {
            flags.extend([flag.into(), p.into()]);
        }
    }
    for (flag, set) in [
        ("--yes", cli.yes),
        ("--json", cli.json),
        ("--verbose", cli.verbose),
        ("--plain", cli.plain),
        ("--quiet", cli.quiet),
        ("--offline", cli.offline),
    ] {
        if set {
            flags.push(flag.into());
        }
    }
    flags
}

fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "vwt delegation".into(),
        reason: reason.into(),
    }
}

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> WtResult<bool> {
    use std::os::unix::fs::MetadataExt;
    let id = |p: &Path| {
        p.metadata()
            .map(|m| (m.dev(), m.ino()))
            .map_err(|e| WtError::io(p, e))
    };
    Ok(id(a)? == id(b)?)
}

#[cfg(windows)]
fn same_file(a: &Path, b: &Path) -> WtResult<bool> {
    let id = |p: &Path| {
        let file = std::fs::File::open(p).map_err(|e| WtError::io(p, e))?;
        crate::ops_inspect::file_identity(&file)
            .ok_or_else(|| invalid("cannot verify executable file identity"))
    };
    Ok(id(a)? == id(b)?)
}

fn executable(p: &Path) -> bool {
    let Ok(meta) = p.metadata() else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

fn sibling(env: &WtEnv) -> WtResult<PathBuf> {
    let this = std::env::current_exe().map_err(|e| WtError::io("vwt", e))?;
    let name = if cfg!(windows) { "vibe.exe" } else { "vibe" };
    let cwd = std::env::current_dir().and_then(|p| p.canonicalize()).ok();
    let dirs = env
        .path
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|p| p.is_absolute())
        .filter_map(|p| p.canonicalize().ok())
        .filter(|p| Some(p) != cwd.as_ref());
    for candidate in std::iter::once(this.with_file_name(name)).chain(dirs.map(|p| p.join(name))) {
        if executable(&candidate) && !same_file(&this, &candidate)? {
            return Ok(candidate);
        }
    }
    Err(invalid(
        "no distinct executable vibe sibling found; install vibe beside vwt or on an absolute PATH entry",
    ))
}

/// Forward both argument slices verbatim, inherit the terminal, and relay child failures.
/// ```
/// use vibe_wt::{cli::agent_forward::forward, WtEnv};
/// let mut env = WtEnv::empty();
/// env.vwt_delegated = true;
/// assert!(forward(&[], &[], &env).is_err());
/// ```
pub fn forward(globals: &[OsString], args: &[OsString], env: &WtEnv) -> WtResult<()> {
    let args = globals
        .iter()
        .map(OsString::as_os_str)
        .chain(std::iter::once(std::ffi::OsStr::new("agent")))
        .chain(args.iter().map(OsString::as_os_str));
    delegate(args, env, "vibe wt agent")
}

/// Forward native worktree launch arguments without treating them as agent options.
/// ```
/// let _launch = vibe_wt::cli::agent_forward::forward_mode;
/// ```
pub fn forward_mode(args: &[OsString], env: &WtEnv) -> WtResult<()> {
    delegate(args, env, "vibe wt")
}

fn delegate(
    args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
    env: &WtEnv,
    command: &str,
) -> WtResult<()> {
    if env.vwt_delegated {
        return Err(invalid("refusing recursive vwt delegation"));
    }
    let program = sibling(env)?;
    let status = Command::new(&program)
        .arg("wt")
        .args(args)
        .env("VIBE_VWT_DELEGATED", "1")
        .status()
        .map_err(|e| WtError::io(&program, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(WtError::CommandExit {
            command: command.into(),
            code: status.code(),
        })
    }
}

/// Launch the picker-selected worktree via the same sibling as `vwt agent`.
/// ```
/// let _launch = vibe_wt::cli::agent_forward::forward_ctrl_e;
/// ```
pub fn forward_ctrl_e(path: &Path, env: &WtEnv) -> WtResult<()> {
    forward(
        &[],
        &["--pick-launcher".into(), "--worktree".into(), path.into()],
        env,
    )
}
