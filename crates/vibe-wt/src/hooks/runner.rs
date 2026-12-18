//! Parent admission, private transport, supervisor state machine and reader controls.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

#[cfg(unix)]
use super::control_unix::Owned;
#[cfg(windows)]
use super::control_windows::Owned;
use super::{
    ApprovedHookPlan, HookContext, HookPhase, HookRunResult, exec,
    ledger::{self, Status},
    logs,
    protocol::{self, Envelope, MAX, invalid},
};
use crate::error::{WtError, WtResult};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
mod cancel;
pub use cancel::{CancelWorktreeHooksReport, cancel_worktree_hooks, clear_unverified_hook_run};
const TICK: Duration = Duration::from_millis(30);
impl ApprovedHookPlan {
    /// Freeze and admit a post-phase, then deliver its envelope and independent expected digest
    /// through a trusted transport. The callback must arrange for `run_pipeline` to consume them.
    /// Pre-phases and post-remove are never eligible. Use `run_phase` for foreground execution.
    ///
    /// ```
    /// use vibe_wt::hooks::{ApprovedHookPlan,HookContext,HookPhase};
    /// fn reject_pre(plan:&ApprovedHookPlan,ctx:&HookContext,common:&std::path::Path){
    ///   assert!(plan.dispatch_pipeline(HookPhase::PreInit,ctx,common,|_,_|Ok(())).is_err());
    /// }
    /// ```
    pub fn dispatch_pipeline(
        &self,
        phase: HookPhase,
        ctx: &HookContext,
        common: &Path,
        send: impl FnOnce(&str, &[u8]) -> WtResult<()>,
    ) -> WtResult<String> {
        self.dispatch_phases_pipeline(&[phase], ctx, common, send)
    }

    /// Run each requested post-phase once, in order, under the current scheduling policy.
    /// ```
    /// use vibe_wt::hooks::{ApprovedHookPlan, HookContext, HookPhase};
    /// fn reject(ctx: &HookContext) {
    ///     assert!(ApprovedHookPlan::empty().run_phases(&[HookPhase::PreInit], ctx).is_err());
    /// }
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn run_phases(
        &self,
        phases: &[HookPhase],
        ctx: &HookContext,
    ) -> WtResult<Vec<HookRunResult>> {
        if phases.iter().any(|&p| !protocol::is_detachable_post(p)) {
            return Err(invalid(
                "run_phases accepts only post-init, post-switch and post-merge phases",
            ));
        }
        let active = self.active_phases(phases);
        if active.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(wait) = super::SCHEDULE.get().wait {
            let common = self
                .repo_key
                .as_deref()
                .ok_or_else(|| invalid("missing approved repository identity"))?;
            let exe = std::env::current_exe().map_err(|e| WtError::io("vwt", e))?;
            launch_phases_pipeline(self, &active, ctx, Path::new(common), &exe, wait)?;
            return Ok(Vec::new());
        }
        let mut results = Vec::new();
        for p in active {
            results.extend(self.run_phase_foreground(p, ctx)?);
        }
        Ok(results)
    }

    /// Admit one ordered post-phase run and deliver it through the trusted transport.
    /// ```
    /// use vibe_wt::hooks::{ApprovedHookPlan, HookContext};
    /// fn reject(plan: &ApprovedHookPlan, ctx: &HookContext, common: &std::path::Path) {
    ///     assert!(plan.dispatch_phases_pipeline(&[], ctx, common, |_,_| Ok(())).is_err());
    /// }
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn dispatch_phases_pipeline(
        &self,
        phases: &[HookPhase],
        ctx: &HookContext,
        common: &Path,
        send: impl FnOnce(&str, &[u8]) -> WtResult<()>,
    ) -> WtResult<String> {
        protocol::validate_post_phases(phases)?;
        let h = ledger::root(common)?;
        ledger::prune(&h)?;
        let tmp = ledger::allocate(&h)?;
        let id = tmp
            .path()
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("missing run id"))?
            .to_owned();
        let (env, label) = Envelope::freeze_phases(self, phases, ctx, common, id.clone())?;
        let digest = env.digest()?;
        let body = serde_json::to_vec(&env).map_err(|e| invalid(e.to_string()))?;
        if body.len() > MAX {
            return Err(invalid("pipeline exceeds 1 MiB"));
        }
        let launch = ledger::open(&tmp.path().join("launch.lock"), true)?;
        launch.lock().map_err(|e| WtError::io(tmp.path(), e))?;
        let mut s = Status {
            schema: 1,
            run_id: id.clone(),
            phase: label,
            worktree: ctx.worktree_path.to_string_lossy().into_owned(),
            digest: digest.clone(),
            state: String::new(),
            updated: 0,
            command: 0,
            exit_code: None,
            reason: None,
            lost_bytes: 0,
            reaped: Some(false),
            no_child_spawned: true,
        };
        ledger::publish(&h, &mut s, "queued")?;
        let _dir = tmp.keep();
        ledger::publish(&h, &mut s, "starting")?;
        if let Err(err) = send(&digest, &body) {
            if !ledger::status(&h, &id)?.terminal() {
                s.reason = Some(err.to_string());
                ledger::publish(&h, &mut s, "failed")?;
            }
            return Err(err);
        }
        // Explicit unlock: a concurrently forked process may briefly hold a duplicate
        // open file description before exec closes its close-on-exec descriptors.
        launch.unlock().map_err(|e| WtError::io(&h, e))?;
        Ok(id)
    }
}
/// Launch the installed executable as a detached supervisor; `wait` subscribes to the same run.
/// Pass a trusted absolute binary path, never a path from project configuration.
///
/// ```
/// use vibe_wt::hooks::launch_pipeline;
/// let _launch = launch_pipeline;
/// ```
pub fn launch_pipeline(
    plan: &ApprovedHookPlan,
    phase: HookPhase,
    ctx: &HookContext,
    common: &Path,
    exe: &Path,
    wait: bool,
) -> WtResult<String> {
    launch_phases_pipeline(plan, &[phase], ctx, common, exe, wait)
}

