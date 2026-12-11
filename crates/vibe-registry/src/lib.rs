//! Registry access: resolve, fetch, cache.
//!
//! M0 shipped a local-directory registry laid out per
//! `VIBEVM-SPEC.md` §8.2:
//!
//! ```text
//! <registry>/<kind>/<name>/v<major>.<minor>.<patch>/vibe.toml
//! ```
//!
//! M1 adds git support via the same on-disk layout cloned under
//! `~/.vibe/registries/<hash>/clone/`. All git I/O goes through
//! [`git_backend::GitBackend`] — see
//! [`spec/modules/vibe-registry/PROP-001-git-backend.md`][prop].
//!
//! Spec: `VIBEVM-SPEC.md` §8.
//!
//! [prop]: ../../../vibevm/vibespecs/modules/vibe-registry/PROP-001-git-backend.xml

#![forbid(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-001#root");

use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::manifest::Manifest;
use vibe_core::{Group, PackageRef};

pub mod embedded_source;
pub mod git_backend;
pub mod git_failure;
pub mod git_package_registry;
pub mod git_registry;
pub mod http_admission;
pub mod index_client;
pub mod local_preview;
pub mod repo_packages;
pub mod source_candidates;
pub mod source_policy_provider;
pub mod subskill_witness;
pub mod templates;
pub mod vibepkg;
pub use http_admission::{ContactRefusal, HttpAdmission};
mod local_registry;
pub mod multi_registry_resolver;
mod registry_cache;
pub mod search;
pub mod short_name;
pub mod store;
pub mod vendor;

pub use embedded_source::{
    CachedEmbeddedSource, EmbeddedSourceError, cache_embedded_source, cache_embedded_source_with,
    cache_locked_embedded_source, cache_locked_embedded_source_with, lock_embedded_sources,
    lock_embedded_sources_with,
};
pub use git_backend::{GitBackend, GitError, ShellGit};
pub use git_failure::{GitFailureDetail, GitOperation, RegistryRoster, RegistryRosterRow};
mod registry_auth;
pub use git_package_registry::{
    GitPerPackageRegistry, PackageAcquisition, PreparedInPlace, RegistryRoute,
};
pub use git_registry::{GitMonorepoRegistry, RegistryMeta, default_cache_root};
pub use index_client::{
    BearerToken, BindingSite, IndexAuth, IndexClient, IndexError, IndexUrlResolution,
    IndexUrlSource, IndexVersion, ProbeOutcome, PurlLookupHit, PurlLookupResults, SearchHit,
    SearchResults, index_url_for, resolve_index_url,
};
pub use local_registry::LocalRegistry;
pub use multi_registry_resolver::{
    DEFAULT_OVERRIDE_REF, LockedUpdateAvailability, MultiRegistryResolver, MultiResolution,
    RefreshCatalog, RefreshReport, RefreshedEntry, RefreshedVia, RegistryRefresh,
    RegistryWalkAttempt, ResolutionPurpose, ResolvedPathDep, SkippedEntry, WalkAttemptStatus,
    localdir_path,
};
pub use registry_auth::{RegistryAuthInput, ResolvedRegistryAuth, resolve_registry_auth};
pub use short_name::{AliasCandidate, AliasTarget, NameLookup, ShortNameCandidates};

/// Uniform surface over all registry backends — [`LocalRegistry`] and
/// [`GitMonorepoRegistry`] both implement this trait. `vibe-install` and
/// `vibe-cli` consume registries exclusively through the trait so the
/// concrete backend can be chosen at CLI-argument-parse time.
///
/// The canonical implementation shape — answer the three questions
/// from whatever backing store you have (here: a registry that
/// carries no packages at all), then consume it as `&dyn Registry`:
///
/// ```
/// use std::path::Path;
/// use vibe_core::{Group, PackageRef};
/// use vibe_registry::{CachedPackage, Registry, RegistryError, ResolvedPackage};
///
/// struct EmptyRegistry;
///
/// impl Registry for EmptyRegistry {
///     fn list_versions(
///         &self,
///         group: &Group,
///         name: &str,
///     ) -> Result<Vec<semver::Version>, RegistryError> {
///         Err(RegistryError::UnknownPackage {
///             group: group.clone(),
///             name: name.to_owned(),
///         })
///     }
///     fn resolve(&self, pkgref: &PackageRef) -> Result<ResolvedPackage, RegistryError> {
///         let group = pkgref
///             .group
///             .clone()
///             .ok_or_else(|| RegistryError::UnqualifiedPkgref(pkgref.to_string()))?;
///         Err(RegistryError::UnknownPackage {
///             group,
///             name: pkgref.name.to_string(),
///         })
///     }
///     fn fetch(
///         &self,
///         resolved: &ResolvedPackage,
///         _store_root: &Path,
///     ) -> Result<CachedPackage, RegistryError> {
///         Err(RegistryError::UnknownPackage {
///             group: resolved.group.clone(),
///             name: resolved.name.clone(),
///         })
///     }
/// }
///
/// let reg: &dyn Registry = &EmptyRegistry;
/// let err = reg
///     .resolve(&PackageRef::parse("org.vibevm/wal").unwrap())
///     .unwrap_err();
/// assert!(matches!(err, RegistryError::UnknownPackage { .. }));
/// ```
pub trait Registry {
    fn list_versions(
        &self,
        group: &Group,
        name: &str,
    ) -> Result<Vec<semver::Version>, RegistryError>;

