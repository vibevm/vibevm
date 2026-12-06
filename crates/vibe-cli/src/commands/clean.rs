//! `vibe clean` — remove the derived prompt state, Maven-style (PROP-053).
//!
//! Clean deletes exactly what an install writes: the workspace's vibedeps
//! root and the generated boot artifacts (STATIC / INDEX / INLINE, each
//! carrying the generated-by-vibe marker). It never touches the authored
//! surface (`vibevm/vibespecs/**`, `vibevm/vibefacts/`, the instruction
//! files), never `vibe.lock` (the resolution is not derived state — keeping
//! it is what makes `vibe clean install --offline` reproducible), and never
//! the machine cache (our `~/.m2`; PROP-010). `vibe clean install …` chains
//! straight into the install verb after the wipe.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-053#root");

use specmark::spec;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use vibe_workspace::Workspace;

use crate::cli::CleanArgs;
use crate::exit_code::InstallError;
use crate::output;

/// The generated boot artifacts clean may remove — fixed names under the
/// boot lane, deleted only when the file really carries the
/// generated-by-vibe marker in its head (a same-named authored file is
/// left alone, loudly).
const GENERATED_BOOT: [&str; 5] = [
    "STATIC.md",
    "STATIC.xml",
    "INDEX.md",
    "INLINE.md",
    "INLINE.xml",
];

/// Run `vibe clean`, then any chained phase.
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-053#root")]
pub fn run(
    ctx: &output::Context,
    args: CleanArgs,
    prepare_install: impl FnOnce() -> Option<PathBuf>,
    root_offline: bool,
) -> Result<()> {
    if args.chain.is_some() {
        super::lifecycle::run_clean(ctx, args, prepare_install, root_offline)
    } else {
        super::lifecycle::run_clean_only(ctx, args, root_offline)
    }
}

/// Exact terminal-wipe plan. Constructing and confirming it has no filesystem
/// side effect, so lifecycle handlers may run only after confirmation.
pub(crate) struct CleanPlan {
    project_root: PathBuf,
    deps_root: PathBuf,
    slot_count: usize,
    generated: Vec<PathBuf>,
}

/// Plan the wipe from a root and tree the caller ALREADY owns.
///
/// There is deliberately NO raw-path sibling. The clean epoch resolves its
/// canonical root once, at the outer boundary, and leases THAT root; the raw
/// `--path` it came from is not an identity. A `plan_wipe(path)` entry point
/// would re-resolve and re-discover, and a retarget between the two — a symlink
/// flip, a member moved under a different root — would let this command delete
/// a tree it never leased. Requiring the root and the tree as arguments makes
/// that second discovery impossible by construction rather than by review: a
/// caller has nowhere to get them except the epoch that already proved them
/// against the lease.
pub(crate) fn plan_wipe_prepared(project_root: &Path, workspace: &Workspace) -> Result<CleanPlan> {
    let deps_root = workspace
        .root
        .join(vibe_core::layout::current_vibedeps_root());
    let boot_dir = workspace.root.join(vibe_core::layout::current_boot_dir());

    // Plan the removals first, so the confirmation and the report both
    // name what actually leaves.
    let slot_count = count_slots(&deps_root);
    let generated: Vec<PathBuf> = GENERATED_BOOT
        .iter()
        .map(|name| boot_dir.join(name))
        .filter(|p| is_generated_artifact(p))
        .collect();

    Ok(CleanPlan {
        project_root: project_root.to_path_buf(),
        deps_root,
        slot_count,
        generated,
    })
}

