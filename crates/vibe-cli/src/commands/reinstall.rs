//! `vibe reinstall [<path>] [--force]` — recompute the materialised state
//! and the boot artifacts of a workspace.
//!
//! `vibe reinstall` regenerates the computed loading model (PROP-009
//! §2.10). It **never re-resolves** — the versions stay exactly as
//! `vibe.lock` pins them; moving a version is `vibe update`'s job.
//!
//! Two modes:
//!
//! - **`vibe reinstall`** (no `--force`) — recompute every node's boot
//!   artifacts from the materialised `vibedeps/` tree already on disk.
//!   No fetch, no network. The fix for a stale or hand-edited boot
//!   artifact — a previous generation pass that produced a wrong
//!   `INDEX.md`. Every locked package must have its `vibedeps/` slot
//!   present; a missing slot is content this mode cannot recover, so it
//!   stops and points the operator at `--force`.
//! - **`vibe reinstall --force`** — re-fetch every locked package's
//!   content from its source repository at the lockfile-pinned version,
//!   bypassing the project cache, then re-materialise `vibedeps/` and
//!   regenerate boot. The escape hatch for a corrupted `vibedeps/`
//!   subtree.
//!
//! Discovery bubbles to the absolute workspace root, so reinstalling
//! regenerates the whole workspace — a node and every ancestor
//! (PROP-009 §2.10): a node's aggregated boot depends on its members'.
//!
//! ## One command, one owner
//!
//! Every branch — plain, empty `--force`, ordinary `--force`, and the
//! continuation any of them may service — runs under exactly one
//! [`compile_trace::TracePreparation`], opened here before anything compiles
//! and consumed by exactly one typed exit. `--force` is a MATERIALISATION
//! force and never a lifecycle repark force, so a forced run can still adopt
//! and finish the park it created.
//!
//! Nothing between `prepare` and `finalize` returns with `?`: an open recorder
//! holds the project's cooperative lock and leaves its index `running` on disk,
//! so the executed region is a function returning a value and every error
//! inside it is classified into that value.
//!
//! Spec: spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009-loading-model §2.10.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

mod continuation;
mod draft;
mod force;
mod inputs;
mod pin;
mod prepare;
mod regenerate;

pub(crate) use draft::{ReinstallDraft, ReinstallIdentity};
pub(crate) use pin::LockHashMismatch;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use vibe_core::manifest::{Manifest, Materialization, SpecFormat};
use vibe_core::user_config::UserConfig;
use vibe_core::{ContentHash, Group};
use vibe_install::{InstallProgress, InstallSource};
use vibe_workspace::Workspace;
use vibe_workspace::compile_trace::TraceRun;
use vibe_workspace::vibedeps;

use crate::cli::ReinstallArgs;
use crate::commands::compile_trace::{self, CommandExit, RegisteredReportDraft, render_finalized};
use crate::commands::install::build_install_resolver;
use crate::output;

use inputs::{exact_pkgref, load_lockfile, resolver_args};
use prepare::PreparedReinstall;

/// Reload and re-derive exactly one installed transformed slot.
///
/// NOT a `vibe reinstall` outer-command path: it is a point repair W2 calls,
/// with no lifecycle run, no report and therefore no trace owner. It keeps its
/// own discovery and its own config load precisely because it is not this
/// command.
///
/// `false` means the package has no versioned slot. Mixed and in-place slots
/// are deliberately left alone by W2 because they carry no derived manifest.
pub(super) fn rederive_package(project_root: &Path, package: &str) -> Result<bool> {
    match prepare_rederive_package(project_root, package)? {
        PreparedRederive::Absent => Ok(false),
        PreparedRederive::Noop => Ok(true),
        PreparedRederive::Transform(prepared) => prepared.execute(),
    }
}

pub(super) enum PreparedRederive {
    Absent,
    Noop,
    Transform(Box<PreparedPointRederive>),
}

