//! Multi-registry resolver — PROP-002.
//!
//! Sits on top of one or more [`GitPerPackageRegistry`] instances and dispatches
//! resolution / fetch through the priority + override + (eventually) mirror
//! decision tree pinned in [PROP-002 §2.2 / §2.3 / §2.4](../../../vibevm/vibespecs/modules/vibe-registry/PROP-002-decentralized-registry.xml).
//!
//! Decision order on `resolve(pkgref)`:
//!
//! 1. **`[[override]]` first.** If `vibe.toml` carries an override for this
//!    pkgref, the registry layer is bypassed entirely. The override's
//!    `source_url` / `ref` is fetched directly; the version is taken
//!    verbatim from the manifest at that ref. `overridden = true` ends up
//!    in the lockfile so `vibe list --overrides` and audit tooling can
//!    surface it.
//!
//! 2. **`[[registry]]` array, in priority order.** The first registry
//!    whose [`GitPerPackageRegistry::resolve`] succeeds wins. If a registry
//!    answers `UnknownPackage` (the package repo simply does not exist
//!    under that org URL), we fall through to the next. Other errors
//!    (network, auth, malformed manifest) bubble up immediately — those
//!    are not "package missing", they are operational failures the user
//!    should see.
//!
//! 3. **Mirror chain per registry** — schema-wired in this commit, runtime
//!    dispatch lands together with content-hash cross-source verification
//!    in M1.6 (Phase B). [`MultiRegistryResolver::mirrors_for`] exposes
//!    the priority-sorted list so downstream code is ready when fetch
//!    learns to consult it.
//!
//! `MultiResolution` and `MultiCached` enrich the registry-trait return
//! types with provenance (`registry_name`, `source_url`, `source_ref`,
//! `overridden`) — exactly what lockfile schema v2 needs to fill on each
//! install. Callers that only need the M0-shape `ResolvedPackage` /
//! `CachedPackage` continue to use them via the `.resolved` / `.cached`
//! field on the wrapper.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#registry-model");

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vibe_core::manifest::{
    GitPackageDep, Lockfile, Manifest, MirrorSection, OverrideSection, RedirectFile, RefPolicy,
    RegistrySection, parse_redirect_bytes,
};
use vibe_core::{Group, PackageRef, VersionSpec};

use crate::git_backend::{GitBackend, GitError, ShellGit};
use crate::git_package_registry::GitPerPackageRegistry;
use crate::registry_cache::{DEFAULT_FRESHNESS_SECS, default_cache_root, strip_git_plus_prefix};
use crate::short_name::{NameLookup, ShortNameCandidates};
use crate::{
    CachedPackage, GitMonorepoRegistry, InPlaceMaterialised, LocalRegistry, RegistryError,
    ResolvedPackage, compute_content_hash, store,
};

mod attempt;
mod catalog;
pub use catalog::{RegistryCatalogProvider, RegistryDeclarations};
mod clone_chain;
mod construction;
mod direct;
mod dispatch;
mod retained;
pub use direct::DirectSourceLease;
mod home_refresh;
mod locked;
mod offline;
pub use locked::{LockedSelection, LockedUpdateAvailability};
mod override_resolve;
mod policy_admission;
pub use policy_admission::{
    DISABLED_BY_POLICY_MARK, DisabledRegistry, disabled_registry, effective_primary,
};
mod redirect_follow;
mod refresh;
mod resolution;
mod source;
mod source_candidates;
mod spot_source;
pub use crate::spot::accounts::SpotLoginHook;
pub use spot_source::SpotRegistrySource;
mod sources;
mod walk;

pub use attempt::{RegistryWalkAttempt, WalkAttemptStatus};
#[cfg(test)]
pub(crate) use clone_chain::clone_chain;
pub use home_refresh::{RefreshCatalog, RegistryRefresh};
pub use refresh::{RefreshReport, RefreshedEntry, RefreshedVia, SkippedEntry};
pub use resolution::{MultiResolution, ResolvedPathDep};
pub use source::{LocalRegistrySource, MonorepoRegistrySource, RegistrySource, localdir_path};
pub(crate) use source::{is_local_directory_url, local_path_from_url};
pub use walk::ResolutionPurpose;

