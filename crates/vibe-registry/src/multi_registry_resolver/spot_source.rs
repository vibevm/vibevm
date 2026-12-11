//! Spot source identity and verified local replay (PROP-086).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE");
use super::*;
use crate::spot::wire::canonical_package_content_sha256;

/// Verify the bytes, names and executable bits with the Spot wire recipe.
/// A machine-store sidecar uses a different recipe and is not a Spot pin.
pub(super) fn verify_spot_tree(
    directory: &Path,
    package: &ResolvedPackage,
    expected: Option<&str>,
) -> Result<String, RegistryError> {
    let digest =
        canonical_package_content_sha256(directory).map_err(|_| RegistryError::MalformedMeta {
            path: directory.into(),
            reason: "cannot verify the cached Spot package tree (PROP-086#SPOT-RESOLVE)".into(),
        })?;
    let actual = format!("sha256:{digest}");
    if let Some(expected) = expected.filter(|expected| *expected != actual) {
        return Err(RegistryError::LockedContentMismatch {
            detail: Box::new(crate::LockedContentMismatchDetail {
                group: package.group.to_string(),
                name: package.name.clone(),
                version: package.version.clone(),
                expected: expected.into(),
                actual,
            }),
        });
    }
    Ok(actual)
}

use crate::spot::{
    catalog::{SpotCatalogClient, SpotFetchedPackage, materialize_verified_package},
    transport::TelegramTransport,
    wire::extract_verified_package,
};
use std::sync::{Mutex, OnceLock};
use vibe_core::manifest::{LockedPackage, SourceKind};