/// Start one supervisor for all requested post-phases.
/// ```
/// let _launch = vibe_wt::hooks::launch_phases_pipeline;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn launch_phases_pipeline(
    plan: &ApprovedHookPlan,
    phases: &[HookPhase],
    ctx: &HookContext,
    common: &Path,
    exe: &Path,
    wait: bool,
) -> WtResult<String> {
    if !exe.is_absolute() {
        return Err(invalid("expected absolute supervisor executable path"));
    }
    let h = ledger::root(common)?;
    plan.dispatch_phases_pipeline(phases, ctx, common, |digest, body| {
        let env: Envelope = serde_json::from_slice(body).map_err(|e| invalid(e.to_string()))?;
        let mut cmd = Command::new(exe);
        if exe.file_stem().and_then(|n| n.to_str()) == Some("vibe") {
            cmd.arg("wt");
        }
        cmd.args(["internal", "run-pipeline", "--digest", digest])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000 | 0x00000200);
        }
        let mut child = cmd.spawn().map_err(|e| WtError::io(exe, e))?;
        let mut pipe = child
            .stdin
            .take()
            .ok_or_else(|| invalid("missing private child stdin"))?;
        let write = pipe.write_all(body);
        drop(pipe);
        if let Err(e) = write {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WtError::io(exe, e));
        }
        let start = Instant::now();
        loop {
            let s = ledger::status(&h, &env.id)?;
            if s.terminal() {
                let _ = child.wait();
                return if s.state == "succeeded" {
                    Ok(())
                } else {
                    Err(invalid(s.reason.unwrap_or(s.state)))
                };
            }
            if !wait && s.state == "running" {
                thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(());
            }
            if let Some(exit) = child.try_wait().map_err(|e| WtError::io(exe, e))? {
                if ledger::status(&h, &env.id)?.state == "succeeded" {
                    return Ok(());
                }
                return Err(invalid(format!("supervisor exited {exit}")));
            }
            if s.state == "starting" && start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(invalid("supervisor did not become ready"));
            }
            thread::sleep(TICK);
        }
    })
}
/// Verify private stdin and repository identity before claiming the admitted run or spawning a child.
///
/// ```
/// assert!(vibe_wt::hooks::run_pipeline(std::io::empty(), "bad").is_err());
/// ```
pub fn run_pipeline(input: impl Read, expected: &str) -> WtResult<()> {
    run_pipeline_inner(input, expected, false)
}
fn run_pipeline_inner(
    input: impl Read,
    expected: &str,
    fail_finish_for_test: bool,
) -> WtResult<()> {
    let env = Envelope::receive(input, expected)?;
    let h = ledger::root(Path::new(&env.common))?;
    let dir = ledger::directory_for(&h, &env.id)?;
    let owner = ledger::open(&dir.join("owner.lock"), true)?;
    owner
        .try_lock()
        .map_err(|_| invalid("supervisor already active"))?;
    let mut s = ledger::status(&h, &env.id)?;
    if s.state != "starting" || s.digest != expected {
        return Err(invalid("no matching admitted run"));
    }
    s.no_child_spawned = true;
    s.reaped = Some(false);
    ledger::publish(&h, &mut s, "running")?;
    let sink = Arc::new(Mutex::new(logs::Sink::new(&dir)));
    let result = (|| {
        for (ordinal, step) in env.steps.iter().enumerate() {
            s.no_child_spawned = true;
            s.reaped = Some(false);
            if dir
                .join("cancel")
                .try_exists()
                .map_err(|e| WtError::io(&dir, e))?
            {
                s.reaped = Some(true);
                return Ok("cancelled");
            }
            s.command = ordinal;
            ledger::publish(&h, &mut s, "running")?;
            let step_phase = step.phase.unwrap_or(env.phase);
            let mut cmd = super::with_switch_reason(env.switch_reason.as_deref(), || {
                exec::hook_command(&step.command, step_phase, &env.ctx)
            });
            for var in [
                "VWT_DIRECTIVE_CD_FILE",
                "VWT_DIRECTIVE_EXEC_FILE",
                "VWT_CONTROL_HANDLE",
                "VWT_APPROVALS_PATH",
            ] {
                cmd.env_remove(var);
            }
            cmd.stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            crate::local_history::hooks::record_external_label(
                Path::new(&env.common),
                &env.ctx.worktree_path,
                &crate::WtEnv::from_process(),
                Some(&env.id),
                &format!("hook:{}", step_phase.as_str()),
            );
            let mut child = Owned::spawn(&mut cmd).map_err(|e| {
                s.reaped = Some(true);
                WtError::io(&dir, e)
            })?;
            s.no_child_spawned = false;
            s.reaped = Some(false);
            ledger::publish(&h, &mut s, "running")?;
            let stdout = child
                .child
                .stdout
                .take()
                .ok_or_else(|| invalid("missing child stdout"))?;
            let stderr = child
                .child
                .stderr
                .take()
                .ok_or_else(|| invalid("missing child stderr"))?;
            let a = logs::drain(stdout, sink.clone());
            let b = logs::drain(stderr, sink.clone());
            if fail_finish_for_test {
                let _ = child.finish(true);
                let _ = a.join();
                let _ = b.join();
                return Err(invalid("injected finish failure"));
            }
            let cancel = loop {
                if child.exited().map_err(|e| WtError::io(&dir, e))? {
                    break false;
                }
                if dir
                    .join("cancel")
                    .try_exists()
                    .map_err(|e| WtError::io(&dir, e))?
                {
                    ledger::publish(&h, &mut s, "cancelling")?;
                    break true;
                }
                thread::sleep(TICK);
            };
            let exit = child.finish(cancel).map_err(|e| WtError::io(&dir, e))?;
            a.join().map_err(|_| invalid("stdout drainer panicked"))??;
            b.join().map_err(|_| invalid("stderr drainer panicked"))??;
            s.reaped = Some(true);
            s.exit_code = exit.code();
            if cancel {
                return Ok("cancelled");
            }
            if !exit.success() {
                return Err(invalid(format!("hook step {ordinal} exited {exit}")));
            }
        }
        Ok("succeeded")
    })();
    s.lost_bytes = sink
        .lock()
        .map_err(|_| invalid("log writer poisoned"))?
        .lost;
    let state = match &result {
        Ok(state) => *state,
        Err(err) => {
            s.reason = Some(err.to_string());
            "failed"
        }
    };
    ledger::publish(&h, &mut s, state)?;
    ledger::prune(&h)?;
    result.map(|_| ())
}
fn observed(h: &Path, id: &str) -> WtResult<Status> {
    let s = ledger::status(h, id)?;
    if s.terminal() {
        return Ok(s);
    }
    let d = ledger::directory_for(h, id)?;
    let launch = ledger::open(&d.join("launch.lock"), true)?;
    let owner = ledger::open(&d.join("owner.lock"), true)?;
    if launch.try_lock().is_ok() && owner.try_lock().is_ok() {
        let mut s = ledger::status(h, id)?;
        if !s.terminal() {
            s.reaped = Some(false);
            s.reason = Some("supervisor no longer owns run".into());
            ledger::publish(h, &mut s, "orphaned")?;
        }
        return Ok(s);
    }
    Ok(s)
}
/// Read one run status, or the compact per-worktree latest/active index when no ID is supplied.
/// ```
/// let _read = vibe_wt::hooks::hook_status;
/// ```
pub fn hook_status(common: &Path, id: Option<&str>) -> WtResult<serde_json::Value> {
    let h = ledger::root(common)?;
    if let Some(id) = id {
        serde_json::to_value(observed(&h, id)?).map_err(|e| invalid(e.to_string()))
    } else {
        ledger::snapshot(&h)
    }
}
/// Request cancellation from the owner, never signaling a PID read from disk.
/// ```
/// let _cancel = vibe_wt::hooks::cancel_hook;
/// ```
pub fn cancel_hook(common: &Path, id: &str) -> WtResult<()> {
    let h = ledger::root(common)?;
    if !observed(&h, id)?.terminal() {
        let d = ledger::directory_for(&h, id)?;
        ledger::open(&d.join("cancel"), true)?;
    }
    Ok(())
}
/// Stream sanitized output, optionally following rotations until the final state is published.
/// ```
/// use std::path::Path;
/// fn read(common:&Path,id:&str)->vibe_wt::error::WtResult<()>{vibe_wt::hooks::hook_logs(common,id,false,std::io::sink())}
/// ```
pub fn hook_logs(common: &Path, id: &str, follow: bool, mut output: impl Write) -> WtResult<()> {
    let h = ledger::root(common)?;
    let d = ledger::directory_for(&h, id)?;
    let mut cursor = 0;
    loop {
        let done = observed(&h, id)?.terminal();
        logs::display(&d, &mut cursor, &mut output)?;
        if done || !follow {
            return Ok(());
        }
        thread::sleep(TICK);
    }
}

