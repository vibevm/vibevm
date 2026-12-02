//! vibe install --plan-only --boot-delta: the candidate closure installed into a throwaway copy of the workspace, and the watched boot lanes compared.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#BOOT-DELTA-PREVIEW");

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use specmark::spec;
use vibe_wire::generated::install::e2::plan::BootDeltaRow;

use crate::{cli::InstallArgs, output};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#BOOT-DELTA-PREVIEW")]
pub(super) fn measure(
    ctx: &output::Context,
    args: &InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
) -> Result<Vec<BootDeltaRow>> {
    let root = super::resolve_project_root(&args.path)?;
    let workspace_root = vibe_workspace::strip_unc_prefix(
        vibe_workspace::Workspace::discover(&root)
            .context("discovering the workspace for the boot delta")?
            .root,
    );
    let member = root.strip_prefix(&workspace_root).with_context(|| {
        format!(
            "the project `{}` is not inside its workspace root `{}`",
            root.display(),
            workspace_root.display()
        )
    })?;
    let before = super::lane_sizes(&workspace_root);
    let scratch = tempfile::Builder::new()
        .prefix("vibe-boot-delta-")
        .tempdir()
        .context("creating the boot delta scratch directory")?;
    let scratch_path = scratch.path().to_path_buf();
    let copy = scratch_path.join("workspace");
    let result = copy_workspace(&workspace_root, &copy)
        .and_then(|()| apply(ctx, args, &copy.join(member), embedded_root, root_offline))
        .map(|()| super::lane_sizes(&copy));
    let after = match (result, scratch.close()) {
        (Ok(after), Ok(())) => after,
        (Err(error), Ok(())) => return Err(error),
        (Ok(_), Err(error)) => {
            return Err(error).with_context(|| {
                format!("cleaning boot delta scratch `{}`", scratch_path.display())
            });
        }
        (Err(error), Err(cleanup)) => {
            return Err(error.context(format!(
                "boot delta scratch cleanup also failed at `{}`: {cleanup}",
                scratch_path.display()
            )));
        }
    };
    Ok(rows(&before, &after))
}

