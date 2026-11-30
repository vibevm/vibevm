//! Operation-owned deferred declarations, policy and backend construction.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#LOCKED-SOURCE");
use crate::builder::{effective_registry_config, project_local_layer};
use crate::{PackageSourceOptions, SourceOperation};
use anyhow::{Context, Result, bail};
use specmark::spec;
use std::{path::Path, sync::Arc};
use vibe_core::{GlobalRegistryConfig, GlobalRegistrySource, manifest::Manifest};
use vibe_registry::{MultiRegistryResolver, source_policy_provider::SourcePolicyProvider};
/// Open the declared multi-registry walk from a precomputed effective config —
/// shared by the plain multi-registry path and the embedded composition.
pub(super) fn open_multi_from(
    manifest: &Manifest,
    options: &PackageSourceOptions,
    offline: bool,
    locked: &[vibe_core::manifest::LockedPackage],
    project_root: &Path,
    progress: &vibe_core::progress::Progress,
    operation: &SourceOperation,
) -> Result<MultiRegistryResolver> {
    let cache = match &options.storage {
        Some(storage) => storage.acquisition_root.join("registries"),
        None => vibe_registry::default_cache_root()?,
    };
    let read_store = match &options.storage {
        Some(storage) => storage.read_only_store.clone(),
        None => Some(vibe_registry::store::store_root()?),
    };
    let metadata = operation.transport.acquisition_root.join("metadata-store");
    let provider = Arc::new(Declarations {
        operation: operation.clone(),
        manifest: manifest.clone(),
        project_root: project_root.to_path_buf(),
        offline,
    });
    let mut resolver =
        MultiRegistryResolver::from_deferred_catalog(provider, operation.backend(), cache, 3600)
            .with_source_policy_provider(operation.policy.clone())
            .with_metadata_store_root(metadata)
            .with_strict_auth(options.auth_required)
            .with_git_packages(manifest.requires.git_packages.clone())
            .with_path_packages(vibe_install::workspace_path_sources(
                project_root,
                manifest,
            )?)
            .with_project_overrides(manifest.overrides.clone())
            .with_offline(offline)
            .with_locked_packages(locked.to_vec())
            .with_locked_checkouts(vibe_install::locked_checkout_paths(project_root, locked))
            .with_mutable_locked_sources(vibe_install::mutable_locked_sources(project_root, locked))
            .with_progress(progress.clone());
    if let Some(store) = read_store {
        resolver = resolver.with_store_root(store);
    }
    Ok(with_spot(resolver, operation, offline))
}
fn with_spot(
    mut resolver: MultiRegistryResolver,
    operation: &SourceOperation,
    offline: bool,
) -> MultiRegistryResolver {
    if let Some(h) = &operation.spot_login_hook {
        resolver = resolver.with_spot_login_hook(h.clone());
    }
    let path = |key: &str| {
        operation
            .transport
            .environment
            .iter()
            .find(|(name, _)| name.as_os_str() == key)
            .map(|(_, value)| value)
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
    };
    let settings = path("VIBE_SETTINGS").or_else(vibe_core::settings::settings_dir);
    if let Some(root) = &settings {
        resolver = resolver.with_spot_settings_dir(root.clone());
    }
    if let Some(path) = path("VIBE_SPOT_MOCK_STATE") {
        use vibe_registry::spot::{
            accounts::FileMockOsKeyring, daemon::DaemonTelegramTransport,
            transport::FileMockTelegramTransport,
        };
        if !offline
            && let Some(c) = settings
                .as_deref()
                .and_then(|root| DaemonTelegramTransport::connect(root).ok())
        {
            return resolver.with_spot_transport(Arc::new(
                c.with_keyring(Arc::new(FileMockOsKeyring::beside_mock_state(&path))),
            ));
        }
        resolver = resolver.with_spot_transport(Arc::new(FileMockTelegramTransport::new(path)));
    }
    resolver
}
struct Declarations {
    operation: SourceOperation,
    manifest: Manifest,
    project_root: std::path::PathBuf,
    offline: bool,
}
impl vibe_registry::multi_registry_resolver::RegistryCatalogProvider for Declarations {
    fn declarations(
        &self,
    ) -> std::result::Result<
        vibe_registry::multi_registry_resolver::RegistryDeclarations,
        vibe_registry::RegistryError,
    > {
        // Preference/exclusion observation precedes any new-name source choice.
        let _policy = self.operation.policy.policy()?;
        let global = self.operation.policy.global.catalog().map_err(|_| {
            vibe_registry::RegistryError::MalformedMeta {
                path: "registry.toml".into(),
                reason: "current registry catalog cannot be decoded".into(),
            }
        })?;
        let local = project_local_layer(&self.project_root).map_err(|error| {
            vibe_registry::RegistryError::MalformedMeta {
                path: vibe_core::project_local_registry_path(&self.project_root),
                reason: format!("{error:#}"),
            }
        })?;
        let effective = effective_registry_config(&self.manifest, &global, &local, self.offline);
        let admission = if self.operation.controlled()? {
            Some(self.operation.admission()?)
        } else {
            None
        };
        Ok(
            vibe_registry::multi_registry_resolver::RegistryDeclarations {
                registries: effective.registries,
                mirrors: effective.mirrors,
                overrides: effective.overrides,
                admission,
            },
        )
    }
}
/// Capture invocation data only. No binary, config closure or catalog is opened.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#LOCKED-SOURCE")]
pub fn source_operation(
    options: &PackageSourceOptions,
    manifest: &Manifest,
    project_root: &Path,
    global: GlobalRegistrySource,
) -> Result<SourceOperation> {
    let environment = std::env::vars_os().collect();
    let cwd = std::env::current_dir().context("capturing source invocation directory")?;
    let acquisition_root = match &options.storage {
        Some(storage) => storage.acquisition_root.join("native"),
        None => vibe_registry::default_cache_root()?.join(".native"),
    };
    if !acquisition_root.is_absolute() {
        bail!("operation acquisition root must be absolute");
    }
    let _selected_project = project_root;
    Ok(SourceOperation::new(
        global,
        manifest.source_policy.clone(),
        options.source_policy.clone(),
        crate::transport::TransportInputs {
            cwd,
            acquisition_root,
            environment,
        },
        options.storage.clone(),
    )?)
}
/// Ordinary source operations use memory defaults on a missing file; explicit
/// registry management commands retain their own deliberate seeding behavior.
///
/// `seed_defaults` is the composition root's reading of the
/// `VIBE_NO_DEFAULT_REGISTRY` posture (`true` when it is unset): this library
/// never reads the ambient environment itself.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#LOCKED-SOURCE")]
pub fn deferred_user_registry(seed_defaults: bool) -> GlobalRegistrySource {
    let missing = if !seed_defaults {
        GlobalRegistryConfig::default()
    } else {
        GlobalRegistryConfig {
            registries: vibe_core::default_registries(),
            ..Default::default()
        }
    };
    GlobalRegistrySource::deferred_with_site(
        vibe_core::settings::registry_config_path(),
        vibe_core::settings::site_profile_path(),
        missing,
    )
}

