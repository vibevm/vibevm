//! `vibe mcp upgrade` — refresh stale MCP blocks and SKILL.md files in
//! place (PROP-015 §2.7). Split out of the mcp god-file (§7.3d).

use super::*;
use crate::output::language::Glyph;
use vibe_agent_projection::activation::BuiltinAdoption;

// ---------------------------------------------------------------------------
// upgrade — scan known places + refresh stale to current template
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct UpgradeReport {
    ok: bool,
    command: &'static str,
    project: Option<String>,
    scope: &'static str,
    what: &'static str,
    /// Per-(agent, scope) MCP-config check + refresh outcomes.
    /// Includes `not-installed` rows for places we scanned but found
    /// no vibevm-entry (upgrade does not create new installations).
    results: Vec<AgentInstallReport>,
    /// Per-(agent, scope) skill check + refresh outcomes.
    skill_results: Vec<SkillInstallReport>,
    dry_run: bool,
}

pub(super) fn run_upgrade(ctx: &output::Context, args: McpUpgradeArgs) -> Result<()> {
    let scope = if let Some(s) = &args.scope {
        Scope::parse(s)?
    } else {
        Scope::Both
    };
    // What to scan — same axes as install. config-only / skill-only
    // map onto Mcp / Skill; default is Both.
    let what = if args.config_only {
        What::Mcp
    } else if args.skill_only {
        What::Skill
    } else {
        What::Both
    };

    let project_root: Option<PathBuf> = args
        .path
        .canonicalize()
        .ok()
        .map(crate::commands::init::strip_unc_public)
        .filter(|p| p.join(Manifest::FILENAME).exists());

    // If scope == Project but project_root is None — error fast.
    if scope == Scope::Project && project_root.is_none() {
        bail!(
            "no `vibe.toml` in `{}`; upgrade with --scope project requires a project. \
             Pass `--scope user` to refresh user-level installs only.",
            args.path.display()
        );
    }

    let agents: Vec<Agent> = if let Some(filter) = &args.agent {
        Agent::parse_filter(filter)?
    } else {
        Agent::ALL
            .iter()
            .copied()
            .filter(|agent| {
                *agent != Agent::Hermes || ctx.agent_user_dirs.native.contains_key(agent)
            })
            .collect()
    };

    // Two-pass walk + apply-confirm. Same shape as run_install
    // (above) — preview first, ask confirm, then real apply only
    // when the operator approves AND the original invocation is
    // not `--dry-run`.
    let (preview_results, preview_skill) =
        walk_upgrade(ctx, &agents, scope, project_root.as_deref(), what, true)?;
    let needs_change = preview_results
        .iter()
        .any(|r| matches!(r.status, "would-update" | "would-adopt"))
        || preview_skill
            .iter()
            .any(|r| matches!(r.status, "would-update" | "would-adopt"));

    if !args.dry_run && needs_change {
        // Confirm only on real TTY without a skip-flag (see the
        // matching block in `run_install` for the rationale —
        // non-TTY scripts pre-date the confirm prompt and must
        // continue to work without `--yes`).
        let approved =
            if ctx.legacy_json_consent(args.yes, "vibe mcp upgrade") || !console::user_attended() {
                true
            } else {
                print_upgrade_results(ctx, true, &preview_results, &preview_skill);
                let stale = preview_results
                    .iter()
                    .filter(|r| matches!(r.status, "would-update" | "would-adopt"))
                    .count()
                    + preview_skill
                        .iter()
                        .filter(|r| matches!(r.status, "would-update" | "would-adopt"))
                        .count();
                crate::output::prompts::confirm(
                    &format!(
                        "Refresh {stale} stale entr{}?",
                        if stale == 1 { "y" } else { "ies" }
                    ),
                    false,
                )
                .context("reading user confirmation")?
            };
        if !approved {
            return Err(InstallError::UserDeclined.into());
        }
    }

    let (results, skill_results) = if args.dry_run || !needs_change {
        (preview_results, preview_skill)
    } else {
        walk_upgrade(ctx, &agents, scope, project_root.as_deref(), what, false)?
    };

    let report = UpgradeReport {
        ok: true,
        command: "mcp:upgrade",
        project: project_root.as_ref().map(|p| p.display().to_string()),
        scope: scope.as_str(),
        what: what.as_str(),
        results: results.clone(),
        skill_results: skill_results.clone(),
        dry_run: args.dry_run,
    };

    if ctx.is_json() {
        ctx.emit_json(&report)?;
        return Ok(());
    }
    if ctx.is_quiet() {
        let stale = results
            .iter()
            .filter(|r| {
                matches!(
                    r.status,
                    "would-update" | "updated" | "would-adopt" | "adopted"
                )
            })
            .count()
            + skill_results
                .iter()
                .filter(|r| {
                    matches!(
                        r.status,
                        "would-update" | "updated" | "would-adopt" | "adopted"
                    )
                })
                .count();
        let verb = if args.dry_run {
            "previewed"
        } else {
            "refreshed"
        };
        ctx.summary(&format!(
            "vibe mcp upgrade: {stale} stale entr{} {verb}",
            if stale == 1 { "y" } else { "ies" }
        ));
        return Ok(());
    }

    print_upgrade_results(ctx, args.dry_run, &results, &skill_results);
    Ok(())
}