fn copy_workspace(from: &Path, dest: &Path) -> Result<()> {
    let scratch = dest
        .parent()
        .context("boot delta destination has no parent")?;
    let canonical =
        fs::canonicalize(scratch).with_context(|| format!("resolving `{}`", scratch.display()))?;
    if vibe_workspace::strip_unc_prefix(canonical).starts_with(from) {
        bail!(
            "boot delta scratch `{}` is inside workspace `{}`",
            scratch.display(),
            from.display()
        );
    }
    copy_dir(from, dest, true)?;
    let registry = vibe_core::project_local_registry_path(from);
    if registry.is_file() {
        let target = vibe_core::project_local_registry_path(dest);
        let parent = target
            .parent()
            .with_context(|| format!("no parent for `{}`", target.display()))?;
        fs::create_dir_all(parent).with_context(|| format!("creating `{}`", parent.display()))?;
        fs::copy(&registry, &target).with_context(|| {
            format!("copying `{}` to `{}`", registry.display(), target.display())
        })?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path, top: bool) -> Result<()> {
    fs::create_dir_all(to).with_context(|| format!("creating `{}`", to.display()))?;
    for entry in fs::read_dir(from).with_context(|| format!("reading `{}`", from.display()))? {
        let entry = entry.with_context(|| format!("reading entry in `{}`", from.display()))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .with_context(|| format!("inspecting `{}`", path.display()))?;
        let name = entry.file_name();
        let target = to.join(&name);
        if kind.is_dir() {
            if name == ".git"
                || name == "target"
                || name == "node_modules"
                || (top && name == ".vibe")
                || fs::symlink_metadata(path.join(".git")).is_ok()
            {
                continue;
            }
            copy_dir(&path, &target, false)?;
        } else if kind.is_file() {
            fs::copy(&path, &target).with_context(|| {
                format!("copying `{}` to `{}`", path.display(), target.display())
            })?;
        }
    }
    Ok(())
}

fn apply(
    ctx: &output::Context,
    args: &InstallArgs,
    project: &Path,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
) -> Result<()> {
    let quiet = ctx.quiet_child();
    let mut scratch_args = args.clone();
    scratch_args.path = project.to_path_buf();
    scratch_args.plan_only = false;
    scratch_args.boot_delta = false;
    scratch_args.trace_compile = false;
    let root = super::resolve_project_root(&scratch_args.path)?;
    let lease = super::acquire_lease(&root)?;
    let user_config =
        vibe_core::user_config::UserConfig::load().context("loading the user config")?;
    let policy = scratch_args.policy(root_offline, ctx.no_recommends(), &user_config);
    let selection = super::SelectedManifest::read(&root).prepare();
    let chain = vec!["validate".to_string(), "install".to_string()];
    let prelude = crate::commands::lifecycle::run_prelude(
        &quiet, selection, lease, "install", &chain, false, false,
    )
    .context("selecting the boot delta run identity")?;
    let metadata = vibe_lifecycle::RunMetadata {
        requested: "install".into(),
        chain,
        offline: policy.offline,
        assume_yes: true,
        agent_mode: quiet.agent_mode(),
        force: false,
        trace_compile: prelude.identity.compile_trace,
        run_id: prelude.identity.run_id.clone(),
        started: prelude.identity.started.clone(),
        selected: prelude.selected.clone(),
    };
    let run = vibe_orchestrator::execute_prepared(
        super::InstallExecution {
            args: scratch_args.inputs(),
            environment: &super::CliRegistryEnvironment::new(move || embedded_root),
            policy,
            lease: prelude.lease,
            manifest_mutation: &super::CliGitSourceMutation {
                args: &scratch_args,
            },
            selection: prelude.selection,
            metadata,
            sources: &super::CliPackageSourceFactory {
                install_context: Some(&quiet),
                args: &scratch_args,
                update_locked: false,
                reselect_sources: false,
            },
            confirm_gate: &BootDeltaGate { ctx },
            observer: &super::CliInstallObserver::new(&quiet, None),
            agent: std::sync::Arc::new(vibe_lifecycle::NoAgentBackend),
            trace: None,
        },
        &mut super::NoAfterDurableWorld,
    )
    .context(
        "boot delta unavailable: installing the candidate closure into the scratch copy failed",
    )?;
    if run.parked.is_some() || matches!(run.disposition, super::InstallDisposition::Parked) {
        bail!(
            "boot delta unavailable: the candidate install stops at a step that needs a hosting agent"
        );
    }
    Ok(())
}

fn rows(before: &[(String, Option<u64>)], after: &[(String, Option<u64>)]) -> Vec<BootDeltaRow> {
    before
        .iter()
        .zip(after)
        .filter(|((left, a), (right, b))| left == right && a != b)
        .map(|((lane, before), (_, after))| BootDeltaRow {
            lane: lane.clone(),
            before: *before,
            after: *after,
        })
        .collect()
}

pub(super) fn render(rows: &[BootDeltaRow]) -> Vec<String> {
    if rows.is_empty() {
        return vec!["boot: unchanged".to_string()];
    }
    let size =
        |bytes: Option<u64>| bytes.map_or_else(|| "absent".to_string(), |n| format!("{n} B"));
    rows.iter()
        .map(|row| {
            let delta = i128::from(row.after.unwrap_or(0)) - i128::from(row.before.unwrap_or(0));
            format!(
                "boot: {} {} -> {} ({delta:+} B)",
                row.lane,
                size(row.before),
                size(row.after)
            )
        })
        .collect()
}

struct BootDeltaGate<'a> {
    ctx: &'a output::Context,
}

impl vibe_orchestrator::ports::ConfirmGate for BootDeltaGate<'_> {
    fn confirm_install(&self, _packages: usize) -> Result<()> {
        Ok(())
    }

    fn slot_judgment(&self) -> Result<vibe_install::SlotJudgmentContext> {
        Ok(vibe_install::SlotJudgmentContext {
            trust: vibe_core::trust::TrustPolicy::EMPTY,
            assume_yes: false,
            confirm: None,
            ..super::trust::judgment(self.ctx, false)?
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_names_each_changed_lane_with_signed_delta() {
        let rows = [
            ("vibevm/vibespecs/boot/INDEX.md", Some(814), Some(963)),
            ("vibevm/vibespecs/boot/STATIC.xml", None, Some(1976)),
            ("vibevm/vibespecs/boot/STATIC.md", Some(500), None),
        ]
        .map(|(lane, before, after)| BootDeltaRow {
            lane: lane.to_string(),
            before,
            after,
        });
        assert_eq!(
            render(&rows),
            [
                "boot: vibevm/vibespecs/boot/INDEX.md 814 B -> 963 B (+149 B)",
                "boot: vibevm/vibespecs/boot/STATIC.xml absent -> 1976 B (+1976 B)",
                "boot: vibevm/vibespecs/boot/STATIC.md 500 B -> absent (-500 B)",
            ]
        );
    }

    #[test]
    fn render_unchanged_is_one_line() {
        assert_eq!(render(&[]), vec!["boot: unchanged".to_string()]);
    }
}