/// A resolver over exactly the named `registries` (with `mirrors` for their
/// clone chains), opened through the operation's controlled transport,
/// source policy and remap Locator exactly as an install's walk is — for a
/// registry-management command that addresses particular registries rather
/// than a project's whole catalog (`vibe registry mirror` reading its
/// source, `vibe search` reading a directory-layout registry). Nothing is
/// contacted until the resolver is asked.
///
/// ```no_run
/// use vibe_core::manifest::{Manifest, RegistrySection};
/// use vibe_package_source::{
///     PackageSourceOptions, deferred_user_registry, registry_resolver, source_operation,
/// };
///
/// let operation = source_operation(
///     &PackageSourceOptions::default(),
///     &Manifest::default(),
///     std::path::Path::new("."),
///     deferred_user_registry(false),
/// )?;
/// let source: RegistrySection = toml::from_str("name='corp'\nurl='file:///srv/vibe'\n")?;
/// let resolver = registry_resolver(
///     &operation,
///     vec![source],
///     Vec::new(),
///     false,
///     &vibe_core::progress::Progress::default(),
/// )?;
/// # let _ = resolver;
/// # Ok::<(), anyhow::Error>(())
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#LOCKED-SOURCE")]
pub fn registry_resolver(
    operation: &SourceOperation,
    registries: Vec<vibe_core::manifest::RegistrySection>,
    mirrors: Vec<vibe_core::manifest::MirrorSection>,
    offline: bool,
    progress: &vibe_core::progress::Progress,
) -> Result<MultiRegistryResolver> {
    let cache = vibe_registry::default_cache_root()?;
    let metadata = operation.transport.acquisition_root.join("metadata-store");
    let provider = Arc::new(FixedDeclarations {
        operation: operation.clone(),
        registries,
        mirrors,
    });
    Ok(with_spot(
        MultiRegistryResolver::from_deferred_catalog(provider, operation.backend(), cache, 3600)
            .with_source_policy_provider(operation.policy.clone())
            .with_metadata_store_root(metadata)
            .with_offline(offline)
            .with_progress(progress.clone()),
        operation,
        offline,
    ))
}

struct FixedDeclarations {
    operation: SourceOperation,
    registries: Vec<vibe_core::manifest::RegistrySection>,
    mirrors: Vec<vibe_core::manifest::MirrorSection>,
}

impl vibe_registry::multi_registry_resolver::RegistryCatalogProvider for FixedDeclarations {
    fn declarations(
        &self,
    ) -> std::result::Result<
        vibe_registry::multi_registry_resolver::RegistryDeclarations,
        vibe_registry::RegistryError,
    > {
        let _policy = self.operation.policy.policy()?;
        let admission = if self.operation.controlled()? {
            Some(self.operation.admission()?)
        } else {
            None
        };
        Ok(
            vibe_registry::multi_registry_resolver::RegistryDeclarations {
                registries: self.registries.clone(),
                mirrors: self.mirrors.clone(),
                overrides: Vec::new(),
                admission,
            },
        )
    }
}