/// Default ref for `[[override]]` entries that omit `ref`. Most adopters
/// will pin a tag or branch explicitly; `main` is the practical default
/// for "just take HEAD on the canonical line".
pub const DEFAULT_OVERRIDE_REF: &str = "main";

/// Resolver coordinating an ordered set of [`GitPerPackageRegistry`]
/// instances plus the cross-cutting `[[mirror]]` and `[[override]]`
/// layers from `vibe.toml`.
pub struct MultiRegistryResolver {
    catalog: catalog::Catalog,
    mirrors: Vec<MirrorSection>,
    overrides: HashMap<String, OverrideSection>,
    /// Git-source declarations from `[requires.packages]` table-form
    /// (PROP-002 §2.4.1), keyed by `<group>/<name>` qualified-name
    /// (PROP-008). Resolution order (resolve()): override > path-source
    /// > git-source > registry-walk.
    git_packages: HashMap<String, GitPackageDep>,
    /// Path-source declarations from `[requires.packages]` table-form
    /// (PROP-007 §2.5), keyed by `<group>/<name>` qualified-name
    /// (PROP-008). Sits one notch above git-source in the resolution
    /// order — a pkgref present here wins over a same-pkgref git-source
    /// declaration.
    path_packages: HashMap<String, ResolvedPathDep>,
    backend: Arc<dyn GitBackend>,
    policy_provider: Option<Arc<dyn crate::source_policy_provider::SourcePolicyProvider>>,
    metadata_store_root: Option<PathBuf>,
    cache_root: PathBuf,
    /// Strict-auth posture — when `true`, a 401 / 403 against a
    /// public (`auth = "none"`) registry is treated as a halt
    /// instead of a walk-to-next, even though the §2.3.1 default
    /// for that combination is fall-through. Useful in CI / cron
    /// where the operator wants to gate "private install must
    /// come from the private registry; if the private registry is
    /// down or its 401 leaks through to a fallback, fail loudly
    /// rather than silently picking up a public substitute."
    /// Toggled by `MultiRegistryResolver::with_strict_auth`.
    strict_auth: bool,
    /// Offline posture (PROP-010 §2.6, `RESOLVER-OFFLINE-MODE`): when
    /// `true`, resolution runs against the machine store — version
    /// candidates and dependency manifests are read from the store
    /// (`as of its last refresh`), plus the local `file://` sources,
    /// which never touch the network — and NO `git fetch` / `ls-remote`
    /// / archive call is made. A store miss is a hard error naming the
    /// package and the recovery recipes (`OFFLINE-HARD-ERROR`).
    /// Toggled by [`MultiRegistryResolver::with_offline`].
    offline: bool,
    refresh_store: bool,
    spot_settings_dir: Option<PathBuf>,
    spot_login_hook: Option<Arc<dyn SpotLoginHook>>,
    spot_transport: Option<Arc<dyn crate::spot::transport::TelegramTransport>>,
    /// The machine store root this resolver reads (PROP-010 §2.7) —
    /// handed in as a builder parameter (not resolved in place) so
    /// resolver tests isolate the store by parameter, the same way the
    /// whole store layer does; production callers pass
    /// [`store::store_root`].
    store_root: Option<PathBuf>,
    candidate_owner: Arc<()>,
    /// The project's lockfile entries, keyed by `<group>/<name>` — the
    /// provenance channel for store-backed resolutions: a store hit is
    /// authoritative for AVAILABILITY, but `source_uri` still comes
    /// from the existing lock record (the availability case is a
    /// re-resolve of an earlier install; minting a new `store://`
    /// wire value would be an owner act). Toggled by
    /// [`MultiRegistryResolver::with_locked_packages`].
    locked: HashMap<String, vibe_core::manifest::LockedPackage>,
    locked_updates: bool,
    /// Held coordinates an explicit install request moves to a new version at
    /// their locked source (`vibe install <pkg>@<req>`), never reselected.
    locked_update_keys: std::collections::HashSet<String>,
    project_overrides: HashMap<String, OverrideSection>,
    locked_checkouts: HashMap<String, PathBuf>,
    /// `vibe reinstall --force`: held replay acquires from the locked source
    /// instead of reusing a verified store entry.
    forced_refetch: bool,
    /// Held coordinates whose locked directory is a mutable in-workspace
    /// working tree: refreshed from that directory, never from the store.
    mutable_locked: std::collections::HashSet<String>,
    /// Invocation-owned observation tree. Default is inert; construction
    /// roots opt in with [`Self::with_progress`].
    progress: vibe_core::progress::Progress,
    /// Remote registries' «not here» answers, replayed for the rest of
    /// this resolver's run so a package is asked of each remote once
    /// (PROP-002 `#registry-model`, B-199).
    misses: walk::RemoteMisses,
}

