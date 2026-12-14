//! Hook template rendering, scrubbed-env execution, and interactive TTY prompting.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::io::{self, BufRead, Write};
use std::process::Command;

use crate::git::INHERITED_GIT_PATH_VARS;
use crate::hooks::{HookContext, HookPhase};

pub(super) fn hook_command(rendered: &str, phase: HookPhase, ctx: &HookContext) -> Command {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", rendered]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", rendered]);
        c
    };

    cmd.current_dir(&ctx.worktree_path);
    for var in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    for var in [
        "VWT_SWITCH_REASON",
        "VWT_HOOK_PHASE",
        "VWT_REPO",
        "VWT_REPO_ROOT",
        "VWT_WORKTREE",
        "VWT_BRANCH",
        "VWT_TARGET_BRANCH",
        "VWT_SLOT",
        "VWT_PORT_OFFSET",
    ] {
        cmd.env_remove(var);
    }
    cmd.env("VWT_HOOK_PHASE", phase.as_str())
        .env("VWT_REPO", &ctx.repo)
        .env("VWT_REPO_ROOT", &ctx.repo_root)
        .env("VWT_WORKTREE", &ctx.worktree_path)
        .env("VWT_BRANCH", &ctx.branch);
    if let Some(target) = &ctx.target_branch {
        cmd.env("VWT_TARGET_BRANCH", target);
    }
    if let Some(slot) = ctx.slot {
        cmd.env("VWT_SLOT", slot.to_string());
    }
    if let Some(port) = ctx.port_offset {
        cmd.env("VWT_PORT_OFFSET", port.to_string());
    }

    if let Some(reason) = super::current_switch_reason() {
        cmd.env("VWT_SWITCH_REASON", reason);
    }
    cmd
}

pub(crate) fn prompt_tty_confirmation(phase: HookPhase, raw_template: &str) -> bool {
    let mut err = io::stderr();
    let _ = write!(
        err,
        "Approve {phase} hook `{raw_template}` for this run? [y/N]: "
    );
    let _ = err.flush();
    let mut line = String::new();
    let stdin = io::stdin();
    let Ok(bytes) = stdin.lock().read_line(&mut line) else {
        return false;
    };
    if bytes == 0 {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}
