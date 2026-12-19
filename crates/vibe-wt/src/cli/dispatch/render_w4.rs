#![deny(unsafe_code)]
use super::render_w1::format_bytes;
use super::*;
use crate::{
    cli::{ResourcesArgs, ResourcesSubcommand, SleepArgs, WakeArgs},
    hooks::resources::*,
};
pub(super) fn lifecycle(s: &crate::StatusReport) {
    if let Some(l) = &s.lifetime {
        if l.policy == "manual" {
            println!("Lifetime:   {}", safe_text(&l.detail));
        } else {
            let label = match l.policy.as_str() {
                "merged" | "agent-exit" => format!("until {}", l.policy),
                p if p.starts_with("pr-closed") => format!("until {}", safe_text(p)),
                other => safe_text(other),
            };
            if l.state == "expired" && l.detail == format!("lifetime {} elapsed", l.policy) {
                println!("Lifetime:   {label} — expired");
            } else if l.state == "active" && l.policy == "merged" && l.detail.starts_with("until ")
            {
                println!("Lifetime:   {} — active", safe_text(&l.detail));
            } else {
                println!(
                    "Lifetime:   {label} — {}: {}",
                    safe_text(&l.state),
                    safe_text(&l.detail)
                );
            }
        }
    }
    if s.sleeping {
        println!(
            "Sleep:      sleeping ({} reclaimed)",
            format_bytes(s.sleep_reclaimed_bytes)
        )
    } else {
        println!(
            "Sleep:      awake ({} reclaimable)",
            format_bytes(s.sleep_reclaimable_bytes)
        )
    }
    if let Some(b) = &s.build_owner {
        match (b.kind, b.wrapper.as_deref()) {
            (crate::ops_inspect::BuildOwnerKind::None, Some(w)) => println!(
                "Build:      default local target (wrapper: {})",
                safe_text(w)
            ),
            (crate::ops_inspect::BuildOwnerKind::None, None) => println!("Build:      none"),
            (_, Some(w)) => println!(
                "Build:      {} (wrapper: {})",
                safe_text(&b.label),
                safe_text(w)
            ),
            (_, None) => println!("Build:      {}", safe_text(&b.label)),
        }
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
pub(super) fn prune(
    r: &crate::ops_remove::PruneReport,
    env: &WtEnv,
    p: DisplayPolicy,
    footer: bool,
) -> WtResult<()> {
    if let Some(h) = crate::display::human(p) {
        terminal::prune(h, r, None, footer);
        return Ok(());
    }
    out(r, p, || {
        use crate::display::count_noun;
        let mut parts = vec![
            count_noun(r.candidates.len(), "candidate", "candidates"),
            format!("{} skipped", r.skipped.len()),
        ];
        if !r.reclaimed_orphan_slots.is_empty() {
            parts.push(format!(
                "{} reclaimed",
                count_noun(
                    r.reclaimed_orphan_slots.len(),
                    "orphan slot",
                    "orphan slots"
                )
            ));
        }
        if r.dead_agent_leases_reaped > 0 {
            parts.push(format!(
                "{} reaped",
                count_noun(r.dead_agent_leases_reaped, "dead lease", "dead leases")
            ));
        }
        println!(
            "Prune ({}): {}",
            if r.dry_run { "dry-run" } else { "applied" },
            parts.join(", ")
        );
        prune_rows(r, env, "");
        if !r.dry_run && footer && r.candidates.iter().any(|c| c.undo_id.is_some()) {
            println!("Undo: vwt undo");
        }
    })
}
fn prune_rows(r: &crate::ops_remove::PruneReport, env: &WtEnv, indent: &str) {
    let retention_label = match crate::config::load_user_prefs(env)
        .map(|u| u.trash_retention_secs)
        .unwrap_or(86_400)
    {
        0 => "purged immediately".to_owned(),
        s if s % 86_400 == 0 && s != 86_400 => format!("in trash for {}d", s / 86_400),
        s if s % 3_600 == 0 => format!("in trash for {}h", s / 3_600),
        s if s % 60 == 0 => format!("in trash for {}m", s / 60),
        s => format!("in trash for {s}s"),
    };
    for c in &r.candidates {
        if r.dry_run {
            println!("{indent}Would remove {}", safe_text(&c.branch));
            planned_indented(&c.planned_resources, indent);
        } else {
            println!(
                "{indent}Removed {} ({retention_label})",
                safe_text(&c.branch)
            );
        }
    }
    for s in &r.skipped {
        let label = s
            .branch
            .as_deref()
            .map(safe_text)
            .unwrap_or_else(|| safe_text(&s.worktree_path.to_string_lossy()));
        if let Some(cmd) = &s.remedy {
            println!(
                "{indent}Skipped {label}: {}; {}",
                safe_text(&s.reason),
                safe_text(cmd)
            );
        } else {
            println!("{indent}Skipped {label}: {}", safe_text(&s.reason));
        }
    }
}
pub(super) fn prune_with_branches(
    r: &crate::ops_remove::PruneReport,
    branches: &crate::PruneBranchesReport,
    env: &WtEnv,
    p: DisplayPolicy,
    footer: bool,
) -> WtResult<()> {
    if p == DisplayPolicy::Json {
        let mut value = report_value(r)?;
        value["branches"] = report_value(branches)?;
        return print_json(&value);
    }
    if p == DisplayPolicy::Quiet {
        return Ok(());
    }
    if let Some(h) = crate::display::human(p) {
        terminal::prune(h, r, Some(branches), footer);
        return Ok(());
    }
    let action = if r.dry_run { "to prune" } else { "pruned" };
    println!(
        "Worktrees: {} {action}, {} skipped",
        r.candidates.len(),
        r.skipped.len()
    );
    prune_rows(r, env, "  ");
    println!(
        "\nBranches: {} {action}, {} skipped",
        branches.pruned.len(),
        branches.skipped.len()
    );
    for b in &branches.pruned {
        println!(
            "  {} {} (integrated into {})",
            if b.removed { "Pruned" } else { "Would prune" },
            safe_text(&b.branch),
            safe_text(&b.target)
        );
    }
    for b in &branches.skipped {
        println!(
            "  Skipped {}: {}",
            safe_text(&b.branch),
            safe_text(&b.reason)
        );
    }
    if !r.dry_run
        && footer
        && (r.candidates.iter().any(|c| c.removed) || branches.pruned.iter().any(|b| b.removed))
    {
        println!("Undo: vwt undo");
    }
    Ok(())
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
            "{} {} ({})",
            if r.already_sleeping {
                "Already sleeping"
            } else if r.dry_run {
                "Would sleep"
            } else {
                "Slept"
            },
            safe_text(&r.worktree_path.to_string_lossy()),
            format_bytes(r.reclaimed_bytes)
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
    verbose: bool,
    p: DisplayPolicy,
) -> WtResult<()> {
    match c.action {
        ResourcesSubcommand::Recreate { target, dry_run } => {
            let r = crate::run_resources_recreate(
                cwd,
                env,
                target.as_deref(),
                dry_run,
                yes,
                tty,
                matches!(p, DisplayPolicy::Json | DisplayPolicy::Quiet),
            )?;
            out(&r, p, || {
                planned(&r.planned_down);
                planned(&r.planned_up);
                println!(
                    "{} resources at {}",
                    if dry_run {
                        "Would recreate"
                    } else {
                        "Recreated"
                    },
                    safe_text(&r.worktree_path.display().to_string())
                );
            })
        }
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
                    let state: String = match &d.state {
                        Up => "up".into(),
                        Down {
                            exit_code: Some(code),
                            ..
                        } => format!("down (exit {code})"),
                        Down {
                            exit_code: None, ..
                        } => "down".into(),
                        Unchecked => "no check configured".into(),
                        Unapproved => "check not approved (run `vwt hooks approve`)".into(),
                        RenderError { .. } => "render error".into(),
                    };
                    println!("{}: {state}", safe_text(&d.name));
                }
                for u in &r.unreleased {
                    let sel = if !u.name.is_empty()
                        && u.name.parse::<u32>().is_err()
                        && !u.name.starts_with("slot:")
                        && r.unreleased.iter().filter(|x| x.name == u.name).count() == 1
                        && !r.unreleased.iter().any(|x| x.id == u.name)
                    {
                        crate::ops_inspect::quote_arg_str(&u.name)
                    } else if let Some(s) = u.slot
                        && r.unreleased.iter().filter(|x| x.slot == Some(s)).count() == 1
                        && !r
                            .unreleased
                            .iter()
                            .any(|x| x.id == format!("slot:{s}") || x.name == format!("slot:{s}"))
                    {
                        format!("slot:{s}")
                    } else {
                        crate::ops_inspect::quote_arg_str(&u.id)
                    };
                    let clean = crate::display::sanitize_legacy_exit_text(&u.error_detail);
                    let why: String = if clean.contains("(terminated by signal)") {
                        "down failed (terminated by signal)".into()
                    } else if let Some(code) = u.exit_code {
                        format!("down failed (exit {code})")
                    } else if let Some(i) = clean.find("(exit ")
                        && let Some(j) = clean[i..].find(')')
                    {
                        format!("down failed {}", &clean[i..=i + j])
                    } else if u.rendered_down.is_none() {
                        "down template render failed".into()
                    } else {
                        "down failed (terminated by signal)".into()
                    };
                    let slot = u.slot.map(|s| format!(" (slot {s})")).unwrap_or_default();
                    let arrow = if p == DisplayPolicy::Rich {
                        "→"
                    } else {
                        "->"
                    };
                    println!(
                        "{}{slot}: {why} {arrow} vwt resources down {sel}",
                        safe_text(&u.name)
                    );
                    if verbose {
                        println!("  id: {} | detail: {}", safe_text(&u.id), safe_text(&clean));
                    }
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

pub(super) fn init_preview(
    cwd: &Path,
    env: &WtEnv,
    c: crate::cli::InitArgs,
    yes: bool,
    policy: DisplayPolicy,
    ready: Option<&ReadyCallback<'_>>,
) -> WtResult<()> {
    let r = InitOptions {
        dry_run: true,
        link_mode: c.link_mode.map(Into::into),
        from: if ready.is_some() {
            c.from.map(|p| cwd.join(p))
        } else {
            c.from
        },
        yes,
        is_tty: false,
    }
    .run_with_force(cwd, env, policy, c.force)?;
    if let Some(f) = ready {
        if !matches!(policy, DisplayPolicy::Json | DisplayPolicy::Quiet) {
            planned(&r.planned_resources);
        }
        return f(
            r.hydrated_from.as_deref(),
            None,
            c.link_mode,
            &report_value(&r)?,
        );
    }
    match policy {
        DisplayPolicy::Json => print_json(&r),
        DisplayPolicy::Quiet => Ok(()),
        _ => {
            planned(&r.planned_resources);
            println!(
                "{}",
                safe_text(&format!(
                    "Would initialize {} (slot {})",
                    r.worktree_path.display(),
                    r.slot
                ))
            );
            Ok(())
        }
    }
}

fn planned_indented(v: &[PlannedResourceCommand], indent: &str) {
    for c in v {
        println!(
            "{indent}Resource {} {}: {}",
            safe_text(&c.name),
            safe_text(&c.phase),
            safe_text(&c.rendered)
        );
    }
}