impl MultiRegistryResolver {
    /// Direct constructor — every input handed in already-built. Used by
    /// tests and callers that want to substitute a specific backend. The git
    /// subset (`registries`) is derived from `sources` so the two never
    /// disagree.
    pub fn new(
        sources: Vec<RegistrySource>,
        mirrors: Vec<MirrorSection>,
        overrides: Vec<OverrideSection>,
        backend: Arc<dyn GitBackend>,
        cache_root: PathBuf,
    ) -> Self {
        let overrides = overrides
            .into_iter()
            .map(|o| (o.pkgref.clone(), o))
            .collect();
        MultiRegistryResolver {
            catalog: catalog::Catalog::opened(sources),
            mirrors,
            overrides,
            git_packages: HashMap::new(),
            path_packages: HashMap::new(),
            backend,
            policy_provider: None,
            metadata_store_root: None,
            cache_root,
            strict_auth: false,
            offline: false,
            refresh_store: false,
            spot_settings_dir: None,
            spot_transport: None,
            spot_login_hook: None,
            store_root: None,
            candidate_owner: Arc::new(()),
            locked: HashMap::new(),
            locked_updates: false,
            locked_update_keys: Default::default(),
            project_overrides: HashMap::new(),
            locked_checkouts: HashMap::new(),
            forced_refetch: false,
            mutable_locked: Default::default(),
            progress: vibe_core::progress::Progress::default(),
            misses: walk::RemoteMisses::default(),
        }
    }

    /// Permit replacement of a stale store entry after validating its replacement.
    pub fn with_refresh_store(mut self, refresh: bool) -> Self {
        self.refresh_store = refresh;
        self
    }

    /// Attach the invocation-owned progress tree used by registry operations.
    pub fn with_progress(mut self, progress: vibe_core::progress::Progress) -> Self {
        // The index clients were built by the probe, before this call; the
        // invocation's journal reaches their catalog downloads from here
        // (`PROP-068#coverage`).
        if let Some(transfers) = progress.transfers() {
            for registry in self.catalog.initialized_registries() {
                registry.attach_index_transfers(transfers.clone());
            }
            self.catalog.attach_selected_transfers(transfers);
            // …and the clones no observation surrounds (`PROP-068#git`);
            // the public registries' anonymous backends share its journal.
            self.backend.attach_transfers(transfers);
        }
        self.progress = progress;
        self
    }

    /// Plumb in the git-source declarations from `vibe.toml`'s
    /// `[requires.packages]` table-form (PROP-002 §2.4.1). Builder-style
    /// so existing call-sites of `from_manifest` / `open` / `new` that
    /// don't yet thread git-source deps stay source-compatible.
    ///
    /// Keyed by `<group>/<name>` qualified-name (PROP-008) so a
    /// `pkgref.qualified_name()` lookup hits.
    pub fn with_git_packages(mut self, deps: Vec<GitPackageDep>) -> Self {
        self.candidate_owner = Arc::new(());
        self.git_packages = deps
            .into_iter()
            .map(|d| (format!("{}/{}", d.group, d.name), d))
            .collect();
        self
    }

    /// Read-only view of the registered git-source declarations.
    pub fn git_packages(&self) -> &HashMap<String, GitPackageDep> {
        &self.git_packages
    }