#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-053#root")]
pub(crate) fn confirm_wipe(
    ctx: &output::Context,
    plan: &CleanPlan,
    assume_yes: bool,
) -> Result<()> {
    if plan.slot_count == 0 && plan.generated.is_empty() {
        return Ok(());
    }
    let approved = if ctx.explicit_consent(assume_yes) {
        true
    } else if ctx.is_json() {
        bail!(
            "`--json` does not imply consent for `vibe clean`; re-run with `--assume-yes` or `--unattended` to clean non-interactively"
        );
    } else if !console::user_attended() {
        bail!(
            "no TTY available for confirmation; re-run with `--assume-yes` or `--unattended` to clean non-interactively"
        );
    } else {
        ctx.suspend_progress(|| {
            crate::output::prompts::confirm(
                &format!(
                    "Remove {} dependency slot(s) and {} generated boot artifact(s)?",
                    plan.slot_count,
                    plan.generated.len(),
                ),
                false,
            )
            .context("reading user confirmation")
        })?
    };
    if !approved {
        return Err(InstallError::UserDeclined.into());
    }
    Ok(())
}

#[spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-053#CLEAN-REMOVES-DERIVED"
)]
pub(crate) fn apply_wipe(ctx: &output::Context, plan: CleanPlan) -> Result<PathBuf> {
    let target_count = usize::from(plan.deps_root.exists()) + plan.generated.len();
    let wipe = ctx.progress().task("Removing generated workspace state");
    wipe.set_progress(0, Some(target_count as u64), "targets");
    if plan.slot_count == 0 && plan.generated.is_empty() {
        wipe.skip("nothing to clean");
        ctx.summary("nothing to clean — no dependency slots, no generated boot artifacts");
    } else {
        let mut completed = 0u64;
        if plan.deps_root.exists() {
            let dependencies = wipe.progress().task("Removing dependency slots");
            if let Err(error) = std::fs::remove_dir_all(&plan.deps_root)
                .with_context(|| format!("removing `{}`", plan.deps_root.display()))
            {
                dependencies.fail("dependency slot removal failed");
                wipe.fail("workspace clean failed");
                return Err(error);
            }
            dependencies.finish();
            completed += 1;
            wipe.set_progress(completed, Some(target_count as u64), "targets");
            ctx.removed(&format!(
                "{} — cleaned {} dependency slot(s)",
                vibe_core::machine_json_path(&vibe_core::layout::current_vibedeps_root()),
                plan.slot_count,
            ));
        }
        for artifact in &plan.generated {
            let name = artifact
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "generated boot artifact".into());
            let removal = wipe.progress().task(format!("Removing {name}"));
            if let Err(error) = std::fs::remove_file(artifact)
                .with_context(|| format!("removing `{}`", artifact.display()))
            {
                removal.fail("generated boot artifact removal failed");
                wipe.fail("workspace clean failed");
                return Err(error);
            }
            removal.finish();
            completed += 1;
            wipe.set_progress(completed, Some(target_count as u64), "targets");
            ctx.removed(&name);
        }
        wipe.finish();
    }

    Ok(plan.project_root)
}

/// Top-level slot directories under the vibedeps root (what the report
/// counts). Zero when the root is absent.
fn count_slots(deps_root: &Path) -> usize {
    std::fs::read_dir(deps_root)
        .map(|entries| entries.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0)
}

/// `true` when the file exists AND its head carries the generated-by-vibe
/// marker — the guard that keeps clean from deleting a same-named authored
/// file (PROP-053 ##CLEAN-REMOVES-DERIVED).
fn is_generated_artifact(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.lines()
        .take(3)
        .any(|l| l.to_ascii_lowercase().contains("generated by vibe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_marker_is_required_before_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let generated = dir.path().join("INDEX.md");
        std::fs::write(&generated, "# INDEX.md — generated by vibe, do not edit.\n").unwrap();
        let authored = dir.path().join("STATIC.md");
        std::fs::write(&authored, "# my own notes\n").unwrap();
        assert!(is_generated_artifact(&generated));
        assert!(!is_generated_artifact(&authored));
        assert!(!is_generated_artifact(&dir.path().join("missing.md")));
    }

    #[test]
    fn slot_counting_tolerates_an_absent_root() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(count_slots(&dir.path().join("nope")), 0);
        std::fs::create_dir_all(dir.path().join("a")).unwrap();
        std::fs::create_dir_all(dir.path().join("b")).unwrap();
        assert_eq!(count_slots(dir.path()), 2);
    }
}