    fn resolve(&self, pkgref: &PackageRef) -> Result<ResolvedPackage, RegistryError>;

    fn fetch(
        &self,
        resolved: &ResolvedPackage,
        store_root: &Path,
    ) -> Result<CachedPackage, RegistryError>;
}

/// A package pinned to a concrete version, located in the registry on disk.
///
/// Built by [`Registry::resolve`]; constructible directly wherever the
/// pinned `(group, name, version)` identity and its source directory
/// are already known:
///
/// ```
/// use std::path::PathBuf;
/// use vibe_core::Group;
/// use vibe_registry::ResolvedPackage;
///
/// let resolved = ResolvedPackage {
///     group: Group::parse("org.vibevm").unwrap(),
///     name: "wal".to_string(),
///     version: semver::Version::parse("0.2.0").unwrap(),
///     source_dir: PathBuf::from("registry/org.vibevm/wal/v0.2.0"),
/// };
/// assert_eq!(resolved.version.to_string(), "0.2.0");
/// ```
#[derive(Debug, Clone)]
pub struct ResolvedPackage {
    /// Reverse-FQDN group — the identity qualifier (PROP-008 §2.2). With
    /// `name` it forms the `(group, name)` identity the registry resolves
    /// by; `kind` is metadata, read off the manifest once fetched.
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    /// Absolute path to the package's source directory inside the registry.
    pub source_dir: PathBuf,
}

