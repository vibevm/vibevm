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
    preserve_root_hygiene: bool,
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

    let preserve_root_hygiene = workspace.root_manifest.install.gitignore_deps != Some(true);

    Ok(CleanPlan {
        project_root: project_root.to_path_buf(),
        deps_root,
        slot_count,
        generated,
        preserve_root_hygiene,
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
    let deps_present = std::fs::symlink_metadata(&plan.deps_root).is_ok();
    let target_count = usize::from(deps_present) + plan.generated.len();
    let wipe = ctx.progress().task("Removing generated workspace state");
    wipe.set_progress(0, Some(target_count as u64), "targets");
    if plan.slot_count == 0 && plan.generated.is_empty() {
        wipe.skip("nothing to clean");
        ctx.summary("nothing to clean — no dependency slots, no generated boot artifacts");
    } else {
        let mut completed = 0u64;
        if deps_present {
            let dependencies = wipe.progress().task("Removing dependency slots");
            if let Err(error) = wipe_deps_root(&plan.deps_root, plan.preserve_root_hygiene) {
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

/// Remove materialized slots under `deps_root`.
///
/// Symlink safety (`VWT-04`):
/// - When `deps_root` itself is a symlink/junction (whole-root symlinked
///   `vibevm/vibedeps`), unlink ONLY the root symlink/junction and never
///   recurse into or delete its target.
/// - When individual version slots (`vibevm/vibedeps/<pkg>/<ver>`) are
///   symlinks/junctions into a shared CAS store, unlink ONLY those links and
///   never delete the CAS target.
/// - When `preserve_root_hygiene` is `true` (default committed `vibedeps/`),
///   keep the three managed root hygiene dotfiles (`.gitattributes`,
///   `.editorconfig`, `.gitignore`) intact while removing every slot entry.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
fn wipe_deps_root(deps_root: &Path, preserve_root_hygiene: bool) -> Result<()> {
    let root_meta = match std::fs::symlink_metadata(deps_root) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(err).with_context(|| format!("inspecting `{}`", deps_root.display()));
        }
    };
    if vibe_reflink::is_symlink_or_junction(&root_meta) {
        return unlink_symlink_or_junction(deps_root)
            .with_context(|| format!("unlinking symlinked `{}`", deps_root.display()));
    }
    if !root_meta.is_dir() {
        return std::fs::remove_file(deps_root)
            .with_context(|| format!("removing `{}`", deps_root.display()));
    }
    if !preserve_root_hygiene {
        return remove_dir_preserving_symlink_targets(deps_root);
    }
    let mut kept_any = false;
    for entry in std::fs::read_dir(deps_root)
        .with_context(|| format!("reading `{}`", deps_root.display()))?
    {
        let entry = entry.with_context(|| format!("reading entry in `{}`", deps_root.display()))?;
        let path = entry.path();
        let file_type = std::fs::symlink_metadata(&path)
            .with_context(|| format!("inspecting `{}`", path.display()))?;
        let is_managed = !vibe_reflink::is_symlink_or_junction(&file_type)
            && file_type.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(vibe_workspace::vibedeps::is_managed_hygiene_dotfile);
        if is_managed {
            kept_any = true;
            continue;
        }
        if vibe_reflink::is_symlink_or_junction(&file_type) {
            unlink_symlink_or_junction(&path)
                .with_context(|| format!("unlinking `{}`", path.display()))?;
        } else if file_type.is_dir() {
            remove_dir_preserving_symlink_targets(&path)?;
        } else {
            std::fs::remove_file(&path)
                .with_context(|| format!("removing `{}`", path.display()))?;
        }
    }
    if !kept_any {
        std::fs::remove_dir(deps_root)
            .with_context(|| format!("removing empty `{}`", deps_root.display()))?;
    }
    Ok(())
}

/// Recursively remove `path`, unlinking any symlink or Windows directory
/// junction in place without ever descending into its target.
fn remove_dir_preserving_symlink_targets(path: &Path) -> Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err).with_context(|| format!("inspecting `{}`", path.display())),
    };
    if vibe_reflink::is_symlink_or_junction(&meta) {
        return unlink_symlink_or_junction(path)
            .with_context(|| format!("unlinking `{}`", path.display()));
    }
    if !meta.is_dir() {
        return std::fs::remove_file(path)
            .with_context(|| format!("removing `{}`", path.display()));
    }
    for entry in std::fs::read_dir(path).with_context(|| format!("reading `{}`", path.display()))? {
        let entry = entry.with_context(|| format!("reading entry in `{}`", path.display()))?;
        remove_dir_preserving_symlink_targets(&entry.path())?;
    }
    std::fs::remove_dir(path).with_context(|| format!("removing `{}`", path.display()))
}

fn unlink_symlink_or_junction(path: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        std::fs::remove_dir(path).or_else(|_| std::fs::remove_file(path))
    } else {
        std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path))
    }
}