    /// Plumb in the path-source declarations from `vibe.toml`'s
    /// `[requires.packages]` table-form (PROP-007 §2.5). Builder-style,
    /// mirroring [`Self::with_git_packages`] — existing call-sites that
    /// don't thread path-source deps stay source-compatible. Each
    /// [`ResolvedPathDep`] arrives with `package_dir` / `workspace_rel`
    /// already computed by the workspace layer; the resolver does no
    /// filesystem path arithmetic itself.
    pub fn with_path_packages(mut self, deps: Vec<ResolvedPathDep>) -> Self {
        self.candidate_owner = Arc::new(());
        self.path_packages = deps
            .into_iter()
            .map(|d| (format!("{}/{}", d.group, d.name), d))
            .collect();
        self
    }

    /// Read-only view of the registered path-source declarations.
    pub fn path_packages(&self) -> &HashMap<String, ResolvedPathDep> {
        &self.path_packages
    }

    /// Toggle strict-auth posture (see field docs / PROP-002 §2.3.1
    /// strict-auth corollary). Builder-style consume-and-return.
    pub fn with_strict_auth(mut self, strict: bool) -> Self {
        self.candidate_owner = Arc::new(());
        self.strict_auth = strict;
        self
    }

    /// Toggle the offline posture (PROP-010 §2.6,
    /// `RESOLVER-OFFLINE-MODE`): resolution and fetch become
    /// satisfiable entirely from local sources — the machine store
    /// plus `file://` registries — and never run `git fetch` /
    /// `ls-remote` / archive. Anything not available locally is a
    /// hard error with an actionable message (PROP-010 §2.5,
    /// `OFFLINE-HARD-ERROR`). Builder-style consume-and-return.
    pub fn with_offline(mut self, offline: bool) -> Self {
        self.candidate_owner = Arc::new(());
        self.offline = offline;
        self
    }

    /// Whether the resolver is in the offline posture. The CLI
    /// surface reads this to confirm the toggle flowed through.
    pub fn offline(&self) -> bool {
        self.offline
    }

    /// Hand in the machine store root this resolver reads (PROP-010
    /// §2.7). A builder parameter, not an in-place resolve, so tests
    /// isolate the store by parameter — the same discipline the whole
    /// store layer uses; production callers pass `store::store_root()?`.
    pub fn with_store_root(mut self, root: PathBuf) -> Self {
        self.candidate_owner = Arc::new(());
        self.store_root = Some(root);
        self
    }

    /// Hand in the project's lockfile entries — the provenance channel
    /// for store-backed resolutions (PROP-010 §2.6): a store hit is
    /// authoritative for availability, but `source_uri` comes from the
    /// existing lock record; a package in no registry and in no lock
    /// entry is NOT rescued by the store. Builder-style.
    pub fn with_locked_packages(mut self, locked: Vec<vibe_core::manifest::LockedPackage>) -> Self {
        self.candidate_owner = Arc::new(());
        self.locked = locked
            .into_iter()
            .map(|p| (format!("{}/{}", p.group, p.name), p))
            .collect();
        self
    }

    /// Whether the resolver is in strict-auth mode. Tests + the
    /// CLI surface read this to confirm the toggle flowed through.
    pub fn strict_auth(&self) -> bool {
        self.strict_auth
    }

    pub fn registries(&self) -> Result<&[Arc<GitPerPackageRegistry>], RegistryError> {
        self.catalog.registries(self)
    }

    /// The ordered walk list — git and local-directory sources in declared
    /// `[[registry]]` order. The four core operations iterate this; the
    /// git-only operations use [`Self::registries`] (the git subset).
    pub fn sources(&self) -> Result<&[RegistrySource], RegistryError> {
        self.catalog.sources(self)
    }

    /// The active template of `<group>/<name>` as the first **indexed
    /// per-package** registry that carries one reports it, in declared
    /// order (PROP-075 `#TEMPLATE-IN-A-REPO`).
    ///
    /// Only the per-package-git shape answers here: a `localdir` or
    /// `monorepo` registry has a directory root, and that shape is read
    /// through `TemplateLayer::for_directory` by the caller that has the
    /// root. This is the shape with no root, which is why it needs its
    /// own walk rather than one more root in the enumeration.
    ///
    /// `Ok(None)` means no configured per-package registry names a
    /// template revision for the package — the ordinary case.
    pub fn active_template(
        &self,
        group: &vibe_core::Group,
        name: &str,
    ) -> Result<Option<crate::templates::RepoTemplate>, RegistryError> {
        self.active_template_with_query(group, name, Default::default())
    }