/// A resolved package inserted into the machine-global store
/// (`~/.vibe/cache/<group>/<name>/v<version>/`, PROP-010 §2.7).
///
/// Produced by [`Registry::fetch`]; the manifest comes off the cached
/// copy and always carries a `[package]` table (guarded at every
/// construction site, which is what makes [`CachedPackage::package_meta`]
/// sound):
///
/// ```
/// use std::path::PathBuf;
/// use vibe_core::Group;
/// use vibe_core::manifest::Manifest;
/// use vibe_registry::{CachedPackage, ResolvedPackage};
///
/// let manifest = Manifest::parse_str(
///     "[package]\ngroup = \"org.vibevm\"\nname = \"wal\"\nkind = \"flow\"\nversion = \"0.2.0\"\n",
/// )
/// .unwrap();
/// let cached = CachedPackage {
///     template: None,
///     via_channel: None,
///     locked_selection: None,
///     route_publication: vibe_core::RoutePublication::Local,
///     recorded_source_kind: None,
///     store_reused: None,
///     acquisition: None,
///     resolved: ResolvedPackage {
///         group: Group::parse("org.vibevm").unwrap(),
///         name: "wal".to_string(),
///         version: semver::Version::parse("0.2.0").unwrap(),
///         source_dir: PathBuf::from("registry/org.vibevm/wal/v0.2.0"),
///     },
///     cache_dir: PathBuf::from("~/.vibe/cache/org.vibevm/wal/v0.2.0"),
///     manifest,
///     content_hash: "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
///         .to_string(),
///     source_uri: "file:///registry/org.vibevm/wal/v0.2.0".to_string(),
///     fetched_from: None,
///     registry_name: Some("main".to_string()),
///     source_ref: Some("v0.2.0".to_string()),
///     resolved_commit: None,
///     overridden: false,
///     is_git_source: false,
///     is_path_source: false,
///     is_embedded: false,
///     is_local: false,
///     via_redirect: None,
/// };
/// assert_eq!(cached.package_meta().version.to_string(), "0.2.0");
/// ```
#[derive(Debug, Clone)]
pub struct CachedPackage {
    /// The lock record of a template-produced version (PROP-075
    /// `#TEMPLATE-LOCK-RECORD`): the template revision, the hash of the
    /// full render's bytes, the hash of the digest document, and the two
    /// URLs as they were resolved after remap. `None` for every
    /// concretely published package.
    pub template: Option<vibe_core::manifest::LockedTemplate>,
    /// The channel the requirement that selected this package was lowered
    /// through (PROP-075 `#CHANNEL-SYNTAX`), so the lock row records it
    /// and `vibe update` re-lowers. `None` for an ordinary requirement.
    pub via_channel: Option<String>,
    /// Selection kind retained by the lock when acquisition reads the store.
    /// Explicit held source authority. Some preserves even an absent source kind;
    /// None retains the incumbent new-source/store evidence rules.
    pub locked_selection: Option<crate::multi_registry_resolver::LockedSelection>,
    /// Runtime report scope; never authority to select a source or send credentials.
    pub route_publication: vibe_core::RoutePublication,
    pub recorded_source_kind: Option<vibe_core::manifest::SourceKind>,
    /// Whether the acquisition reused an existing store entry, when observed.
    pub store_reused: Option<bool>,
    /// Observed source read route; never a claim of network contact.
    pub acquisition: Option<vibe_wire::generated::shared::SourceAcquisition>,
    pub resolved: ResolvedPackage,
    /// Absolute path to the cache directory (contents are a verbatim copy of
    /// `resolved.source_dir`).
    pub cache_dir: PathBuf,
    /// Parsed manifest from the cached copy.
    pub manifest: Manifest,
    /// `sha256:<hex>` content hash over every file in the package, using
    /// relative paths for stability. The **identity** half of the
    /// `(group, name, version, content_hash)` tuple per PROP-002 §2.1.
    pub content_hash: String,
    /// Source URI recorded in the lockfile under the `source_url` field.
    /// Informational — package identity does not depend on this string.
    pub source_uri: String,
    /// The URL or path a remap row or a `[[mirror]]` actually served these
    /// bytes from, when it differs from `source_uri`
    /// (`PROP-066#provenance`). `None` when the canonical origin served
    /// it — which is the common case, and the reason this is an `Option`
    /// rather than a copy of `source_uri`: the interesting fact is that
    /// the bytes came from somewhere else. Nothing in a manifest or a
    /// lock is rewritten to this URL; it is recorded beside the canonical
    /// one so a lock stays portable between networks.
    pub fetched_from: Option<String>,
    /// Name of the `[[registry]]` entry in `vibe.toml` that served this
    /// package. `None` for `LocalRegistry` (`--registry <path>`), the
    /// legacy monorepo `GitMonorepoRegistry`, and packages resolved through
    /// `[[override]]`.
    pub registry_name: Option<String>,
    /// Git ref the content was fetched at — typically `v<version>` for
    /// per-package registries; the override's ref for `[[override]]`-resolved
    /// packages. `None` for non-git sources (file://, M0 local-directory).
    pub source_ref: Option<String>,
    /// Commit hash the ref resolved to at fetch time — `git rev-parse HEAD`
    /// of the clone at the requested tag, read via [`GitBackend::head_commit`].
    /// Populated by the per-package registry fetch path and recorded in the
    /// lockfile so a re-clone reconstructs identical content, including every
    /// submodule's gitlink (PROP-021 §2.4), and an `in-place` slot's identity
    /// is its commit (PROP-022 §2.5). `None` for non-git registries (file://,
    /// M0 local-directory) and the legacy monorepo path — no upstream commit
    /// to pin — and for any backend whose `head_commit` returns `None`.
    pub resolved_commit: Option<String>,
    /// `true` iff this package was resolved through a `[[override]]`
    /// entry rather than the registry layer.
    pub overridden: bool,
    /// `true` iff this package was resolved through a `[requires.packages]`
    /// table-form git-source declaration (PROP-002 §2.4.1) rather than
    /// the registry walk or `[[override]]`. Mutually exclusive with
    /// `overridden`. Lockfile maps this to `source_kind = "git"`.
    pub is_git_source: bool,

    /// `true` iff this package was resolved through a `[requires.packages]`
    /// table-form path-source declaration (PROP-007 §2.5) — a package in
    /// a local directory, typically a sibling workspace member — rather
    /// than the registry walk, `[[override]]`, or git-source. Mutually
    /// exclusive with `overridden` and `is_git_source`. Lockfile maps
    /// this to `source_kind = "path"`, and `source_uri` then carries the
    /// member's path relative to the workspace root — never a URL, never
    /// an absolute path.
    pub is_path_source: bool,

    /// `true` iff this package was resolved from the source-linked
    /// embedded registry (PROP-030 §2) — the in-tree `packages/` of a
    /// source-installed `vibe`. Mutually exclusive with `overridden`,
    /// `is_git_source`, `is_path_source`, and `is_local`. Lockfile maps
    /// this to `source_kind = "embedded"`, keying the reproducibility guard.
    pub is_embedded: bool,

    /// `true` iff this package was resolved from the project-local
    /// `packages/` (PROP-030 §3.3) — the in-tree `packages/` of the
    /// *current* project, not of a vibe install. Mutually exclusive with
    /// `overridden`, `is_git_source`, `is_path_source`, and `is_embedded`.
    /// Lockfile maps this to `source_kind = "local"`. Unlike `is_embedded`,
    /// a project-local entry is portable (every checkout of the project
    /// carries the same `packages/`), so the reproducibility guard does
    /// NOT key on this variant.
    pub is_local: bool,

