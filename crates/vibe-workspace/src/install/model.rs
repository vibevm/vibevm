//! The install pass's data surface — the resolved-dep record, the
//! `verify` spot-check seam, and the outcome report. Split from
//! `install.rs` at the PROP-011 §2.3 spot-check landing (the file crossed
//! the 600-line budget); the orchestration stays in the parent module.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-011#materialise-diff");

use specmark::spec;
use std::path::{Path, PathBuf};

use vibe_core::manifest::{LockedEmbeddedSource, Manifest, SpecFormat};
use vibe_core::{ContentHash, Group, PackageKind};

use crate::WorkspaceError;

/// A resolved, fetched dependency ready to materialise — the minimum the
/// install orchestrator needs, decoupled from the registry's richer
/// `CachedPackage`.
#[derive(Debug, Clone)]
pub struct ResolvedDep {
    /// The package's `kind` — metadata; used only for its dependency slot
    /// directory name, never for identity (PROP-008 §2.3).
    pub kind: PackageKind,
    /// Reverse-FQDN group — with `name`, the `(group, name)` identity.
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    /// On-disk directory holding the package's fetched content tree — the
    /// source `vibedeps` materialisation copies verbatim.
    pub content_dir: PathBuf,
    /// Fetched shippable-tree identity. Boot-only reconstruction may carry
    /// `None`; every path that materialises a slot requires `Some`.
    pub source_hash: Option<ContentHash>,
    /// Immutable external source provenance authenticated for this package.
    /// The workspace carries it without hydrating or interpreting the cache.
    pub embedded_sources: Vec<LockedEmbeddedSource>,
    /// The package's parsed manifest (its `vibe.toml`) — read for the
    /// `[boot_snippet]` contribution.
    pub manifest: Manifest,
    /// `(group, name)` of every package this one directly requires — the
    /// edges of the dependency-boot topological order.
    pub requires: Vec<(Group, String)>,
    /// Visibility rule that admitted this package into the consumer's
    /// effective set: `root-edge`, `public-chain`, or `friends-chain`.
    pub admitted_by: Option<String>,
    /// Coordinate of the node whose path-scoped override admitted the
    /// decisive edge, when an override changed its access.
    pub via_override: Option<String>,
    /// `true` iff the package came from a mutable local `file://` source — an
    /// in-repo / local-directory registry (`--registry <path>`, the
    /// package-authoring shape). Version presence alone cannot vouch for such a
    /// working tree. The PROP-011 §2.6 fast path instead requires a valid slot
    /// record whose source hash matches this resolution's freshly-fetched
    /// [`source_hash`](Self::source_hash); unchanged sources can then skip,
    /// while changed ones reconcile only their payload diff. `false` for
    /// immutable remote-registry sources and boot-only disk re-derivations.
    /// `in-place` (PROP-022) packages take their separate update branch.
    pub source_mutable: bool,
    /// Exact change evidence for an already-placed `in-place` slot. `Some`
    /// comes only from the registry's post-confirmation git refresh; `None`
    /// is every copy/hardlink dependency and every fresh clone still awaiting
    /// placement.
    pub in_place_changed: Option<bool>,
    /// Original package input and evaluated dependency selection, validated
    /// against this row's actual manifest before effects or durable boot replay.
    pub configuration: Option<vibe_core::manifest::PackageConfiguration>,
}

/// The verdict of a `slot_integrity = verify` spot-check on a present
/// slot (PROP-011 §2.3/§5.2) — produced by the caller-supplied
/// [`SlotVerifier`] seam, consumed by the materialise pass below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotCheck {
    /// The slot's record and payload verify, or its legacy tree hashes to the
    /// recorded `content_hash`; the fast path may accept it without copying.
    Verified,
    /// The slot's tree diverges from the recorded `content_hash` —
    /// re-materialise it and warn, naming the package and both hashes.
    Diverged {
        /// The hash the resolution records for this package (the lockfile
        /// pin) — the wire form, `sha256:…` / `sha256-tree/1:…`.
        expected: String,
        /// The hash the present slot actually computed to.
        actual: String,
    },
    /// A transformed slot's typed identity record or derived tree is stale.
    /// The reason names the exact field/check that failed.
    DivergedDetail { reason: String },
    /// The check could not run — no recorded hash to compare against, or
    /// the slot could not be hashed. Falls back to re-materialising, the
    /// pre-spot-check `verify` discipline, with no warn.
    Unverifiable,
}

