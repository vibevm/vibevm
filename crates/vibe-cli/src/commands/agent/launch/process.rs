//! Process boundary shared by native, opted-out, soft and prefix-bearing launches.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::{route::route_child, store_access::KEY};
use anyhow::{Context, Result};
use std::{
    path::Path,
    process::{Command, ExitStatus},
};
use vibe_app::Interrupt;
use vibe_workspace::system_prompt::{EnvAssignment, HarnessKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LaunchDisposition {
    Replace,
    Wait,
}
pub(crate) struct ChildOutcome {
    pub code: i32,
    pub interrupted: bool,
}
impl ChildOutcome {
    pub(crate) fn from_code(code: i32) -> Self {
        Self {
            code,
            interrupted: code == 130,
        }
    }
    pub(crate) fn from_status(status: ExitStatus, interrupted: bool) -> Self {
        #[cfg(unix)]
        let signal = std::os::unix::process::ExitStatusExt::signal(&status);
        #[cfg(not(unix))]
        let signal: Option<i32> = None;
        Self {
            code: status
                .code()
                .unwrap_or_else(|| signal.map_or(1, |s| 128 + s)),
            interrupted: interrupted || signal.is_some(),
        }
    }
}

pub(crate) struct ChildEnv<'a> {
    pub cwd: &'a Path,
    pub store: Option<&'a str>,
    pub lease_owners: Option<&'a str>,
}
impl ChildEnv<'_> {
    pub(crate) fn apply(&self, c: &mut Command) {
        c.current_dir(self.cwd)
            .env_remove("VIBE_VWT_DELEGATED")
            .env_remove(KEY);
        for k in vibe_wt::INHERITED_GIT_PATH_VARS {
            c.env_remove(k);
        }
        if let Some(value) = self.store {
            c.env(KEY, value);
        }
        if let Some(owners) = self.lease_owners.filter(|s| !s.is_empty()) {
            c.env("VWT_LEASE_OWNERS", owners);
        }
    }
}

pub(super) fn execute(
    disposition: LaunchDisposition,
    child_env: &ChildEnv,
    kind: HarnessKind,
    command: &[String],
    env: &[EnvAssignment],
    scrub: &[&str],
) -> Result<ChildOutcome> {
    let (program, arguments) = command.split_first().context("empty launcher command")?;
    #[cfg(not(unix))]
    let program = crate::commands::agent::program::resolve(program)?;
    let mut spawn = Command::new(program);
    child_env.apply(&mut spawn);
    spawn.args(arguments);
    for key in scrub {
        spawn.env_remove(key);
    }
    for a in env {
        spawn.env(&a.name, &a.value);
    }
    if let Some(code) = route_child(kind, &mut spawn)? {
        return Ok(ChildOutcome::from_code(code));
    }
    #[cfg(unix)]
    if disposition == LaunchDisposition::Replace {
        use std::os::unix::process::CommandExt;
        return Err(spawn.exec()).with_context(|| format!("starting `{program}`"));
    }
    #[cfg(not(unix))]
    let _ = disposition;
    let signals = crate::commands::app::interrupt::Signals::install()?;
    let mut child = spawn
        .spawn()
        .with_context(|| format!("starting {:?}", spawn.get_program()))?;
    let mut interrupted = false;
    loop {
        interrupted |= signals.poll(Some(child.id()));
        if let Some(status) = child.try_wait()? {
            return Ok(ChildOutcome::from_status(status, interrupted));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
