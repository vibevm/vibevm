//! Workspace launch grammar. Rewrite only unescaped launch tokens, never path values.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use std::{ffi::OsString, path::PathBuf};

#[derive(Debug, Default, clap::Args)]
pub struct LaunchArgs {
    /// Save the startup mode and exit without opening a terminal.
    #[arg(long, value_parser=["full","zen","simple"], conflicts_with="launch_mode")]
    pub default_mode: Option<String>,
    #[arg(long, hide=true, value_parser=["full","zen","simple"])]
    pub launch_mode: Option<String>,
}
#[derive(Debug, clap::Args)]
pub struct FilesArgs {
    #[command(flatten)]
    pub launch: LaunchArgs,
    /// Initial directory of the active pane.
    /// Write the final active directory on normal exit.
    #[arg(long, value_name = "FILE")]
    pub printwd: Option<PathBuf>,
    pub left: Option<PathBuf>,
    /// Initial directory of the opposite pane (use +full or +zen).
    pub right: Option<PathBuf>,
}

pub(super) fn normalize(raw: &[OsString], root: &clap::Command) -> Vec<OsString> {
    let mut args = raw.to_vec();
    let mut schema = root;
    let mut surface = None;
    let mut skip = false;
    for arg in args.iter_mut().skip(1) {
        if skip {
            skip = false;
            continue;
        }
        if arg == "--" {
            break;
        }
        let Some(s) = arg.to_str() else {
            if surface.is_none() {
                break;
            }
            continue;
        };
        if let Some(flag) = s.strip_prefix('-') {
            skip = schema.get_arguments().chain(root.get_arguments()).any(|a| {
                a.get_action().takes_values()
                    && (flag
                        .strip_prefix('-')
                        .is_some_and(|v| Some(v) == a.get_long())
                        || a.get_short()
                            .is_some_and(|c| flag.len() == 1 && flag.starts_with(c)))
            });
            continue;
        }
        if surface.is_none() {
            let name = match s {
                "tree" => "tree",
                "files" => "files",
                "wt" | "worktree" => "wt",
                _ => break,
            };
            let Some(sub) = root.find_subcommand(name) else {
                break;
            };
            schema = sub;
            surface = Some(name);
        } else if matches!(s, "+full" | "+zen" | "+simple") {
            *arg = format!("--launch-mode={}", &s[1..]).into();
        } else if surface == Some("wt") {
            break;
        }
    }
    args
}