    /// Discover a template with an explicit version-list query.
    pub fn active_template_with_query(
        &self,
        group: &vibe_core::Group,
        name: &str,
        query: crate::templates::DomainQuery,
    ) -> Result<Option<crate::templates::RepoTemplate>, RegistryError> {
        for source in self.sources()? {
            let RegistrySource::Git(registry) = source else {
                continue;
            };
            match registry.active_template_with_query(group, name, query) {
                Ok(Some(found)) => return Ok(Some(found)),
                Ok(None) => continue,
                // A registry that cannot answer is not a reason to fail
                // the listing: the next one may carry the package, and a
                // package no registry carries is `None` as before.
                Err(RegistryError::UnknownPackage { .. }) => continue,
                Err(error) => {
                    tracing::debug!(
                        target: "vibe_registry::templates",
                        "{group}/{name}: template discovery in a per-package registry failed \
                         ({error}); trying the next registry"
                    );
                    continue;
                }
            }
        }
        Ok(None)
    }

    /// Index-backed enumeration of the groups publishing a package of
    /// this bare `name` (PROP-008 §2.6). For each configured registry
    /// that exposes an index, fetch the `by-name/<name>.json` candidate
    /// set and union every `group`. Registries without an index
    /// contribute nothing — a remote git host cannot be enumerated
    /// cheaply (PROP-005 §1), which is precisely why short-name
    /// resolution needs the index layer.
    ///
    /// **This is not the short-name resolution candidate set.** Since
    /// the owner's 2026-11-12 ruling a bare spelling resolves only when
    /// a registry ISSUED it (`##ISSUED-NAMES-ONLY`); the list this
    /// returns is what a refusal prints so the operator can copy a
    /// qualified name. [`Self::resolve_short_name`] is resolution.
    ///
    /// Ordinary per-registry index errors are logged and skipped; typed
    /// contact refusals propagate. One unreachable index must not block resolution
    /// against the others. The returned groups are de-duplicated and
    /// sorted.
    pub fn groups_publishing_name(&self, name: &str) -> Result<Vec<Group>, RegistryError> {
        Ok(self.resolve_short_name(name)?.named)
    }

    /// The spellings the walked registries have ISSUED for `name`, with
    /// the groups that merely publish it beside them (PROP-008 §2.6).
    ///
    /// The same walk, the same one GET per registry, the same skip
    /// rules — a registry the effective source policy excluded is
    /// already absent from `sources()`/`registries()` and is therefore
    /// never asked about an alias either. The two halves no longer
    /// compete ([`ShortNameCandidates::gather`]): a package bearing the
    /// spelling is not a candidate, so it displaces nothing, and an
    /// issued spelling may equal the package's own name.
    pub fn resolve_short_name(&self, name: &str) -> Result<ShortNameCandidates, RegistryError> {
        let mut answers: Vec<(String, NameLookup)> = Vec::new();
        for reg in self.registries()? {
            let Some(client) = reg.discover_index()? else {
                continue;
            };
            match client.name_lookup(name) {
                Ok(found) => answers.push((reg.name().to_string(), found)),
                Err(crate::IndexError::ContactRefused(refusal)) => return Err(refusal.into()),
                Err(e) => {
                    tracing::debug!(
                        target: "vibe_registry::multi_registry_resolver",
                        package = %name,
                        error = %e,
                        "index short-name lookup failed; skipping this registry"
                    );
                }
            }
        }
        // A directory-layout registry (`localdir`, `monorepo`) answers from
        // its own index (PROP-002 `#registry-index`).
        for source in self.sources()? {
            let local = match source {
                RegistrySource::Local(local) => &local.registry,
                RegistrySource::Monorepo(mono) => match mono.local() {
                    Ok(local) => local,
                    Err(RegistryError::ContactRefused(refusal)) => return Err(refusal.into()),
                    Err(e) => {
                        tracing::debug!(
                            target: "vibe_registry::multi_registry_resolver",
                            package = %name,
                            error = %e,
                            "monorepo short-name lookup failed; skipping this registry"
                        );
                        continue;
                    }
                },
                RegistrySource::Git(_) | RegistrySource::Spot(_) => continue,
            };
            answers.push((source.name().to_string(), local.indexed_name_lookup(name)?));
        }
        Ok(ShortNameCandidates::gather(answers))
    }