/// The `verify`-mode slot spot-check seam (PROP-011 §2.3/§5.2). The
/// materialise pass calls it for an identity-current present slot **only**
/// under [`SlotIntegrity::Verify`], handing the resolved dep and the slot's
/// absolute path. For mutable sources, identity-current means the valid record
/// already matches the freshly-fetched source hash. New slots verify their
/// typed record and recorded payload;
/// legacy slots retain their historical tree-hash checks.
///
/// A seam, not a call, because this crate deliberately depends on neither
/// hash crate: `compute_content_hash` lives in `vibe-registry` (and its
/// parity-locked port in `vibe-index`), and `vibe-install` — which does
/// depend on `vibe-registry` — supplies the implementation. Callers that
/// pass no verifier keep the shipped `verify` behaviour (re-materialise
/// every slot), which is exactly what `vibe reinstall --force` and
/// `vibe update` ask for.
/// ```
/// use std::path::Path;
/// use vibe_workspace::install::{ResolvedDep, SlotCheck, SlotVerifier};
///
/// /// The canonical shape: hash the slot, compare to the recorded pin.
/// /// This stub stands in for vibe-install's registry-backed verifier.
/// struct AlwaysDiverged;
/// impl SlotVerifier for AlwaysDiverged {
///     fn verify_slot(&self, _dep: &ResolvedDep, _slot_abs: &Path) -> SlotCheck {
///         SlotCheck::Diverged {
///             expected: "sha256:aa".into(),
///             actual: "sha256:bb".into(),
///         }
///     }
/// }
///
/// // The materialise pass consumes the seam through &dyn — the wiring
/// // `apply_resolution_with_spec_format_and_slot_lifecycle_traced` performs
/// // for every eligible present slot.
/// fn consult(v: &dyn SlotVerifier) -> bool {
///     let _ = v; // hash + compare happens against a real slot in production
///     true
/// }
/// assert!(consult(&AlwaysDiverged));
/// ```
pub trait SlotVerifier {
    /// The verifier's fetched expected source identity. Materialisation reads
    /// [`ResolvedDep::source_hash`] directly; this lookup exists only inside
    /// verifier implementations that retain a fetched-set index.
    fn source_hash<'a>(&'a self, _dep: &ResolvedDep) -> Option<&'a str> {
        None
    }

    /// Hash `slot_abs` and compare it against the hash recorded for `dep`.
    fn verify_slot(&self, dep: &ResolvedDep, slot_abs: &Path) -> SlotCheck;

    /// Verify the slot under its effective representation. Implementations
    /// that know only legacy mixed slots retain the old hash check by default.
    fn verify_slot_for_format(
        &self,
        dep: &ResolvedDep,
        slot_abs: &Path,
        _spec_format: SpecFormat,
    ) -> SlotCheck {
        self.verify_slot(dep, slot_abs)
    }
}

/// One-shot authority to raise exactly the post-install events selected by
/// one materialisation pass.
///
/// The plan binds the workspace root to owned clones of the eligible resolved
/// dependencies. It has no public constructor or fields and is consumed by
/// [`super::run_post_install_slot_lifecycle`], so a caller cannot combine slot
/// labels from one install with a different resolution or workspace.
#[derive(Debug)]
pub struct PostInstallPlan {
    workspace_root: PathBuf,
    eligible_deps: Vec<ResolvedDep>,
}

impl PostInstallPlan {
    pub(super) fn new(workspace_root: &Path, eligible_deps: Vec<ResolvedDep>) -> Option<Self> {
        (!eligible_deps.is_empty()).then(|| Self {
            workspace_root: workspace_root.to_path_buf(),
            eligible_deps,
        })
    }

    pub(super) fn into_parts(self) -> (PathBuf, Vec<ResolvedDep>) {
        (self.workspace_root, self.eligible_deps)
    }

    /// Rebuild the authority for a slot run that PARKED after the lockfile
    /// barrier, from the exact target set that run recorded before it started.
    ///
    /// This is the resume half of the one-shot plan. The lock is already
    /// fresh, so no materialisation pass will produce a plan; the caller
    /// supplies the persisted `(group, name, version)` triples and the locked
    /// world they name, and gets back the same ordered eligible set the
    /// original pass would have consumed.
    ///
    /// CHECKED, deliberately: every named target must be present in
    /// `resolution` at the recorded version. A target that moved or vanished
    /// refuses by name — the alternative, silently narrowing or broadening to
    /// "every installed package", would fire post-install events at packages
    /// this run never selected.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-054#REF-AGENT-RESUME")]
    pub fn resume_for_targets(
        workspace_root: &Path,
        resolution: &[ResolvedDep],
        targets: &[(String, String, String)],
    ) -> Result<Option<Self>, WorkspaceError> {
        let mut eligible = Vec::with_capacity(targets.len());
        for (group, name, version) in targets {
            let found = resolution.iter().find(|dep| {
                dep.group.as_str() == group
                    && dep.name == *name
                    && dep.version.to_string() == *version
            });
            let Some(dep) = found else {
                return Err(WorkspaceError::SlotLifecycle {
                    phase: "post-install-resume",
                    package: format!("{group}/{name}@{version}"),
                    reason: "the recorded payload-event target is absent from the locked \
                             world at that exact version; the parked slot run cannot be \
                             rebuilt from it"
                        .to_string(),
                });
            };
            eligible.push(dep.clone());
        }
        Ok(Self::new(workspace_root, eligible))
    }
}