/// Per-(agent × scope) upgrade walker. Same role as `walk_install`
/// for the install path: invoked twice from `run_upgrade` (once
/// dry-run for the plan, once real for the apply) so the operator's
/// `--yes` / `--unattended` / `--auto` / `--json` actually gate a
/// confirmation prompt.
fn walk_upgrade(
    ctx: &output::Context,
    agents: &[Agent],
    scope: Scope,
    project_root: Option<&Path>,
    what: What,
    dry_run: bool,
) -> Result<(Vec<AgentInstallReport>, Vec<SkillInstallReport>)> {
    let mut results: Vec<AgentInstallReport> = Vec::new();
    let mut skill_results: Vec<SkillInstallReport> = Vec::new();
    for agent in agents {
        for concrete_scope in scope.expand() {
            if concrete_scope == Scope::Project && project_root.is_none() {
                continue;
            }
            if what.includes_mcp() {
                let path = agent.config_path_with_dirs(
                    concrete_scope,
                    project_root,
                    &ctx.agent_user_dirs,
                )?;
                if let Some(path) = path {
                    let outcome = upgrade_mcp_entry(*agent, concrete_scope, &path, dry_run)?;
                    results.push(outcome);
                }
            }
            if what.includes_skill() {
                let outcome = upgrade_skill(ctx, *agent, concrete_scope, project_root, dry_run)?;
                if let Some(o) = outcome {
                    skill_results.push(o);
                }
            }
        }
    }
    Ok((results, skill_results))
}

/// One-place upgrade probe + apply for an MCP-config block.
fn upgrade_mcp_entry(
    agent: Agent,
    scope: Scope,
    config_path: &Path,
    dry_run: bool,
) -> Result<AgentInstallReport> {
    // If the config file does not exist OR the vibevm block is absent,
    // upgrade is a no-op. We report `not-installed` rather than
    // creating it (that would be `install`'s job).
    let payload = agent.build_mcp_entry();
    let owned = package_registration::registration_status(
        agent,
        scope,
        config_path,
        &package_registration::builtin_server(),
    )?;
    if !owned.desired_enabled {
        return package_registration::register_builtin(
            agent,
            scope,
            config_path,
            &payload,
            dry_run,
        );
    }
    if !config_path.exists() {
        return Ok(AgentInstallReport {
            agent: agent.as_str().to_string(),
            scope: scope.as_str(),
            config_path: machine_json_path(config_path),
            status: "not-installed",
            note: Some("config file does not exist; use `vibe mcp install` to create".into()),
        });
    }
    let section = agent.mcp_section_key();
    let has_vibevm_block = match (&payload, agent.config_format()) {
        (ConfigPayload::Json(_), ConfigFormat::Json) => read_json(config_path)?
            .get(section)
            .and_then(|v| v.get(SERVER_NAME))
            .is_some(),
        (ConfigPayload::Yaml(_), ConfigFormat::Yaml) => {
            package_registration::current_entry(agent, config_path, SERVER_NAME)?.is_some()
        }
        (ConfigPayload::Toml(_), ConfigFormat::Toml) => read_toml(config_path)?
            .get(section)
            .and_then(|v| v.as_table())
            .and_then(|t| t.get(SERVER_NAME))
            .is_some(),
        _ => bail!(
            "internal: agent `{}` config_format/payload mismatch",
            agent.as_str()
        ),
    };
    if !has_vibevm_block {
        return Ok(AgentInstallReport {
            agent: agent.as_str().to_string(),
            scope: scope.as_str(),
            config_path: machine_json_path(config_path),
            status: "not-installed",
            note: Some(format!(
                "no `{SERVER_NAME}` entry in {section}; use `vibe mcp install` to create"
            )),
        });
    }
    // vibevm block present — refresh the receipt-owned entry. Upgrade is
    // an explicit command for vibe's own entries, so a byte-canonical
    // unreceipted entry an older vibe wrote is adopted; a stale one is
    // reported per row as `unmanaged` (with the `--force` hint) instead of
    // aborting the scan of every other place.
    match package_registration::register_builtin_explicit(
        agent,
        scope,
        config_path,
        &payload,
        BuiltinAdoption::explicit("vibe mcp upgrade"),
        dry_run,
    ) {
        Err(error) if is_unreceipted_builtin_refusal(&error) => Ok(AgentInstallReport {
            agent: agent.as_str().to_string(),
            scope: scope.as_str(),
            config_path: machine_json_path(config_path),
            status: "unmanaged",
            note: Some(package_registration::UNRECEIPTED_HINT.into()),
        }),
        outcome => outcome,
    }
}

