#![deny(unsafe_code)]
use super::*;
use crate::{
    cli::{ResourcesArgs, ResourcesSubcommand, SleepArgs, WakeArgs},
    hooks::resources::*,
};
pub(super) fn lifecycle(s: &crate::StatusReport) {
    if let Some(l) = &s.lifetime {
        println!(
            "Lifetime:   {} ({}: {})",
            safe_text(&l.policy),
            l.state,
            safe_text(&l.detail)
        )
    }
    if s.sleeping {
        println!(
            "Sleep:      sleeping ({} B reclaimed)",
            s.sleep_reclaimed_bytes
        )
    } else {
        println!(
            "Sleep:      awake ({} B reclaimable)",
            s.sleep_reclaimable_bytes
        )
    }
    if let Some(b) = &s.build_owner {
        println!("Build:      {}", safe_text(&b.label))
    }
    let n = s.unreleased_resources_count;
    if n > 0 {
        println!(
            "Resources:  {n} unreleased resource{} (run `vwt resources status`)",
            if n == 1 { "" } else { "s" }
        )
    }
}
pub(super) fn planned(v: &[PlannedResourceCommand]) {
    for c in v {
        println!(
            "Resource {} {}: {}",
            safe_text(&c.name),
            safe_text(&c.phase),
            safe_text(&c.rendered)
        )
    }
}
fn out<T: Serialize>(r: &T, p: DisplayPolicy, f: impl FnOnce()) -> WtResult<()> {
    match p {
        DisplayPolicy::Json => print_json(r),
        DisplayPolicy::Quiet => Ok(()),
        _ => {
            f();
            Ok(())
        }
    }
}
pub(super) fn prune(r: &crate::ops_remove::PruneReport, p: DisplayPolicy) -> WtResult<()> {
    out(r, p, || {
        use crate::display::count_noun;
        println!(
            "Prune ({}): {}, {} skipped, {} reclaimed, {} reaped",
            if r.dry_run { "dry-run" } else { "applied" },
            count_noun(r.candidates.len(), "candidate", "candidates"),
            r.skipped.len(),
            count_noun(
                r.reclaimed_orphan_slots.len(),
                "orphan slot",
                "orphan slots"
            ),
            count_noun(r.dead_agent_leases_reaped, "dead lease", "dead leases")
        );
        for c in &r.candidates {
            println!(
                "{} {}",
                if r.dry_run { "Would remove" } else { "Removed" },
                safe_text(&c.branch)
            );
            if r.dry_run {
                planned(&c.planned_resources)
            }
        }
        for s in &r.skipped {
            if let Some(cmd) = &s.remedy {
                println!(
                    "{}: {}; {}",
                    safe_text(&s.worktree_path.to_string_lossy()),
                    safe_text(&s.reason),
                    safe_text(cmd)
                )
            }
        }
    })
}
pub(super) fn sleep(cwd: &Path, env: &WtEnv, c: SleepArgs, p: DisplayPolicy) -> WtResult<()> {
    let r = crate::ops_sleep::run_sleep(
        cwd,
        env,
        &crate::ops_sleep::SleepOptions {
            target: c.target,
            dry_run: c.dry_run,
        },
    )?;
    out(&r, p, || {
        println!(
            "{} {} ({} B)",
            if r.already_sleeping {
                "Already sleeping"
            } else if r.dry_run {
                "Would sleep"
            } else {
                "Slept"
            },
            safe_text(&r.worktree_path.to_string_lossy()),
            r.reclaimed_bytes
        );
        if let Some(w) = &r.eviction_warning {
            eprintln!("{}", safe_text(w))
        }
    })
}
pub(super) fn wake(cwd: &Path, env: &WtEnv, c: WakeArgs, p: DisplayPolicy) -> WtResult<()> {
    let r = crate::ops_sleep::run_wake(cwd, env, c.target.as_deref())?;
    out(&r, p, || {
        println!(
            "{} {}",
            if r.was_sleeping {
                "Woke"
            } else {
                "Already awake"
            },
            safe_text(&r.worktree_path.to_string_lossy())
        )
    })
}
pub(super) fn resources(
    cwd: &Path,
    env: &WtEnv,
    c: ResourcesArgs,
    yes: bool,
    tty: bool,
    p: DisplayPolicy,
) -> WtResult<()> {
    match c.action {
        ResourcesSubcommand::Status { target } => {
            let r = run_resources_status(cwd, env, target.as_deref())?;
            out(&r, p, || {
                println!(
                    "{} declared, {} unreleased",
                    r.declared.len(),
                    r.unreleased.len()
                );
                for d in &r.declared {
                    use ResourceHealthState::*;
                    println!(
                        "{}: {}",
                        safe_text(&d.name),
                        match &d.state {
                            Up => "up",
                            Down { .. } => "down",
                            Unchecked => "unchecked",
                            Unapproved => "unapproved",
                            RenderError { .. } => "render error",
                        }
                    )
                }
                for u in &r.unreleased {
                    println!(
                        "{}: {} (vwt resources down {})",
                        safe_text(&u.name),
                        safe_text(&crate::display::sanitize_legacy_exit_text(&u.error_detail)),
                        safe_text(&u.id)
                    )
                }
            })
        }
        ResourcesSubcommand::Down { selector } => {
            let r = run_resources_down_retry(
                cwd,
                env,
                &selector,
                yes,
                tty,
                matches!(p, DisplayPolicy::Json | DisplayPolicy::Quiet),
            )?;
            out(&r, p, || println!("Released {}", safe_text(&r.name)))
        }
    }
}