    /// When this package was resolved via a registry stub that
    /// redirected to an external URL (PROP-002 §2.4.2), the **stub**
    /// URL is recorded here while `source_uri` carries the **target**
    /// URL. `None` for direct registry / git-source / override
    /// resolutions. Lockfile mirrors this verbatim into
    /// `LockedPackage.via_redirect`.
    pub via_redirect: Option<String>,
}

mod source_evidence;
pub use source_evidence::{binding_source_evidence, locked_source_evidence, source_hosting};

impl CachedPackage {
    /// A `CachedPackage` always holds a publishable `[package]` manifest.
    ///
    /// Every construction site of `CachedPackage` reads a manifest off a
    /// fetched registry package and guards `manifest.package.is_some()`
    /// before building the struct, so this accessor's `.expect()` is
    /// sound — a fetched registry package always carries a `[package]`
    /// table.
    #[spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "no-unwrap-in-domain: every CachedPackage construction site guards \
                  manifest.package.is_some() before building the struct, so the \
                  accessor's expect is a checked invariant; returning Result would \
                  force every reader of an already-validated package through error \
                  plumbing for a state the constructors exclude"
    )]
    pub fn package_meta(&self) -> &vibe_core::manifest::PackageMeta {
        self.manifest
            .package
            .as_ref()
            .expect("a fetched registry package always carries a [package] table")
    }
}

/// What [`GitPerPackageRegistry::materialise_in_place`](crate::GitPerPackageRegistry)
/// produced: the in-place slot is already populated on disk (a fresh clone or
/// an incremental `git fetch`), so these are the records the install layer
/// needs to write the lockfile entry and compose boot (PROP-022 §2.4/§2.5).
///
/// ```
/// use vibe_core::manifest::Manifest;
/// use vibe_registry::InPlaceMaterialised;
///
/// // The install layer reads these back off a freshly-placed in-place slot.
/// let manifest = Manifest::parse_str(
///     "[package]\ngroup = \"org.vibevm\"\nname = \"giant\"\nkind = \"feat\"\nversion = \"1.0.0\"\nmaterialization = \"in-place\"\n",
/// )
/// .unwrap();
/// let placed = InPlaceMaterialised {
///     source_uri: "https://example.test/giant.git".to_string(),
///     source_ref: "v1.0.0".to_string(),
///     resolved_commit: Some("9e3c1f0a".to_string()),
///     content_hash: "sha256:1d3a…".to_string(),
///     changed: true,
///     manifest,
/// };
/// // Identity is the resolved commit (§2.5); the tag rode along for the lockfile.
/// assert_eq!(placed.source_ref, "v1.0.0");
/// assert!(placed.manifest.package.is_some());
/// ```
#[derive(Debug, Clone)]
pub struct InPlaceMaterialised {
    /// Canonical per-package source URL — the lockfile's `source_url`.
    pub source_uri: String,
    /// The version tag the slot was placed at (`v<version>`).
    pub source_ref: String,
    /// The commit the tag resolved to — the in-place identity (§2.5).
    pub resolved_commit: Option<String>,
    /// `sha256:<hex>` over the resolved commit — the lockfile `content_hash`
    /// for an in-place slot (a cheap, stable commit-derived hash, never a tree
    /// walk; identity is the commit). `sha256:` of the empty string when the
    /// backend reported no commit.
    pub content_hash: String,
    /// Whether this placement created the clone, moved HEAD, or repaired
    /// tracked/untracked/ignored working-tree state.
    pub changed: bool,
    /// The slot's manifest, read back after placement.
    pub manifest: vibe_core::manifest::Manifest,
}

mod error;
mod hash_recipe;
mod shippable;

pub use error::{
    AllVersionsUnusableDetail, LockedContentMismatchDetail, RegistryError, StoreEntryMismatchDetail,
};
// The ordering half of the recipe is public for the same reason `vibe-index`
// publishes its copy: the property "recipe 1's order does not depend on the
// host separator" is provable only against a function callable without a
// filesystem, and a guarantee that holds for one of two lockstep copies is a
// guarantee about neither.
pub use hash_recipe::{RecipeId, order_entries, order_paths};
pub(crate) use shippable::copy_dir_recursive;
pub use shippable::{
    compute_content_hash, compute_content_hash_with, compute_copy_content_hash_with,
    compute_portable_content_hash,
};
pub use store::{
    InsertOutcome, entry_dir, insert_from, list_all, list_older_than, list_versions, lookup,
    record_hash, recorded_hash, remove_all, remove_entry, remove_name, store_root,
};

#[cfg(test)]
mod http_admission_tests;

/// Spot endpoint selection and redirect admission.
pub mod spot;