/// One-place upgrade probe + apply for a SKILL.md file.
fn upgrade_skill(
    ctx: &output::Context,
    agent: Agent,
    scope: Scope,
    project_root: Option<&Path>,
    dry_run: bool,
) -> Result<Option<SkillInstallReport>> {
    let Some(path) = agent.skill_path_with_dirs(scope, project_root, &ctx.agent_user_dirs)? else {
        // Agent does not load skills, or scope has no surface — skip
        // the row entirely (don't pollute the upgrade plan with rows
        // for agents that have no skill loader).
        return Ok(None);
    };
    let activation = vibe_agent_projection::pkgskill::managed_skill_status_with_dirs(
        agent,
        scope,
        project_root,
        "org.vibevm.core/vibevm",
        "vibevm",
        &ctx.agent_user_dirs,
    )?;
    if !activation.desired_enabled {
        return vibe_mcp::install::refresh_skill_with_dirs(
            agent,
            scope,
            project_root,
            dry_run,
            &ctx.agent_user_dirs,
        )
        .map(Some);
    }
    if !path.exists() {
        return Ok(Some(SkillInstallReport {
            agent: agent.as_str().to_string(),
            scope: scope.as_str(),
            path: Some(machine_json_path(&path)),
            status: "not-installed",
            note: Some("SKILL.md does not exist; use `vibe mcp install` to create".into()),
        }));
    }
    // Explicit refresh: receipt-owned bytes are reconciled to the current
    // template, byte-canonical legacy bytes are adopted, and a stale
    // unreceipted SKILL.md is reported `unmanaged` with the `--force` hint.
    match vibe_mcp::install::install_skill_adopting_with_dirs(
        agent,
        scope,
        project_root,
        BuiltinAdoption::explicit("vibe mcp upgrade"),
        dry_run,
        &ctx.agent_user_dirs,
    ) {
        Ok(outcome) => Ok(Some(outcome)),
        Err(error) if is_unreceipted_builtin_refusal(&error) => {
            unreceipted_skill_row(ctx, agent, scope, project_root, "unmanaged").map(Some)
        }
        Err(error) => Err(error),
    }
}

fn print_upgrade_results(
    ctx: &output::Context,
    dry_run: bool,
    results: &[AgentInstallReport],
    skill_results: &[SkillInstallReport],
) {
    for r in results {
        let prefix = match r.status {
            "unchanged" => Glyph::Done.text(),
            "would-update" | "updated" => {
                if dry_run {
                    "would"
                } else {
                    "updated"
                }
            }
            "not-installed" => "·",
            other => other,
        };
        let note = r
            .note
            .as_deref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        ctx.step(&format!(
            "{} mcp     {} ({}) → {}{note}",
            prefix, r.agent, r.scope, r.config_path
        ));
    }
    for r in skill_results {
        let prefix = match r.status {
            "unchanged" => Glyph::Done.text(),
            "would-update" | "updated" => {
                if dry_run {
                    "would"
                } else {
                    "updated"
                }
            }
            "not-installed" => "·",
            other => other,
        };
        let note = r
            .note
            .as_deref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        let path_str = r.path.as_deref().unwrap_or("(no skill loader)");
        ctx.step(&format!(
            "{} skill   {} ({}) → {}{note}",
            prefix, r.agent, r.scope, path_str
        ));
    }
}
