//! Adapt host capabilities and verified lock observations for the native picker.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::{RepoContext, lock_guard, ops_switch::SwitchRuntime, picker};
use std::time::Duration;

pub(super) fn runtime<'a>(
    display: DisplayPolicy,
    offline: bool,
    host: &HostHooks<'a>,
) -> SwitchRuntime<'a> {
    let http = host.transport;
    #[cfg(feature = "forge-http")]
    let http = http.or(Some(&crate::forge::ReqwestTransport));
    SwitchRuntime {
        display,
        offline,
        http,
        cli: host
            .transport
            .is_none()
            .then_some(&crate::forge::ProcessCli),
        provider: None,
    }
}
fn locks(path: &Path) -> picker::LocksPreviewSummary {
    let probe = || {
        let repo = RepoContext::discover(path)?;
        let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, path)?;
        lock_guard::inspect(&[(path, &admin)], Duration::ZERO)
    };
    match probe() {
        Ok(r) => picker::LocksPreviewSummary {
            coverage: match r.coverage {
                lock_guard::Coverage::CompleteForProbe => picker::Coverage::Complete,
                lock_guard::Coverage::Partial => picker::Coverage::Partial,
                lock_guard::Coverage::Unavailable => picker::Coverage::Unavailable,
            },
            blockers: r
                .hard_blockers
                .into_iter()
                .chain(
                    r.holders
                        .into_iter()
                        .map(|h| format!("{} ({})", h.comm, h.pid)),
                )
                .collect(),
            weak_markers: r
                .weak_markers
                .into_iter()
                .map(|p| p.display().to_string())
                .collect(),
            remediation: r.remediation,
        },
        Err(e) => picker::LocksPreviewSummary {
            remediation: vec![e.to_string()],
            ..Default::default()
        },
    }
}
pub(super) fn pick(
    cwd: &Path,
    env: &WtEnv,
    policy: DisplayPolicy,
    host: &HostHooks<'_>,
    cmd: &mut crate::cli::SwitchArgs,
    yes: bool,
) -> WtResult<bool> {
    use picker::PickerOutcome::*;
    match picker::run_picker(cwd, env, policy, host.exec_agent.is_some(), &locks)? {
        Switch(path) => cmd.target = Some(path.to_string_lossy().into_owned()),
        Create(branch) => {
            cmd.target = Some(branch);
            cmd.create = true;
        }
        Remove(path) => {
            run_remove_observed(
                cwd,
                env,
                &RemoveOptions {
                    reparent: false,
                    recursive: false,
                    target: Some(path.to_string_lossy().into_owned()),
                    force: false,
                    force_delete: false,
                    keep_branch: true,
                    foreground: false,
                    no_cd: false,
                    yes,
                    is_tty: true,
                },
                Some(RemovalControls {
                    strict_locks: false,
                    reap: false,
                    kill_holders: false,
                    wait: Duration::ZERO,
                }),
                host.on_removed,
            )?;
            return Ok(false);
        }
        OpenFull(path) => {
            let open = host
                .open_full
                .ok_or_else(|| commands::invalid("full mode unavailable; run vibe wt +full"))?;
            open(&path)?;
            return Ok(false);
        }
        ExecAgent(path) => {
            host.exec_agent
                .ok_or_else(|| commands::invalid("use vibe wt agent to launch an agent"))?(
                &path
            )?;
            return Ok(false);
        }
        Cancelled => return Ok(false),
    }
    Ok(true)
}

#[allow(dead_code)]
pub(super) struct OwnedRuntime {
    offline: bool,
    #[cfg(feature = "forge-http")]
    transport: Option<crate::forge::ConfiguredReqwestTransport>,
}
#[allow(dead_code)]
pub(super) fn build_runtime(
    offline: bool,
    env: &WtEnv,
    has_host_transport: bool,
) -> crate::WtResult<OwnedRuntime> {
    let prefs = crate::config::load_user_prefs(env)?;
    let effective_offline = offline || env.offline;
    #[cfg(not(feature = "forge-http"))]
    let _ = (&prefs, has_host_transport);
    Ok(OwnedRuntime {
        offline: effective_offline,
        #[cfg(feature = "forge-http")]
        transport: (!has_host_transport).then(|| {
            crate::forge::ConfiguredReqwestTransport::from_env_and_prefs(
                env,
                &prefs,
                effective_offline,
            )
        }),
    })
}
impl OwnedRuntime {
    #[allow(dead_code)]
    pub(super) fn as_switch_runtime<'a>(
        &'a self,
        display: DisplayPolicy,
        host: &'a HostHooks<'a>,
    ) -> SwitchRuntime<'a> {
        let http = host.transport;
        #[cfg(feature = "forge-http")]
        let http = http.or_else(|| {
            self.transport
                .as_ref()
                .map(|t| t as &dyn crate::forge::HttpTransport)
        });
        SwitchRuntime {
            display,
            offline: self.offline || host.offline,
            http,
            cli: host
                .transport
                .is_none()
                .then_some(&crate::forge::ProcessCli),
            provider: None,
        }
    }
}
