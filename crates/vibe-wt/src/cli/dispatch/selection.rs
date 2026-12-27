#![deny(unsafe_code)]
//! Adapt host capabilities and verified lock observations for the native picker.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::{RepoContext, lock_guard, ops_switch::SwitchRuntime, picker};
use std::time::Duration;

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
                    apply: None,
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

pub(super) struct OwnedRuntime {
    cli: crate::forge::preferences::GitPreferences,
    offline: bool,
}
pub(super) fn build_runtime(
    offline: bool,
    env: &WtEnv,
    _has_host_transport: bool,
) -> crate::WtResult<OwnedRuntime> {
    crate::config::load_user_prefs(env)?;
    Ok(OwnedRuntime {
        cli: crate::forge::preferences::GitPreferences::host(env)?,
        offline: offline || env.offline,
    })
}
impl OwnedRuntime {
    pub(super) fn as_switch_runtime<'a>(
        &'a self,
        display: DisplayPolicy,
        host: &'a HostHooks<'a>,
    ) -> SwitchRuntime<'a> {
        let offline = self.offline || host.offline;
        SwitchRuntime {
            display,
            offline,
            http: host.transport,
            cli: (!offline).then_some(&self.cli),
            provider: None,
        }
    }
}

#[test]
fn dispatch_uses_host_cli_deadline_only_online() {
    let tmp = tempfile::tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(tmp.path().into());
    std::fs::write(
        tmp.path().join("settings.toml"),
        "[agents.git]\ngithub_cli_timeout=4512\n",
    )
    .unwrap();
    let runtime = build_runtime(false, &env, false).unwrap();
    if std::env::var_os("VIBE_GITHUB_CLI_TIMEOUT").is_none()
        && std::env::var_os("VIBE_GITHUB_CLI_TIMEOUT_MS").is_none()
    {
        assert_eq!(
            runtime.cli.dispatch_cli("gh", &[], |_, _, d| d),
            Duration::from_millis(4512)
        );
    }
    let mut host = HostHooks::default();
    assert!(
        runtime
            .as_switch_runtime(DisplayPolicy::Quiet, &host)
            .cli
            .is_some()
    );
    host.offline = true;
    assert!(
        runtime
            .as_switch_runtime(DisplayPolicy::Quiet, &host)
            .cli
            .is_none()
    );
    host.offline = false;
    assert!(
        build_runtime(true, &env, false)
            .unwrap()
            .as_switch_runtime(DisplayPolicy::Quiet, &host)
            .cli
            .is_none()
    );
}