/// Top-level slot directories under the vibedeps root (what the report
/// counts). Zero when the root is absent. A whole-root symlink counts as 1
/// linked root without descending into its shared target.
fn count_slots(deps_root: &Path) -> usize {
    let Ok(meta) = std::fs::symlink_metadata(deps_root) else {
        return 0;
    };
    if vibe_reflink::is_symlink_or_junction(&meta) {
        return 1;
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(deps_root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    std::fs::symlink_metadata(e.path())
                        .is_ok_and(|ft| vibe_reflink::is_symlink_or_junction(&ft) || ft.is_dir())
                })
                .count()
        })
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

    #[test]
    fn wipe_preserves_managed_hygiene_dotfiles_when_committed() {
        let dir = tempfile::tempdir().unwrap();
        let deps = dir.path().join("vibevm/vibedeps");
        vibe_workspace::vibedeps::ensure_vibedeps_hygiene(&deps).unwrap();
        let slot = deps.join("org.demo.pkg/1.0.0");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(slot.join("vibe.toml"), "ok").unwrap();
        std::fs::write(deps.join("stray.tmp"), "junk").unwrap();

        wipe_deps_root(&deps, true).unwrap();

        assert!(!deps.join("org.demo.pkg").exists(), "slot dir removed");
        assert!(!deps.join("stray.tmp").exists(), "non-managed file removed");
        assert_eq!(count_slots(&deps), 0, "zero slots remain");
        for name in vibe_workspace::vibedeps::MANAGED_HYGIENE_DOTFILES {
            assert!(
                deps.join(name).is_file(),
                "managed root hygiene dotfile `{name}` preserved across clean"
            );
        }
    }

    #[test]
    fn wipe_removes_entire_deps_root_when_gitignored() {
        let dir = tempfile::tempdir().unwrap();
        let deps = dir.path().join("vibevm/vibedeps");
        vibe_workspace::vibedeps::ensure_vibedeps_hygiene(&deps).unwrap();
        std::fs::create_dir_all(deps.join("org.demo.pkg/1.0.0")).unwrap();

        wipe_deps_root(&deps, false).unwrap();

        assert!(!deps.exists(), "gitignored vibedeps root removed wholesale");
    }

    #[test]
    fn wipe_removes_empty_deps_root_when_no_hygiene_dotfiles_present() {
        let dir = tempfile::tempdir().unwrap();
        let deps = dir.path().join("vibevm/vibedeps");
        std::fs::create_dir_all(deps.join("org.demo.pkg/1.0.0")).unwrap();

        wipe_deps_root(&deps, true).unwrap();

        assert!(
            !deps.exists(),
            "empty deps root with no hygiene dotfiles removed"
        );
    }

    #[cfg(unix)]
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    fn wipe_unlinks_whole_root_symlink_without_deleting_shared_target() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("shared-vibedeps");
        let shared_file = shared.join("org.demo.pkg/1.0.0/vibe.toml");
        std::fs::create_dir_all(shared_file.parent().unwrap()).unwrap();
        std::fs::write(&shared_file, b"shared-content").unwrap();

        for preserve_root_hygiene in [true, false] {
            let deps = dir
                .path()
                .join(format!("ws-{preserve_root_hygiene}/vibevm/vibedeps"));
            std::fs::create_dir_all(deps.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&shared, &deps).unwrap();

            assert_eq!(count_slots(&deps), 1);
            wipe_deps_root(&deps, preserve_root_hygiene).unwrap();

            assert!(
                std::fs::symlink_metadata(&deps).is_err(),
                "root symlink unlinked"
            );
            assert_eq!(
                std::fs::read(&shared_file).unwrap(),
                b"shared-content",
                "shared target must remain completely intact"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
    fn wipe_unlinks_per_slot_symlinks_without_deleting_cas_store() {
        let dir = tempfile::tempdir().unwrap();
        let cas_entry = dir
            .path()
            .join("store/vibedeps/org.demo.pkg/1.0.0/0123456789abcdef");
        std::fs::create_dir_all(&cas_entry).unwrap();
        std::fs::write(cas_entry.join("vibe.toml"), b"cas-immutable").unwrap();

        for preserve_root_hygiene in [true, false] {
            let deps = dir
                .path()
                .join(format!("ws-{preserve_root_hygiene}/vibevm/vibedeps"));
            if preserve_root_hygiene {
                vibe_workspace::vibedeps::ensure_vibedeps_hygiene(&deps).unwrap();
            }
            let pkg_dir = deps.join("org.demo.pkg");
            std::fs::create_dir_all(&pkg_dir).unwrap();
            std::os::unix::fs::symlink(&cas_entry, pkg_dir.join("1.0.0")).unwrap();

            wipe_deps_root(&deps, preserve_root_hygiene).unwrap();

            assert!(
                std::fs::symlink_metadata(&pkg_dir).is_err(),
                "slot parent removed"
            );
            assert_eq!(
                std::fs::read(cas_entry.join("vibe.toml")).unwrap(),
                b"cas-immutable",
                "CAS store entry must never be deleted by clean"
            );
        }
    }
}
