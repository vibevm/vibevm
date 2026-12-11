//! Complete process-mode onboarding only after ordinary install has made its lock durable.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE");

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use vibe_agent_projection::{
    agents::{Agent, Scope},
    pkgskill::{
        DeclaredSkillFilter, PROJECT_SKILL_PREFIX, collect_declared_skills,
        prepare_declared_skill_projection, reconcile_vanished_project_skill_bindings,
    },
};
use vibe_core::{
    PackageKind,
    manifest::{Lockfile, Manifest, ProcessMode},
};
use vibe_safefs::Project;
use vibe_workspace::{Workspace, bootstrap};

use super::{InstallDisposition, InstallRun, confirm::ConfirmationScope};
use crate::{cli::InstallArgs, output};

pub(crate) fn run_direct_from_flow(
    ctx: &output::Context,
    args: InstallArgs,
    embedded: Option<PathBuf>,
    offline: bool,
) -> Result<()> {
    super::direct::run_with_scope(
        ctx,
        args,
        embedded,
        offline,
        ConfirmationScope::Project,
        false,
    )
}

pub(super) fn after_install(
    run: InstallRun,
    root: &Path,
    enabled: bool,
    offline: bool,
) -> Result<InstallRun> {
    if !enabled || matches!(run.disposition, InstallDisposition::Parked) || run.parked.is_some() {
        return Ok(run);
    }
    let selected = Workspace::discover_selected(root)?;
    if !selected
        .workspace
        .root_manifest
        .project
        .as_ref()
        .and_then(|p| p.process_mode)
        .is_some_and(|mode| {
            matches!(
                mode,
                ProcessMode::VibeSdd | ProcessMode::OpenSpec | ProcessMode::SpecKit
            )
        })
    {
        return Ok(run);
    }
    let ws = &selected.workspace;
    let lock = Lockfile::read(ws.lockfile_path())?;
    let project = Project::open(root)?;
    let workspace = Project::open(&ws.root)?;
    let mut providers = Vec::new();
    for pkg in lock
        .packages
        .iter()
        .filter(|pkg| pkg.group.as_str() == "org.vibevm.sdd")
    {
        let slot = vibe_workspace::vibedeps::slot_rel_path(&pkg.group, &pkg.name, &pkg.version);
        let manifest = Manifest::read(ws.root.join(&slot).join(Manifest::FILENAME))?;
        let coordinate = format!("{}/{}", pkg.group, pkg.name);
        if pkg.kind == PackageKind::Flow
            && manifest
                .bootstrap
                .as_ref()
                .is_some_and(|b| !b.files.is_empty())
        {
            // Preflight every source and target (including aliases) before publishing any file.
            let report = bootstrap::preview(&selected, &coordinate)?;
            let source = workspace.dir(&slot.split('/').collect::<Vec<_>>(), false)?;
            for row in report.files.into_iter().filter(|row| row.state == "create") {
                let bytes = workspace
                    .read_source_bytes_in(&source, &row.source)?
                    .context("bootstrap source disappeared")?;
                let parts: Vec<_> = row.target.split('/').collect();
                let (name, dirs) = parts.split_last().context("empty bootstrap target")?;
                let parent = project.dir(dirs, true)?;
                project
                    .publish_new_in(&parent, name, &bytes)
                    .map_err(vibe_safefs::PublishError::into_report)?;
            }
        }
        if !manifest.skills.is_empty() {
            providers.push(coordinate);
        }
    }
    if !providers.is_empty() {
        // Reconciliation is project-wide. Keep live bindings from every provider,
        // including those not selected for automatic onboarding.
        let desired = collect_declared_skills(root)?
            .into_iter()
            .map(|skill| {
                format!(
                    "{PROJECT_SKILL_PREFIX}{}/{}",
                    skill.provider.identity(),
                    skill.decl.name
                )
            })
            .collect();
        reconcile_vanished_project_skill_bindings(root, &desired)?;
        let mut agents = vec![Agent::ClaudeCode, Agent::Codex];
        for (dir, agent) in [
            (".opencode", Agent::OpenCode),
            (".qwen", Agent::QwenCode),
            (".pi", Agent::Pi),
        ] {
            if root.join(dir).is_dir() {
                agents.push(agent);
            }
        }
        for provider in providers {
            for agent in &agents {
                let filter = DeclaredSkillFilter::new(&[], Some(agent.as_str()))
                    .with_provider(&provider)
                    .with_offline(offline);
                prepare_declared_skill_projection(root, &filter, Scope::Project)?.install(false)?;
            }
        }
    }
    Ok(run)
}
