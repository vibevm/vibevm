#![deny(unsafe_code)]
use super::{LifetimePolicy, get_worktree_lifetime_readonly, without_preview_writes};
use crate::{
    WtEnv, WtResult,
    forge::{CliTransport, ForgeProvider, HttpTransport, ReviewState},
    git::{RepoContext, WorktreeInfo},
};
/// Read-only evaluation; expiration is a proposal, never a removal.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
/// ```
/// let _: Option<vibe_wt::lifetime::LifetimeEvalStatus> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum LifetimeEvalStatus {
    Active {
        policy: LifetimePolicy,
        summary: String,
    },
    UnknownOffline {
        policy: LifetimePolicy,
        summary: String,
    },
    Expired {
        policy: LifetimePolicy,
        reason: String,
    },
}
/// Evaluate with passive HTTP only, never a forge CLI.
/// ```
/// let _ = vibe_wt::lifetime::evaluate_worktree_lifetime;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn evaluate_worktree_lifetime(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &WorktreeInfo,
    effective_target: &str,
    now_epoch_secs: u64,
) -> WtResult<LifetimeEvalStatus> {
    evaluate_worktree_lifetime_with_forge(
        repo,
        env,
        wt,
        effective_target,
        now_epoch_secs,
        None,
        None,
        None,
    )
}
/// Evaluate with optional explicit transport and provider overrides.
#[allow(clippy::too_many_arguments)]
/// ```
/// let _ = vibe_wt::lifetime::evaluate_worktree_lifetime_with_forge;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn evaluate_worktree_lifetime_with_forge(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &WorktreeInfo,
    effective_target: &str,
    now_epoch_secs: u64,
    provider: Option<&dyn ForgeProvider>,
    cli: Option<&dyn CliTransport>,
    http: Option<&dyn HttpTransport>,
) -> WtResult<LifetimeEvalStatus> {
    without_preview_writes(|| {
        if crate::ops_remove::gates::is_main_worktree(repo, &wt.path) {
            return evaluate_loaded_worktree_lifetime(
                repo,
                env,
                wt,
                None,
                effective_target,
                now_epoch_secs,
                provider,
                cli,
                http,
            );
        }
        let rec = get_worktree_lifetime_readonly(&repo.git_common_dir, &wt.path)?;
        evaluate_loaded_worktree_lifetime(
            repo,
            env,
            wt,
            rec.as_ref(),
            effective_target,
            now_epoch_secs,
            provider,
            cli,
            http,
        )
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_loaded_worktree_lifetime(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &WorktreeInfo,
    rec: Option<&super::WorktreeLifetimeRecord>,
    effective_target: &str,
    now_epoch_secs: u64,
    provider: Option<&dyn ForgeProvider>,
    cli: Option<&dyn CliTransport>,
    http: Option<&dyn HttpTransport>,
) -> WtResult<LifetimeEvalStatus> {
    use LifetimeEvalStatus::*;
    without_preview_writes(|| {
        if crate::ops_remove::gates::is_main_worktree(repo, &wt.path) {
            return Ok(Active {
                policy: LifetimePolicy::Manual,
                summary: "manual (primary worktree)".into(),
            });
        }
        let Some(rec) = rec else {
            return Ok(Active {
                policy: LifetimePolicy::Manual,
                summary: "manual".into(),
            });
        };
        let policy = rec.policy.clone();
        let active = |summary| {
            Ok(Active {
                policy: policy.clone(),
                summary,
            })
        };
        let expired = |reason| {
            Ok(Expired {
                policy: policy.clone(),
                reason,
            })
        };
        let unknown = |summary| {
            Ok(UnknownOffline {
                policy: policy.clone(),
                summary,
            })
        };
        match &rec.policy {
            LifetimePolicy::Manual => active("manual".into()),
            LifetimePolicy::Merged => {
                if let Some(branch) = wt.branch.as_deref()
                    && branch != effective_target
                    && crate::git::integration::check_branch_integration(
                        repo,
                        branch,
                        effective_target,
                    )?
                    .reason
                    .is_some()
                {
                    expired(format!(
                        "branch `{branch}` is merged into `{effective_target}`"
                    ))
                } else {
                    active(format!("until merged into `{effective_target}`"))
                }
            }
            LifetimePolicy::AgentExit => {
                match crate::lease::inspect_worktree_lease_readonly(&repo.git_common_dir, &wt.path)?
                {
                    Some((lease, true)) => active(format!(
                        "until agent `{}` (pid {}) exits",
                        lease.agent, lease.pid
                    )),
                    _ if rec.agent_choice_recorded => {
                        active("agent-exit (retained by exit choice)".into())
                    }
                    _ => expired("agent exited without an exit choice".into()),
                }
            }
            LifetimePolicy::DurationSecs(secs) => {
                let deadline = rec.created_at_epoch_secs.saturating_add(*secs);
                if now_epoch_secs >= deadline {
                    expired(format!("lifetime {policy} elapsed"))
                } else {
                    active(format!(
                        "until {}",
                        crate::display::format_utc_deadline(deadline)
                    ))
                }
            }
            LifetimePolicy::PrClosed { number } => {
                if env.offline {
                    return unknown("pr-closed (unknown while offline)".into());
                }
                let Some(n) = *number else {
                    return unknown("pr-closed (no review number recorded)".into());
                };
                let project;
                let provider = if let Some(p) = provider {
                    p
                } else {
                    let Ok(bound) = crate::ops_switch::review::bound_project(repo, env) else {
                        return unknown(format!(
                            "pr-closed (review #{n} unbound or untrusted forge origin)"
                        ));
                    };
                    project = bound;
                    &project
                };
                #[cfg(feature = "forge-http")]
                let owned_http = if http.is_none() {
                    let prefs = crate::config::load_user_prefs(env)?;
                    Some(
                        crate::forge::ConfiguredReqwestTransport::from_env_and_prefs(
                            env,
                            &prefs,
                            env.offline,
                        ),
                    )
                } else {
                    None
                };
                #[cfg(feature = "forge-http")]
                let http = http.or_else(|| owned_http.as_ref().map(|t| t as &dyn HttpTransport));
                match provider.review_state(n, false, cli, http) {
                    Ok(ReviewState::ClosedOrMerged) => {
                        expired(format!("review #{n} is closed or merged"))
                    }
                    Ok(ReviewState::Open) => active(format!("until review #{n} closes")),
                    Err(_) => unknown(format!("pr-closed (review #{n} status unknown)")),
                }
            }
        }
    })
}