/// A spec document kept in its original format when conversion failed.
///
/// ```
/// use vibe_core::manifest::SpecFormat;
/// use vibe_workspace::install::ConversionFallback;
///
/// let row = ConversionFallback {
///     package: "org.acme/pkg".into(), version: "1.2.0".into(),
///     file: "guide.xml".into(), kept_format: SpecFormat::Xml,
///     reason: "invalid XML".into(),
/// };
/// assert_eq!(row.to_string(), "org.acme/pkg@1.2.0: guide.xml kept as XML (conversion failed: invalid XML)");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionFallback {
    /// Group-qualified package name.
    pub package: String,
    /// Resolved package version.
    pub version: String,
    /// Slot-relative source path with forward slashes.
    pub file: String,
    /// Format of the document retained in the slot.
    pub kept_format: SpecFormat,
    /// Read or parse error that prevented conversion.
    pub reason: String,
}

impl std::fmt::Display for ConversionFallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let format = match self.kept_format {
            SpecFormat::Xml => "XML",
            SpecFormat::Markdown | SpecFormat::Mixed => "Markdown",
        };
        write!(
            f,
            "{}@{}: {} kept as {format} (conversion failed: {})",
            self.package, self.version, self.file, self.reason
        )
    }
}

/// What [`apply_resolution_with_spec_format_and_slot_lifecycle_traced`] did —
/// for the caller to report.
///
/// [`apply_resolution_with_spec_format_and_slot_lifecycle_traced`]:
/// crate::install::apply_resolution_with_spec_format_and_slot_lifecycle_traced
#[derive(Debug)]
pub struct InstallOutcome {
    /// Dependency-slot paths materialised this run — a new or version-bumped
    /// dependency, or a present slot whose recorded footprint was reconciled.
    pub materialised: Vec<String>,
    /// Dependency-slot paths skipped — already present for the resolved
    /// version and source identity, trusted without materialising (PROP-011
    /// §2.3). Under `trust-presence` (the default), immutable sources need
    /// current representation while mutable sources also need a matching
    /// source hash in their valid record. Under `verify`, either kind lands
    /// here only after its payload checked out — and never when no
    /// [`SlotVerifier`] was supplied, preserving the rematerialise discipline.
    pub skipped: Vec<String>,
    /// One warn line per `verify`-mode slot whose hash diverged from the
    /// recorded one (naming the package and both hashes) — the slot was
    /// re-materialised; these lines are the record of why. Empty under
    /// `trust-presence` and on a clean `verify` pass.
    pub integrity_warnings: Vec<String>,
    /// Documents kept in their original format after a conversion failure.
    pub conversion_fallbacks: Vec<ConversionFallback>,
    /// Dependency-slot paths pruned — present before, absent from this
    /// resolution (a version bump, or a dropped dependency).
    pub pruned: Vec<String>,
    /// `rel_path` of every node whose boot artifacts were regenerated.
    pub nodes_regenerated: Vec<String>,
    /// One-shot post-install authority, deliberately excluded from the public
    /// reporting surface.
    pub(super) post_install_plan: Option<PostInstallPlan>,
    /// The undo log of this apply's slot changes, held until the caller has
    /// made the install durable. `None` once committed or undone.
    pub(super) rollback: Option<super::InstallRollback>,
}

impl InstallOutcome {
    /// Undo every dependency-slot change this apply made — placed slots
    /// removed, reconciled and pruned slots put back — for a caller whose
    /// later step (the lock write) failed. `observer` learns each undone
    /// slot through [`super::SlotLifecycle::rolled_back`]. The `Err` names the
    /// first undo step that failed; every other step was still attempted.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-011#materialise-diff"
    )]
    pub fn roll_back(&mut self, observer: Option<&dyn super::SlotLifecycle>) -> Result<(), String> {
        match self.rollback.take() {
            Some(mut rollback) => rollback.restore(observer, &self.materialised),
            None => Ok(()),
        }
    }

    /// Keep this apply's slot changes and release what [`Self::roll_back`]
    /// would have needed. Dropping the outcome does the same.
    pub fn commit(&mut self) {
        self.rollback = None;
    }

    /// Take the post-install plan produced by this install, at most once.
    ///
    /// `None` means either no dependency changed eligible payload or the plan
    /// was already taken. The returned value is consumed by
    /// [`super::run_post_install_slot_lifecycle`].
    pub fn take_post_install_plan(&mut self) -> Option<PostInstallPlan> {
        self.post_install_plan.take()
    }
}