pub(super) struct PreparedPointRederive {
    root: PathBuf,
    cached: vibe_registry::CachedPackage,
    mode: vibedeps::CopyMode,
    format: SpecFormat,
    package: String,
}
impl PreparedPointRederive {
    pub(super) fn preflight_adoption(
        &self,
        registry_root: &Path,
        registry: &vibe_facts::Registry,
        additions: &[vibe_facts::FactEntry],
    ) -> Result<AdoptionRederivePreflight> {
        // Shared slots have always consumed the WORKSPACE registry. Member
        // adoption remains member-local state; it does not change that owner.
        let (overlay, workspace_overlay) = if registry_root == self.root {
            (
                registry.package_overlay_with_additions(&self.package, additions)?,
                None,
            )
        } else {
            let project = vibe_safefs::Project::open(&self.root)?;
            let relative = vibe_core::machine_json_path(
                &vibe_core::layout::current_vibefacts_root()
                    .join(format!("{}.toml", self.package.replace('/', "."))),
            );
            let bytes = project.read_source_bytes(&relative)?;
            let overlay = vibe_facts::Registry::load(&self.root)?.package_overlay(&self.package);
            let observed = WorkspaceOverlayInput {
                project,
                relative,
                bytes,
            };
            observed.recheck()?;
            (overlay, Some(observed))
        };
        let source = vibedeps::preflight_declared_derivation(
            &self.cached.cache_dir,
            &self.cached.manifest,
            self.format,
            self.mode,
            &overlay,
        )?;
        let prepared = AdoptionRederivePreflight {
            source,
            workspace_overlay,
        };
        prepared.recheck()?;
        Ok(prepared)
    }
    pub(super) fn execute(self) -> Result<bool> {
        vibedeps::materialise_with_spec_format(
            &self.root,
            &self.cached.resolved.group,
            &self.cached.resolved.name,
            &self.cached.resolved.version,
            &self.cached.cache_dir,
            self.mode,
            self.format,
            &ContentHash::from_validated(self.cached.content_hash.clone()),
        )
        .with_context(|| format!("re-deriving the installed `{}` slot", self.package))?;
        Ok(true)
    }
}

pub(super) struct AdoptionRederivePreflight {
    source: vibedeps::DeclaredDerivationPreflight,
    workspace_overlay: Option<WorkspaceOverlayInput>,
}
impl AdoptionRederivePreflight {
    pub(super) fn recheck(&self) -> Result<()> {
        self.source.recheck()?;
        if let Some(overlay) = &self.workspace_overlay {
            overlay.recheck()?;
        }
        Ok(())
    }
}
struct WorkspaceOverlayInput {
    project: vibe_safefs::Project,
    relative: String,
    bytes: Option<Vec<u8>>,
}
impl WorkspaceOverlayInput {
    fn recheck(&self) -> Result<()> {
        if self.project.read_source_bytes(&self.relative)? != self.bytes {
            bail!("workspace adoption overlay changed before shared-slot rederive");
        }
        Ok(())
    }
}

pub(super) fn prepare_rederive_package(
    project_root: &Path,
    package: &str,
) -> Result<PreparedRederive> {
    let Some((group_text, name)) = package.split_once('/') else {
        bail!("package must use the `<group>/<name>` form: {package}");
    };
    if name.is_empty() || name.contains('/') {
        bail!("package must use the `<group>/<name>` form: {package}");
    }
    let group = Group::parse(group_text)?;
    let workspace = Workspace::discover(project_root)
        .context("discovering the workspace enclosing the facts registry")?;
    let lockfile = load_lockfile(&workspace.root)?;
    let Some(locked) = lockfile
        .packages
        .iter()
        .find(|locked| locked.group == group && locked.name == name)
    else {
        return Ok(PreparedRederive::Absent);
    };
    if locked.materialization.is_in_place() {
        return Ok(PreparedRederive::Noop);
    }
    if !vibedeps::is_materialised(
        &workspace.root,
        &locked.group,
        &locked.name,
        &locked.version,
    ) {
        return Ok(PreparedRederive::Absent);
    }

    let manifest = Manifest::read(workspace.root.join(Manifest::FILENAME))?;
    let spec_format = effective_rederive_format(&manifest)?;
    if spec_format == SpecFormat::Mixed {
        return Ok(PreparedRederive::Noop);
    }

    let global = vibe_core::GlobalRegistryConfig::load()?;
    // Every installed copy package was inserted into the immutable machine
    // store before its slot was written. Point re-derivation therefore reads
    // that exact locked source locally and never needs a registry walk.
    let offline = true;
    let resolver = build_install_resolver(
        &resolver_args(),
        &workspace.root_manifest,
        None,
        &workspace.root,
        &global,
        offline,
        &lockfile.packages,
    )
    .context("building the point re-derivation resolver")?;
    let pkgref = exact_pkgref(locked.kind, &locked.group, &locked.name, &locked.version)?;
    let store_root =
        vibe_registry::store::store_root().context("resolving the machine package store root")?;
    let cached = resolver
        .resolve_and_fetch(&pkgref, &store_root, Some(&locked.content_hash))
        .with_context(|| format!("re-fetching `{package}` for point re-derivation"))?;
    // A repair re-derives the bytes the lock pins, never newer ones.
    pin::require_locked_bytes(locked, &cached)?;
    let original = cached
        .manifest
        .package
        .as_ref()
        .context("point rederive source has no package metadata")?;
    if original.kind != locked.kind
        || original.group != locked.group
        || original.name != locked.name
        || original.version != locked.version
        || cached.resolved.group != locked.group
        || cached.resolved.name != locked.name
        || cached.resolved.version != locked.version
    {
        bail!("point rederive original source identity differs from the locked package");
    }

    vibe_install::configuration_admission::locked_workspace(
        &workspace,
        project_root,
        &manifest,
        &lockfile,
    )?;
    lockfile.configuration_for(locked, &cached.manifest)?;

    let mode = match cached
        .manifest
        .package
        .as_ref()
        .map(|package| package.materialization)
    {
        Some(Materialization::Hardlink) => vibedeps::CopyMode::Hardlink,
        _ => vibedeps::CopyMode::Copy,
    };
    Ok(PreparedRederive::Transform(Box::new(
        PreparedPointRederive {
            root: workspace.root,
            cached,
            mode,
            format: spec_format,
            package: package.to_owned(),
        },
    )))
}

