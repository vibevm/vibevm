//! Resolve precisely one selected shell's configuration targets.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{ShellKind, wrappers::*};
use crate::{WtEnv, WtError, WtResult, cli::ProfileArgs};
use std::{path::PathBuf, process::Command};

pub(super) fn err(s: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "shell profile".into(),
        reason: s.into(),
    }
}

pub(super) fn targets(a: &ProfileArgs, env: &WtEnv) -> WtResult<Vec<(PathBuf, String)>> {
    let detected = env
        .shell
        .as_ref()
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .and_then(|s| s.parse().ok());
    let shell = a
        .shell
        .or(detected)
        .ok_or_else(|| err("specify bash, zsh, fish or powershell"))?;
    let home = || {
        env.home
            .clone()
            .ok_or_else(|| err("missing home; specify --profile"))
    };
    let path = if let Some(p) = &a.profile {
        p.clone()
    } else {
        match shell {
            ShellKind::Bash => home()?.join(".bashrc"),
            ShellKind::Zsh => env
                .zdotdir
                .clone()
                .filter(|p| p.is_absolute())
                .map(Ok)
                .unwrap_or_else(home)?
                .join(".zshrc"),
            ShellKind::Fish => env
                .xdg_config_home
                .clone()
                .filter(|p| p.is_absolute())
                .map(Ok)
                .unwrap_or_else(|| home().map(|p| p.join(".config")))?
                .join("fish"),
            ShellKind::Pwsh => {
                let exe = env
                    .shell
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .filter(|s| s.eq_ignore_ascii_case("powershell"))
                    .map_or("pwsh", |_| "powershell");
                let out=Command::new(exe).args(["-NoLogo","-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false); [Console]::Write($PROFILE.CurrentUserCurrentHost)"]).output().or_else(|e| if exe=="pwsh" && e.kind()==std::io::ErrorKind::NotFound {Command::new("powershell").args(["-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false); [Console]::Write($PROFILE.CurrentUserCurrentHost)"]).output()} else {Err(e)}).map_err(|_|err("cannot query PowerShell; specify --profile <absolute-path>"))?;
                if !out.status.success() {
                    return Err(err("PowerShell profile query failed; specify --profile"));
                }
                PathBuf::from(
                    String::from_utf8(out.stdout).map_err(|_| err("invalid PowerShell path"))?,
                )
            }
        }
    };
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || path.to_string_lossy().chars().any(char::is_control)
    {
        return Err(err(
            "profile must be an absolute path without parent traversal or controls",
        ));
    }
    if shell == ShellKind::Fish && a.profile.is_none() {
        Ok(vec![
            (path.join("functions/vwt.fish"), render_fish("vwt")),
            (
                path.join("completions/vwt.fish"),
                registration(shell, "vwt"),
            ),
        ])
    } else {
        Ok(vec![(path, super::shell_init(shell, "vwt")?)])
    }
}