/// A declared Spot repository; acquiring its client is deferred until queried.
/// ```
/// # fn inspect(s: &vibe_registry::multi_registry_resolver::SpotRegistrySource) {
/// assert!(s.source_locator().starts_with("spot://telegram/"));
/// # }
/// ```
pub struct SpotRegistrySource {
    pub(super) name: String,
    locator: String,
    reg: RegistrySection,
    settings_dir: PathBuf,
    offline: bool,
    login_hook: Option<Arc<dyn SpotLoginHook>>,
    transport: Option<Arc<dyn TelegramTransport>>,
    opened: OnceLock<Arc<SpotCatalogClient>>,
    gate: Mutex<()>,
}
fn invalid(reason: impl Into<String>) -> RegistryError {
    RegistryError::MalformedMeta {
        path: "registry.toml".into(),
        reason: format!(
            "{}; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE",
            reason.into()
        ),
    }
}
fn open_error(name: &str, error: crate::spot::catalog::SpotCatalogError) -> RegistryError {
    use crate::spot::{
        accounts::SpotAccountError, catalog::SpotCatalogError, peers::SpotPeerError,
        transport::TelegramError,
    };
    match error {
        SpotCatalogError::Peer(SpotPeerError::Transport(TelegramError::FloodWait { seconds }))
        | SpotCatalogError::Transport(TelegramError::FloodWait { seconds })
        | SpotCatalogError::Account(SpotAccountError::Transport(TelegramError::FloodWait {
            seconds,
        })) => invalid(format!(
            "Telegram FLOOD_WAIT: retry after {seconds} seconds"
        )),
        SpotCatalogError::Account(SpotAccountError::LoginRequired { hint }) => invalid(hint),
        _ => invalid(format!(
            "cannot open Spot repository `{name}`; check the configured Telegram account and repository access"
        )),
    }
}
impl SpotRegistrySource {
    pub(super) fn new(
        reg: &RegistrySection,
        resolver: &MultiRegistryResolver,
    ) -> Result<Self, RegistryError> {
        let repo = reg
            .spot
            .as_ref()
            .and_then(|s| s.repo_id.as_deref())
            .filter(|id| valid_id(id))
            .ok_or_else(|| invalid("Spot repository needs a public repo_id"))?;
        Ok(Self {
            name: reg.name.clone(),
            locator: crate::spot::spot_telegram_locator(repo),
            reg: reg.clone(),
            settings_dir: resolver
                .spot_settings_dir
                .clone()
                .or_else(vibe_core::settings::settings_dir)
                .or_else(|| resolver.cache_root.parent().map(Path::to_path_buf))
                .ok_or_else(|| invalid("Spot settings directory unavailable"))?,
            offline: resolver.offline,
            login_hook: resolver.spot_login_hook.clone(),
            transport: resolver.spot_transport.clone(),
            opened: OnceLock::new(),
            gate: Mutex::new(()),
        })
    }
    /// Public repository identity, independent of account, key and peer invitation.
    pub fn source_locator(&self) -> &str {
        &self.locator
    }
    fn client(&self) -> Result<&SpotCatalogClient, RegistryError> {
        if let Some(c) = self.opened.get() {
            return Ok(c);
        }
        let _guard = self
            .gate
            .lock()
            .map_err(|_| invalid("Spot catalog lock poisoned"))?;
        if self.opened.get().is_none() {
            if self.offline {
                return Err(invalid("Spot package is not in the verified offline store"));
            }
            let transport: Arc<dyn TelegramTransport> = match &self.transport {
                Some(t) => t.clone(),
                None => Arc::new(
                    crate::spot::daemon::DaemonTelegramTransport::open_for_read(&self.settings_dir)
                        .map_err(|_| invalid("cannot connect to the resident Telegram daemon"))?,
                ),
            };
            if let Some(hook) = &self.login_hook {
                hook.ensure_logged_in(
                    &self.settings_dir,
                    self.reg.spot.as_ref().and_then(|s| s.account.as_deref()),
                    transport.as_ref(),
                )
                .map_err(|e| invalid(e.to_string()))?;
            }
            let client = SpotCatalogClient::open(
                &self.reg,
                &self.settings_dir,
                transport,
                self.offline,
                None,
            )
            .map_err(|error| open_error(&self.name, error))?;
            let _ = self.opened.set(Arc::new(client));
        }
        self.opened
            .get()
            .map(Arc::as_ref)
            .ok_or_else(|| invalid("Spot client unavailable"))
    }
    pub(super) fn versions(
        &self,
        group: &Group,
        name: &str,
    ) -> Result<Vec<semver::Version>, RegistryError> {
        self.client()?
            .list_versions(&group.to_string(), name)
            .map_err(|_| {
                invalid(format!(
                    "cannot read verified Spot catalog {}",
                    self.locator
                ))
            })
    }
    pub(super) fn entry_content_hash(
        &self,
        group: &Group,
        name: &str,
        version: &semver::Version,
    ) -> Result<Option<String>, RegistryError> {
        let head = self.client()?.resolve_head(None).map_err(|_| {
            invalid(format!(
                "cannot read verified Spot catalog {}",
                self.locator
            ))
        })?;
        Ok(head
            .snapshot
            .entries
            .iter()
            .find(|entry| {
                entry.group == group.as_str()
                    && entry.name == name
                    && entry.version == version.to_string()
            })
            .map(|entry| format!("sha256:{}", entry.content_sha256)))
    }
    pub(super) fn resolve(
        &self,
        pkg: &PackageRef,
        group: &Group,
    ) -> Result<MultiResolution, RegistryError> {
        let versions = self.versions(group, pkg.name.as_str())?;
        if versions.is_empty() {
            return Err(RegistryError::UnknownPackage {
                group: group.clone(),
                name: pkg.name.to_string(),
            });
        }
        let version = versions
            .iter()
            .rev()
            .find(|v| super::offline::version_matches(&pkg.version, v))
            .cloned()
            .ok_or_else(|| {
                invalid(format!(
                    "Spot repository {} has no matching version of {pkg}",
                    self.locator
                ))
            })?;
        Ok(MultiResolution {
            direct: None,
            locked: None,
            selected_route: None,
            resolved: ResolvedPackage {
                group: group.clone(),
                name: pkg.name.to_string(),
                version,
                source_dir: PathBuf::new(),
            },
            registry_name: Some(self.name.clone()),
            source_url: self.locator.clone(),
            source_ref: None,
            overridden: false,
            is_git_source: false,
            is_path_source: false,
            via_redirect: None,
            from_store: false,
            redirect_target_auth: vibe_core::manifest::AuthKind::None,
            redirect_target_token_env: None,
        })
    }
    fn package(&self, r: &ResolvedPackage) -> Result<SpotFetchedPackage, RegistryError> {
        self.client()?
            .fetch_package_default(&r.group.to_string(), &r.name, &r.version.to_string(), None)
            .map_err(|_| {
                invalid(format!(
                    "cannot fetch verified {}/{}@{} from {}",
                    r.group, r.name, r.version, self.locator
                ))
            })
    }
    pub(super) fn fetch_dep_manifest(
        &self,
        r: &ResolvedPackage,
    ) -> Result<Manifest, RegistryError> {
        let f = self.package(r)?;
        let stage = extract_verified_package(
            &f.archive_bytes,
            Some(&r.group.to_string()),
            Some(&r.name),
            Some(&r.version.to_string()),
            Some(&f.content_sha256),
        )
        .map_err(|_| invalid("Spot manifest archive failed verification"))?;
        Ok(Manifest::read(stage.root().join(Manifest::FILENAME))?)
    }
    pub(super) fn fetch(
        &self,
        r: &ResolvedPackage,
        root: &Path,
        pin: Option<&str>,
    ) -> Result<CachedPackage, RegistryError> {
        self.fetch_with_refresh(r, root, pin, false)
    }
    pub(super) fn fetch_with_refresh(
        &self,
        r: &ResolvedPackage,
        root: &Path,
        pin: Option<&str>,
        refresh: bool,
    ) -> Result<CachedPackage, RegistryError> {
        let f = self.package(r)?;
        let hash = format!("sha256:{}", f.content_sha256);
        let stage = tempfile::tempdir().map_err(|source| RegistryError::Io {
            path: root.into(),
            source,
        })?;
        materialize_verified_package(&f, stage.path())
            .map_err(|_| invalid("Spot package archive failed verification"))?;
        verify_spot_tree(stage.path(), r, pin.or(Some(&hash)))?;
        store_verified(
            stage.path(),
            r,
            root,
            hash,
            self.locator.clone(),
            Some(self.name.clone()),
            refresh,
        )
    }
}
impl MultiRegistryResolver {
    /// Bind a login prompt to this operation, without opening a session or contacting Telegram.
    pub fn with_spot_login_hook(mut self, hook: Arc<dyn SpotLoginHook>) -> Self {
        self.spot_login_hook = Some(hook);
        self
    }