/// Select the current worktree's live run, or its latest run for log inspection.
/// ```
/// let _resolve = vibe_wt::hooks::resolve_worktree_run_id;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn resolve_worktree_run_id(
    common: &Path,
    worktree_root: &Path,
    require_active: bool,
) -> WtResult<String> {
    let h = ledger::root(common)?;
    let canon = crate::git::canonicalize_with_parents(worktree_root);
    let key = canon.to_string_lossy().into_owned();
    let snap = ledger::snapshot(&h)?;
    let row = snap.get("worktrees").and_then(|w| w.get(&key));
    let active_ids = |wt: &str, row: &serde_json::Value| -> WtResult<Vec<String>> {
        let mut ids = Vec::new();
        if let Some(active) = row.get("active").and_then(|v| v.as_array()) {
            for id in active.iter().filter_map(|v| v.as_str()) {
                let st = observed(&h, id)?;
                if !st.terminal() && st.worktree == wt {
                    ids.push(id.to_owned());
                }
            }
        }
        ids.sort();
        ids.dedup();
        Ok(ids)
    };
    if let Some(row) = row {
        let live_here = active_ids(&key, row)?;
        if live_here.len() > 1 {
            return Err(invalid(format!(
                "multiple active hook runs for the current worktree ({}); pass an explicit <RUN_ID>",
                live_here.join(", ")
            )));
        }
        if let Some(id) = live_here.into_iter().next() {
            return Ok(id);
        }
    }
    if !require_active
        && let Some(latest) = row
            .and_then(|r| r.get("latest"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
    {
        ledger::directory_for(&h, latest)?;
        if observed(&h, latest)?.worktree == key {
            return Ok(latest.to_owned());
        }
    }
    let mut other_active = Vec::new();
    if let Some(worktrees) = snap.get("worktrees").and_then(|v| v.as_object()) {
        for (wt_key, row) in worktrees {
            if wt_key == &key {
                continue;
            }
            let wt_name = Path::new(wt_key)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            for id in active_ids(wt_key, row)? {
                other_active.push(format!("{id} ({wt_name})"));
            }
        }
    }
    other_active.sort();
    let kind = if require_active { "active" } else { "recorded" };
    let mut message = format!("no {kind} hook run for the current worktree");
    if !other_active.is_empty() {
        message.push_str(&format!(
            "; active in repository: {}",
            other_active.join(", ")
        ));
    }
    Err(invalid(format!("{message}; pass an explicit <RUN_ID>")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finish_failure_blocks_cancellation_and_readmission() {
        let t = tempfile::tempdir().unwrap();
        let (plan, ctx, common) = cancel::fixture(t.path());
        let dispatch = |send| plan.dispatch_pipeline(HookPhase::PostInit, &ctx, &common, send);
        let id = dispatch(
            (|digest, body| {
                assert!(run_pipeline_inner(body, digest, true).is_err());
                Ok(())
            }) as fn(&str, &[u8]) -> WtResult<()>,
        )
        .unwrap();
        let h = ledger::root(&common).unwrap();
        let st = ledger::status(&h, &id).unwrap();
        assert_eq!(st.state, "failed");
        assert_eq!(st.reaped, Some(false));
        assert!(!st.no_child_spawned);
        assert!(cancel_worktree_hooks(&common, &ctx.worktree_path, Duration::ZERO).is_err());
        assert!(dispatch(|_, _| Ok(())).is_err());
    }
}