/// Resolve the same configuration before a declared adoption commits its
/// registry entries. The caller retains the Mixed no-op decision.
pub(super) fn effective_rederive_format(manifest: &Manifest) -> Result<SpecFormat> {
    let user_config = UserConfig::load().context("loading the user config")?;
    Ok(crate::commands::install::resolve_spec_format(
        manifest,
        user_config.install.spec_format,
    ))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface")]
pub fn run(
    ctx: &output::Context,
    args: ReinstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
) -> Result<()> {
    let PreparedReinstall {
        lease,
        user_config,
        offline,
        metadata,
        selection,
        trace,
    } = prepare::prepare(ctx, &args, root_offline)?;
    // The boundary's OWNER share: the executed region below consumes its own
    // clones, while this one lives to the end of the command — through the
    // final report and the trace finalisation.
    let lease_owner = lease.clone();
    // A reinstall regenerates every node's boot artifacts, an opted-in
    // node's prefix among them, and ends with one line naming what it did
    // and where (PROP-076 `#SYS-OPERATIONS-PATH-AND-FLAGS`).
    let project_root = args.path.clone();
    let exit = crate::commands::prompt::reporting_the_prompt(ctx, &project_root, || {
        execute_after_open(
            ctx,
            Execution {
                args,
                embedded_root,
                offline,
                lease,
                user_config,
                selection,
                metadata,
            },
            trace.recorder(),
        )
    });
    // Consumes the owner: finishes the index, drops the last handle (and with
    // it the cooperative lock), and returns the member to attach.
    let finalized = compile_trace::finalize(trace, exit, &now);
    let rendered = render_finalized(ctx, finalized);
    drop(lease_owner);
    rendered
}

/// The prepared inputs the executed region owns.
struct Execution {
    args: ReinstallArgs,
    embedded_root: Option<PathBuf>,
    offline: bool,
    /// The workspace mutation lease from the prepare epoch — the ONE
    /// acquisition, borrowed by both modes below.
    lease: std::sync::Arc<vibe_lifecycle::LifecycleLease>,
    user_config: UserConfig,
    /// The ONE selected-world provenance bundle: the canonical root, the
    /// manifest snapshot taken at it, and the tree built from THAT snapshot.
    selection: crate::commands::install::PreparedSelection,
    metadata: vibe_lifecycle::RunMetadata,
}

/// The one boundary: everything after `prepare` and before `finalize`.
fn execute_after_open(
    ctx: &output::Context,
    execution: Execution,
    trace: Option<&TraceRun>,
) -> CommandExit<RegisteredReportDraft> {
    // The report identity is the SELECTED node, decided before anything can
    // move it — see `ReinstallIdentity`. Operational facts stay workspace-
    // rooted; this answers "which invocation is this document about".
    let identity = ReinstallIdentity {
        selected_project_root: execution.selection.root().to_path_buf(),
        forced: execution.args.force,
    };
    // Validate retained planner provenance before lifecycle work. Plain
    // reinstall remains source-free and never invokes a resolver for authority.
    let retained = match specmap_core::authority::context(&identity.selected_project_root) {
        Ok(value) => value,
        Err(_) => {
            ctx.diagnostic("specification authority is missing/stale; boot repair remains source-free; run vibe install to refresh AI-native authority");
            None
        }
    };
    let result = run_inner(ctx, execution, trace).and_then(|mut draft| {
        if draft.delegation.is_none()
            && let Some(context) = retained
        {
            let refresh = (|| -> Result<()> {
                let roots = context
                    .nodeRoots
                    .into_iter()
                    .map(|(node, roots)| {
                        Ok((
                            node,
                            roots
                                .iter()
                                .map(|raw| vibe_core::PackageRef::parse(raw))
                                .collect::<std::result::Result<Vec<_>, _>>()?,
                        ))
                    })
                    .collect::<Result<std::collections::BTreeMap<_, _>>>()?;
                let workspace = Workspace::discover(&identity.selected_project_root)?;
                vibe_workspace::specmap_authority::publish(
                    &workspace,
                    &identity.selected_project_root,
                    &roots,
                )?;
                Ok(())
            })();
            if let Err(error) = refresh {
                draft.ok = false;
                return Err(compile_trace::carry_measured(error, || {
                    RegisteredReportDraft::Reinstall(Box::new(draft))
                }));
            }
        }
        Ok(draft)
    });
    match result {
        Ok(draft) => {
            let parked = draft.delegation.is_some();
            let draft = RegisteredReportDraft::Reinstall(Box::new(draft));
            if parked {
                CommandExit::Parked(draft)
            } else {
                CommandExit::Success(draft)
            }
        }
        Err(error) => compile_trace::classify(error, || {
            RegisteredReportDraft::Reinstall(Box::new(ReinstallDraft::failed(
                &identity,
                InstallProgress::default(),
                Vec::new(),
            )))
        }),
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-069#PACKAGE-ADMISSION")]
fn run_inner(
    ctx: &output::Context,
    execution: Execution,
    trace: Option<&TraceRun>,
) -> Result<ReinstallDraft> {
    let Execution {
        args,
        embedded_root,
        offline,
        lease,
        user_config,
        selection,
        metadata,
    } = execution;
    // The bundle is proven for its ERROR first: a malformed selected
    // `vibe.toml` is this command's failure, in its own words. Its manifest
    // VALUE is deliberately not the operational one — see `prepare`.
    let identity = ReinstallIdentity {
        selected_project_root: selection.root().to_path_buf(),
        forced: args.force,
    };
    // …and the ONE workspace answer, returned as it was. Retrying could succeed
    // against a tree the identity and the trace were never prepared for.
    let proven = selection.prove()?;
    let workspace = proven.workspace();
    let lockfile = load_lockfile(&workspace.root)?;
    vibe_install::configuration_admission::locked_workspace(
        workspace,
        proven.root(),
        proven.manifest(),
        &lockfile,
    )?;
    // The workspace ROOT's manifest, from the tree already in hand.
    let spec_format = crate::commands::install::resolve_spec_format(
        &workspace.root_manifest,
        user_config.install.spec_format,
    );

    if args.force {
        force::run(
            ctx,
            force::Forced {
                placement: &vibe_workspace::install::SlotPlacementPolicy::resolve(
                    &workspace.root,
                    &workspace.root_manifest,
                    args.link_mode.map(crate::cli::link_choice),
                    user_config.linking.mode,
                )?,
                args: &args,
                identity: &identity,
                workspace,
                lockfile: &lockfile,
                metadata: &metadata,
                spec_format,
                trace,
                embedded_root: embedded_root.as_deref(),
                offline,
                lease: &lease,
            },
        )
    } else {
        regenerate::run(
            ctx,
            regenerate::Plain {
                args: &args,
                identity: &identity,
                workspace,
                lockfile: &lockfile,
                metadata: &metadata,
                spec_format,
                trace,
                lease: &lease,
            },
        )
    }
}

/// The injected instant. Both the supersession pass and the finish read time
/// through this one closure, so a test can count its calls and prove the
/// disabled path never asked.
pub(super) fn now() -> vibe_wire::generated::shared::Timestamp {
    chrono::Utc::now()
}

#[cfg(test)]
mod adoption_input_tests {
    use super::*;
    #[test]
    fn retained_workspace_overlay_detects_missing_to_present_and_byte_drift() {
        for present in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let relative = "overlay.toml";
            if present {
                std::fs::write(root.path().join(relative), "before").unwrap();
            }
            let project = vibe_safefs::Project::open(root.path()).unwrap();
            let bytes = project.read_source_bytes(relative).unwrap();
            let input = WorkspaceOverlayInput {
                project,
                relative: relative.into(),
                bytes,
            };
            input.recheck().unwrap();
            std::fs::write(root.path().join(relative), "changed").unwrap();
            assert!(input.recheck().is_err());
        }
    }
}
