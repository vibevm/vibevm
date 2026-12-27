#![deny(unsafe_code)]
//! `vibe skill` — project package-declared skills into coding agents
//! (PROP-018 §2.6). Standalone mode's only v1 functionality: no LLM, so it
//! works whether or not an agent is driving vibevm.
//!
//! The `vibe-mcp` library owns inventory, selection, target filtering and
//! projection. This module is only the CLI parse/confirm/render adapter.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-018#vibe-skill");

use specmark::spec;
use std::path::Path;

use anyhow::Result;
use vibe_agent_projection::agents::Scope;
use vibe_agent_projection::pkgskill::{
    DeclaredSkillFilter, PackageSkillReport, UnresolvedReference, collect_declared_skills,
    prepare_declared_skill_projection,
};
use vibe_core::machine_json_path;

use crate::cli::{SkillArgs, SkillInstallArgs, SkillListArgs, SkillSubcommand, SkillUninstallArgs};
use crate::output;

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-018#vibe-skill")]
pub fn run(ctx: &output::Context, args: SkillArgs, offline: bool) -> Result<()> {
    match args.command {
        SkillSubcommand::Enable(sub) => activation::run(ctx, sub, Some(true), offline),
        SkillSubcommand::Disable(sub) => activation::run(ctx, sub, Some(false), offline),
        SkillSubcommand::Status(sub) => activation::run(ctx, sub, None, offline),
        SkillSubcommand::List(sub) => run_list(ctx, sub),
        SkillSubcommand::Install(sub) => run_install(ctx, sub, offline),
        SkillSubcommand::Uninstall(sub) => run_uninstall(ctx, sub, offline),
    }
}

fn resolve_scope(scope: &Option<String>) -> Result<Scope> {
    match scope {
        Some(s) => Scope::parse(s),
        None => Ok(Scope::Project),
    }
}

fn render(ctx: &output::Context, r: &PackageSkillReport) {
    let note = r
        .note
        .as_deref()
        .map(|n| format!(" ({n})"))
        .unwrap_or_default();
    let path = r.path.as_deref().unwrap_or("(no skill loader)");
    ctx.step(&format!(
        "{} {} → {} ({}) {}{note}",
        r.status, r.skill, r.agent, r.scope, path
    ));
}