    /// Bind the operation's Spot account settings without opening them.
    /// ```
    /// # fn bind(r:vibe_registry::MultiRegistryResolver) {
    /// let _ = r.with_spot_settings_dir("settings".into());
    /// # }
    /// ```
    pub fn with_spot_settings_dir(mut self, root: PathBuf) -> Self {
        self.spot_settings_dir = Some(root);
        self
    }
    /// Inject an operation-owned Telegram transport, opened only on demand.
    /// ```
    /// # fn bind(r:vibe_registry::MultiRegistryResolver) {
    /// let _ = r.with_spot_transport(std::sync::Arc::new(vibe_registry::spot::transport::MockTelegramServer::new()));
    /// # }
    /// ```
    pub fn with_spot_transport(mut self, t: Arc<dyn TelegramTransport>) -> Self {
        self.spot_transport = Some(t);
        self
    }
    pub(super) fn held_spot(
        &self,
        row: &LockedPackage,
    ) -> Result<&SpotRegistrySource, RegistryError> {
        self.spot_owner(
            row.source_url.as_str(),
            row.registry.as_deref(),
            &row.group,
            row.name.as_str(),
        )
    }
    /// Fetch a newer package from the installed application's exact Spot repository.
    /// ```no_run
    /// # fn update(r: &vibe_registry::MultiRegistryResolver, p: &vibe_core::PackageRef, store: &std::path::Path) -> Result<(), vibe_registry::RegistryError> {
    /// let _pkg = r.fetch_spot_update(p, "spot://telegram/example", Some("team"), store)?;
    /// # Ok(()) }
    /// ```
    pub fn fetch_spot_update(
        &self,
        pkg: &PackageRef,
        locator: &str,
        alias: Option<&str>,
        store: &Path,
    ) -> Result<CachedPackage, RegistryError> {
        self.fetch_spot_update_with_refresh(pkg, locator, alias, store, false)
    }
    /// Fetch from the held Spot source, optionally replacing stale verified bytes.
    pub fn fetch_spot_update_with_refresh(
        &self,
        pkg: &PackageRef,
        locator: &str,
        alias: Option<&str>,
        store: &Path,
        refresh: bool,
    ) -> Result<CachedPackage, RegistryError> {
        let group = pkg
            .group
            .as_ref()
            .ok_or_else(|| RegistryError::UnqualifiedPkgref(pkg.to_string()))?;
        let spot = self.spot_owner(locator, alias, group, pkg.name.as_str())?;
        spot.fetch_with_refresh(&spot.resolve(pkg, group)?.resolved, store, None, refresh)
    }
    /// Inspect the selected upstream without downloading a Spot package archive.
    pub fn inspect_upstream_version_and_hash(
        &self,
        pkg: &PackageRef,
        held_spot: Option<(&str, Option<&str>)>,
    ) -> Result<(semver::Version, Option<String>), RegistryError> {
        let group = pkg
            .group
            .as_ref()
            .ok_or_else(|| RegistryError::UnqualifiedPkgref(pkg.to_string()))?;
        if let Some((locator, alias)) = held_spot {
            let spot = self.spot_owner(locator, alias, group, pkg.name.as_str())?;
            let version = spot.resolve(pkg, group)?.resolved.version;
            let hash = spot.entry_content_hash(group, pkg.name.as_str(), &version)?;
            return Ok((version, hash));
        }
        let resolution = self.resolve(pkg)?;
        let version = resolution.resolved.version.clone();
        let hash = match self
            .sources()?
            .iter()
            .find(|s| Some(s.name()) == resolution.registry_name.as_deref())
        {
            Some(RegistrySource::Spot(spot)) => {
                spot.entry_content_hash(group, pkg.name.as_str(), &version)?
            }
            Some(RegistrySource::Local(_)) => Some(crate::compute_content_hash(
                &resolution.resolved.source_dir,
            )?),
            _ => None,
        };
        Ok((version, hash))
    }
    pub(super) fn fetch_local_refresh(
        &self,
        registry: &crate::LocalRegistry,
        resolved: &ResolvedPackage,
        root: &Path,
    ) -> Result<CachedPackage, RegistryError> {
        let stage = tempfile::tempdir().map_err(|source| RegistryError::Io {
            path: root.into(),
            source,
        })?;
        crate::copy_dir_recursive(&resolved.source_dir, stage.path())?;
        let hash = crate::compute_content_hash(stage.path())?;
        let manifest = Manifest::read(stage.path().join(Manifest::FILENAME))?;
        let package = manifest.require_package()?;
        if package.group != resolved.group
            || package.name != resolved.name
            || package.version != resolved.version
        {
            return Err(invalid(
                "local package manifest coordinates do not match the selected package",
            ));
        }
        if let Some(existing) =
            store::lookup_at(root, &resolved.group, &resolved.name, &resolved.version)
            && crate::compute_content_hash(&existing).map_or(true, |old| old != hash)
        {
            store::remove_entry_at(root, &resolved.group, &resolved.name, &resolved.version)?;
        }
        let mut staged = resolved.clone();
        staged.source_dir = stage.path().into();
        let mut cached = registry.fetch(&staged, root)?;
        cached.resolved = resolved.clone();
        cached.source_uri = crate::local_registry::source_uri_for_local(&resolved.source_dir);
        Ok(cached)
    }
    fn spot_owner(
        &self,
        locator: &str,
        alias: Option<&str>,
        group: &Group,
        name: &str,
    ) -> Result<&SpotRegistrySource, RegistryError> {
        let id = crate::spot::strip_spot_telegram_locator(locator)
            .filter(|id| valid_id(id))
            .ok_or_else(|| invalid("invalid locked Spot repository locator"))?;
        let owner = self.sources()?.iter().find_map(|source| match source {
            RegistrySource::Spot(spot)
                if crate::spot::strip_spot_telegram_locator(spot.source_locator()) == Some(id) =>
            {
                Some(spot.as_ref())
            }
            _ => None,
        });
        owner.ok_or_else(|| {
            let alias = alias.unwrap_or("<unnamed>");
            invalid(format!("Spot repository {alias} (spot://telegram/{id}) required to update or fetch {group}/{name} is not configured or is disabled; re-import it or re-enable it in registry.toml"))
        })
    }
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn store_verified(
    stage: &Path,
    r: &ResolvedPackage,
    root: &Path,
    hash: String,
    uri: String,
    alias: Option<String>,
    refresh: bool,
) -> Result<CachedPackage, RegistryError> {
    // Validate both identity and content before ever reclaiming the existing entry.
    verify_spot_tree(stage, r, Some(&hash))?;
    let manifest = Manifest::read(stage.join(Manifest::FILENAME))?;
    crate::vibepkg::check_store_admission(&manifest)?;
    if refresh
        && let Some(existing) = store::lookup_at(root, &r.group, &r.name, &r.version)
        && verify_spot_tree(&existing, r, Some(&hash)).is_err()
    {
        store::remove_entry_at(root, &r.group, &r.name, &r.version)?;
    }
    let inserted = store::insert_at(root, stage, &r.group, &r.name, &r.version)?;
    let reused = matches!(inserted, store::InsertOutcome::AlreadyPresent(_));
    let dest = inserted.into_entry();
    verify_spot_tree(&dest, r, Some(&hash))?;
    let manifest = Manifest::read(dest.join(Manifest::FILENAME))?;
    Ok(CachedPackage {
        resolved: ResolvedPackage {
            source_dir: dest.clone(),
            ..r.clone()
        },
        cache_dir: dest,
        manifest,
        content_hash: hash,
        source_uri: uri,
        fetched_from: None,
        registry_name: alias,
        source_ref: None,
        resolved_commit: None,
        locked_selection: None,
        route_publication: vibe_core::RoutePublication::Local,
        recorded_source_kind: Some(SourceKind::Registry),
        acquisition: None,
        store_reused: Some(reused),
        overridden: false,
        is_git_source: false,
        is_path_source: false,
        is_local: false,
        is_embedded: false,
        via_redirect: None,
        template: None,
        via_channel: None,
    })
}
impl crate::spot::share_link::FetchedMessagePackage {
    /// Admit only the verified tree to the store; a pre-existing coordinate must have the same digest.
    pub fn into_store(self, root: &Path) -> Result<CachedPackage, RegistryError> {
        crate::vibepkg::stage_from_fetched_message(self)?.into_store(root)
    }
}

impl crate::vibepkg::VerifiedArchiveStage {
    /// Promote an immutable, verified, non-secret tree to the package store.
    pub fn into_store(self, root: &Path) -> Result<CachedPackage, RegistryError> {
        crate::vibepkg::check_store_admission(&self.manifest)?;
        let p = self.manifest.require_package()?;
        let r = ResolvedPackage {
            group: p.group.clone(),
            name: p.name.clone(),
            version: p.version.clone(),
            source_dir: self.stage_dir.path().into(),
        };
        let hash = self.tree_sha256;
        verify_spot_tree(self.stage_dir.path(), &r, Some(&hash))?;
        store_verified(
            self.stage_dir.path(),
            &r,
            root,
            hash,
            self.origin_locator,
            None,
            false,
        )
    }
}