    pub fn with_source_policy_provider(
        mut self,
        provider: Arc<dyn crate::source_policy_provider::SourcePolicyProvider>,
    ) -> Self {
        self.candidate_owner = Arc::new(());
        self.policy_provider = Some(provider);
        self
    }
    pub fn source_choice_mode(&self) -> crate::source_candidates::SourceChoiceMode {
        self.policy_provider.as_ref().map_or(
            crate::source_candidates::SourceChoiceMode::LegacyKnown,
            |p| p.source_choice_mode(),
        )
    }
    /// One retained source owner; unrelated rows are not opened.
    pub fn selected_registry_source(
        &self,
        name: &str,
    ) -> Result<Arc<RegistrySource>, RegistryError> {
        self.catalog.selected(self, name)
    }
    /// Declared rows, including disabled entries; no source is opened.
    pub fn declared_registry_rows(&self) -> Result<Vec<RegistrySection>, RegistryError> {
        self.catalog.declared_registry_rows(self)
    }
    /// The declared registries the effective source policy disables
    /// (PROP-073 `#SOURCE-POLICY`). They are absent from [`Self::sources`]
    /// and [`Self::registries`] and are never opened or contacted; this is
    /// how a caller names them in a report or an error. The declarations
    /// themselves stay exactly as the operator wrote them.
    pub fn disabled_registries(&self) -> Result<&[DisabledRegistry], RegistryError> {
        self.catalog.disabled_registries(self)
    }
    pub fn source_policy_for_new_selection(
        &self,
    ) -> Result<Arc<vibe_core::manifest::EffectiveSourcePolicy>, RegistryError> {
        match &self.policy_provider {
            Some(provider) => provider.policy(),
            None => Ok(Arc::new(
                vibe_core::manifest::EffectiveSourcePolicy::default(),
            )),
        }
    }
    pub fn with_metadata_store_root(mut self, root: PathBuf) -> Self {
        self.candidate_owner = Arc::new(());
        self.metadata_store_root = Some(root);
        self
    }
    pub fn mirrors(&self) -> Result<&[MirrorSection], RegistryError> {
        self.catalog.mirrors(self)
    }
    pub fn overrides(&self) -> Result<&HashMap<String, OverrideSection>, RegistryError> {
        self.catalog.overrides(self)
    }
    pub fn mirrors_for(&self, registry_name: &str) -> Result<Vec<&MirrorSection>, RegistryError> {
        let mut values: Vec<_> = self
            .mirrors()?
            .iter()
            .filter(|m| m.of == registry_name || m.of == "*")
            .collect();
        values.sort_by_key(|m| m.priority);
        Ok(values)
    }
}

fn ensure_clone_at(
    backend: &dyn GitBackend,
    url: &str,
    refname: &str,
    clone_dir: &Path,
) -> Result<(), RegistryError> {
    if clone_dir.join(".git").exists() {
        backend.update_data(clone_dir, refname)?;
        return Ok(());
    }
    if clone_dir.exists() {
        std::fs::remove_dir_all(clone_dir).map_err(|source| RegistryError::Io {
            path: clone_dir.to_path_buf(),
            source,
        })?;
    }
    if let Some(parent) = clone_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|source| RegistryError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    backend.bootstrap_data(strip_git_plus_prefix(url), refname, clone_dir)?;
    Ok(())
}

/// Shared fixtures for this module's submodule tests — the canned
/// [`GitBackend`] fake plus section / resolver builders.
#[cfg(test)]
#[path = "test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "offline_tests.rs"]
mod offline_tests;

#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod catalog_tests;