fn emit_reports(
    ctx: &output::Context,
    command: &str,
    project_root: &Path,
    reports: &[PackageSkillReport],
    unresolved: Option<&[UnresolvedReference]>,
    consent: Option<&super::mcp::consent::Plan>,
) -> Result<()> {
    if ctx.is_json() {
        use vibe_wire::generated::skill_projection_report as wire;

        let report = wire::SkillProjectionReport {
            ok: true,
            command: command.into(),
            project: project_root.display().to_string(),
            count: reports.len().try_into()?,
            results: reports
                .iter()
                .map(|r| wire::SkillResult {
                    skill: r.skill.clone(),
                    agent: r.agent.clone(),
                    scope: r.scope.into(),
                    path: r.path.clone(),
                    status: r.status.into(),
                    note: r.note.clone(),
                })
                .collect(),
            unresolved_references: unresolved.map(|rows| {
                rows.iter()
                    .map(|r| wire::UnresolvedReference {
                        skill: r.skill.clone(),
                        file: r.file.clone(),
                        reference: r.reference.clone(),
                    })
                    .collect()
            }),
        };
        if let Some(plan) = consent {
            plan.emit(ctx, &report)?;
        } else {
            ctx.emit_json(&report)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// list
// ---------------------------------------------------------------------------

fn run_list(ctx: &output::Context, args: SkillListArgs) -> Result<()> {
    let project_root = super::resolve_project_root(&args.path)?;
    let skills = collect_declared_skills(&project_root)?;

    if ctx.is_json() {
        let entries: Vec<serde_json::Value> = skills
            .iter()
            .map(|s| {
                let source = s.decl.source.as_ref().map_or_else(
                    || machine_json_path(&s.source),
                    |embedded| format!("embedded:{embedded}/{}", machine_json_path(&s.decl.path)),
                );
                serde_json::json!({
                    "name": s.decl.name,
                    "package": s.provider.identity(),
                    "origin": s.origin,
                    "source": source,
                    "description": s.decl.description,
                    "agents": s.decl.agents,
                })
            })
            .collect();
        ctx.emit_json(&serde_json::json!({
            "ok": true,
            "command": "skill:list",
            "project": project_root.display().to_string(),
            "count": entries.len(),
            "skills": entries,
        }))?;
        return Ok(());
    }

    if skills.is_empty() {
        ctx.summary("(no skills declared by the project or installed packages)");
        return Ok(());
    }
    for s in &skills {
        let agents = if s.decl.agents.is_empty() {
            "all".to_string()
        } else {
            s.decl.agents.join(", ")
        };
        let desc = s
            .decl
            .description
            .as_deref()
            .map(|d| format!(" — {d}"))
            .unwrap_or_default();
        let source = s.decl.source.as_ref().map(|embedded| {
            format!(
                " · source embedded:{embedded}/{}",
                machine_json_path(&s.decl.path)
            )
        });
        ctx.step(&format!(
            "{} [{}] → agents: {}{}{desc}",
            s.decl.name,
            s.origin,
            agents,
            source.as_deref().unwrap_or("")
        ));
    }
    ctx.summary(&format!("{} skill(s) declared.", skills.len()));
    Ok(())
}

// ---------------------------------------------------------------------------
// install
// ---------------------------------------------------------------------------

fn run_install(ctx: &output::Context, args: SkillInstallArgs, offline: bool) -> Result<()> {
    let project_root = super::resolve_project_root(&args.path)?;
    let discard = args.replace_and_discard_local;
    let scope = resolve_scope(&args.scope)?;
    let filter =
        DeclaredSkillFilter::new(&args.skills, args.agent.as_deref()).with_offline(offline);
    let plan = prepare_declared_skill_projection(&project_root, &filter, scope)?;

    let unresolved = plan.unresolved_references()?;
    ctx.rule("skill install plan");
    let previews = plan.install_with_policy(discard, true)?;
    for r in &previews {
        render(ctx, r);
    }

    for r in &unresolved {
        ctx.step(&format!(
            "warning: skill {} ({}) references {}, which is not shipped",
            r.skill, r.file, r.reference
        ));
    }

    // A selected project projection creates new receipt-managed directories.
    // Never infer permission to replace existing files or write to user scope.
    let project_create = scope == Scope::Project
        && args.agent.is_some()
        && (args.scope.is_some() || !args.skills.is_empty());
    let consent = super::mcp::consent::Plan::new(
        "skill:install",
        serde_json::json!({"discard_local":discard,"snapshot":plan.consent_snapshot(false)?,"results":previews}),
    )?;
    consent.authorize(
        ctx,
        args.dry_run,
        args.apply.as_deref(),
        discard
            || previews.iter().any(|r| {
                r.status.starts_with("would-") && !(project_create && r.status == "would-create")
            }),
    )?;
    if args.dry_run {
        return emit_reports(
            ctx,
            "skill:install",
            &project_root,
            &previews,
            Some(&unresolved),
            Some(&consent),
        );
    }

    let plan = prepare_declared_skill_projection(&project_root, &filter, scope)?;
    let previews = plan.install_with_policy(discard, true)?;
    consent.revalidate(
        "skill:install",
        serde_json::json!({"discard_local":discard,"snapshot":plan.consent_snapshot(false)?,"results":previews}),
    )?;
    let results = plan.install_with_policy(discard, false)?;
    for r in &results {
        render(ctx, r);
    }
    ctx.summary(&format!("{} projection(s) processed.", results.len()));
    emit_reports(
        ctx,
        "skill:install",
        &project_root,
        &results,
        Some(&unresolved),
        args.apply.as_ref().map(|_| &consent),
    )
}

// ---------------------------------------------------------------------------
// uninstall
// ---------------------------------------------------------------------------

fn run_uninstall(ctx: &output::Context, args: SkillUninstallArgs, offline: bool) -> Result<()> {
    if !args.skills.is_empty() {
        vibe_agent_projection::skills::validate_uninstall(&args.skills)?;
    }
    let project_root = super::resolve_project_root(&args.path)?;
    let scope = resolve_scope(&args.scope)?;
    let filter =
        DeclaredSkillFilter::new(&args.skills, args.agent.as_deref()).with_offline(offline);
    let plan = prepare_declared_skill_projection(&project_root, &filter, scope)?;

    ctx.rule("skill uninstall plan");
    if !args.skills.is_empty() {
        plan.validate_uninstall_selection(&args.skills)?;
    }
    let previews = plan.uninstall(true)?;
    for r in &previews {
        render(ctx, r);
    }

    let consent = super::mcp::consent::Plan::new(
        "skill:uninstall",
        serde_json::json!({"snapshot":plan.consent_snapshot(true)?,"results":previews}),
    )?;
    consent.authorize(
        ctx,
        args.dry_run,
        args.apply.as_deref(),
        // Project uninstall validates every target against its ownership receipt.
        !(scope == Scope::Project && args.scope.is_some() && args.agent.is_some())
            && previews.iter().any(|r| r.status.starts_with("would-")),
    )?;
    if args.dry_run {
        return emit_reports(
            ctx,
            "skill:uninstall",
            &project_root,
            &previews,
            None,
            Some(&consent),
        );
    }

    let plan = prepare_declared_skill_projection(&project_root, &filter, scope)?;
    if !args.skills.is_empty() {
        plan.validate_uninstall_selection(&args.skills)?;
    }
    let previews = plan.uninstall(true)?;
    consent.revalidate(
        "skill:uninstall",
        serde_json::json!({"snapshot":plan.consent_snapshot(true)?,"results":previews}),
    )?;
    let results = plan.uninstall(false)?;
    for r in &results {
        render(ctx, r);
    }
    ctx.summary(&format!("{} removal(s) processed.", results.len()));
    emit_reports(
        ctx,
        "skill:uninstall",
        &project_root,
        &results,
        None,
        args.apply.as_ref().map(|_| &consent),
    )
}

mod activation;
#[allow(dead_code)]
pub(crate) mod archive;
