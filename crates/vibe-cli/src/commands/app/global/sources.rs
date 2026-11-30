//! Where one application command gets its package from: the effective
//! source policy of this run, the registry chain a resolution walks, and
//! the resolver a package's own requirements are solved through.
//!
//! One cell, because the three are one question — an explicit
//! `--registry` wins, then the embedded registry if it carries the
//! package (PROP-030 `#precedence`), then the configured registries.

use specmark::spec;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use vibe_app::{ResolvedPackage, SettingsRoot};

pub(crate) fn source_operation(
    invocation: vibe_core::manifest::SourcePolicyDecl,
) -> Result<vibe_package_source::SourceOperation> {
    source_operation_for_project(None, invocation)
}

/// The caller supplies the already selected project, never inferred from app-home paths.
pub(crate) fn source_operation_for_project(
    project_root: Option<&Path>,
    invocation: vibe_core::manifest::SourcePolicyDecl,
) -> Result<vibe_package_source::SourceOperation> {
    let manifest = match project_root {
        Some(root) => vibe_core::manifest::Manifest::read(root.join("vibe.toml"))?,
        None => vibe_core::manifest::Manifest::default(),
    };
    let cwd = std::env::current_dir()?;
    vibe_package_source::source_operation(
        &vibe_package_source::PackageSourceOptions {
            source_policy: invocation,
            ..Default::default()
        },
        &manifest,
        project_root.unwrap_or(&cwd),
        vibe_package_source::deferred_user_registry(crate::output::seeds_default_registry()),
    )
    .map(|op| crate::commands::tg_auth::bind(op, false))
}

/// Resolve `spelling` through this run's source chain, with
/// `[versions] select` applied first (PROP-075 `#VERSIONS-SELECT`).
///
/// **The one chokepoint the policy hangs off.** Every application
/// resolution passes here — `install -g`, `update -g`, `app plan`,
/// `app use`, `env --use`, a version file's partial value, `describe`,
/// `migrate`, `portable`, and every `requires` entry of PROP-065
/// `#app-dependencies` — so narrowing the requirement here is what makes
/// the setting apply "wherever a requirement is resolved to a version"
/// without a single caller or registry knowing it exists. Under the
/// default `newest` the call costs nothing at all.
///
/// The one caller that must NOT see the policy asks with
/// [`resolve_package_newest`]: `vibe artifacts where` exists to say where
/// a payload belongs, and under `drop-only` that is precisely the payload
/// the drop does not have yet.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#commands")]
pub(crate) fn resolve_package_with_operation(
    settings: &SettingsRoot,
    registry: Option<&Path>,
    embedded_root: Option<&Path>,
    spelling: &str,
    offline: bool,
    operation: &vibe_package_source::SourceOperation,
) -> Result<ResolvedPackage> {
    match crate::commands::app::version_select::narrow(
        settings,
        registry,
        embedded_root,
        spelling,
        offline,
        operation,
    )? {
        crate::commands::app::version_select::Narrowed::AsWritten => resolve_package_newest(
            settings,
            registry,
            embedded_root,
            spelling,
            offline,
            operation,
        ),
        crate::commands::app::version_select::Narrowed::Pinned { spelling, note } => {
            // Stderr, unconditionally and once: the operator is being
            // moved off the version they asked for, and that is never a
            // thing to learn from a log level. The machine-readable
            // answer on stdout is untouched, so a `--json` reader sees
            // the pinned version in its own output and the reason here.
            // One line in the warning shape of PROP-067 `#block`, because
            // the command carries on.
            eprintln!("{}", crate::output::language::warning(&note));
            resolve_package_newest(
                settings,
                registry,
                embedded_root,
                &spelling,
                offline,
                operation,
            )
        }
    }
}

/// Updates keep the installed Spot repository identity even when its alias was reused.
/// Non-Spot installations retain the usual registry selection rules.
pub(crate) fn resolve_installed_update(
    settings: &SettingsRoot,
    registry: Option<&Path>,
    embedded: Option<&Path>,
    spelling: &str,
    offline: bool,
    operation: &vibe_package_source::SourceOperation,
) -> Result<ResolvedPackage> {
    let requested = vibe_app::qualified_ref(spelling)?;
    let key = requested.qualified_name();
    let index = vibe_app::Index::load(settings)?;
    let mut held = None;
    for record in index.installations.values().filter(|r| {
        r.lifecycle.superseded_by.is_none()
            && format!("{}/{}", r.package.group, r.package.name) == key
    }) {
        if let Some(link) = record
            .source_evidence
            .as_ref()
            .and_then(|e| e.source_url.as_deref())
            .and_then(vibe_registry::spot::share_link::parse_telegram_message_link)
        {
            anyhow::bail!("{}", link.no_update_channel(&key));
        }
        if let Some(e) = &record.source_evidence
            && let Some(url) = e
                .source_url
                .as_deref()
                .filter(|u| vibe_registry::spot::is_spot_locator(u))
        {
            if held.is_some_and(|(other, _)| other != url) {
                anyhow::bail!(
                    "multiple installed Spot repositories for {key}; select the installation to update"
                );
            }
            held = Some((url, e.registry.as_deref()));
        }
    }
    let Some((locator, alias)) = held else {
        return resolve_package_with_operation(
            settings, registry, embedded, spelling, offline, operation,
        );
    };
    let resolver = vibe_app::global_resolver(settings.path(), spelling, offline, operation)?;
    let multi = match &resolver {
        vibe_package_source::InstallResolver::Multi(m, _) => Some(m),
        vibe_package_source::InstallResolver::LockedLocal { held, .. } => Some(held),
        vibe_package_source::InstallResolver::Embedded { declared, .. } => declared.as_ref(),
        _ => None,
    };
    let Some(multi) = multi else {
        anyhow::bail!(
            "Spot repository {} ({locator}) required to update {key} is not configured or is disabled; re-import it or re-enable it in registry.toml; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-078#SPOT-RESOLVE",
            alias.unwrap_or("<unnamed>")
        );
    };
    let cached = multi.fetch_spot_update(
        &requested,
        locator,
        alias,
        &vibe_registry::store::store_root()?,
    )?;
    Ok(ResolvedPackage::from_cached(cached, spelling)?)
}

/// Resolve `spelling` with **no** version-selection policy applied —
/// the pre-PROP-075 `#VERSIONS-SELECT` behaviour, for the one caller
/// whose question is about the newest version by definition.
pub(crate) fn resolve_package_newest(
    settings: &SettingsRoot,
    registry: Option<&Path>,
    embedded_root: Option<&Path>,
    spelling: &str,
    offline: bool,
    operation: &vibe_package_source::SourceOperation,
) -> Result<ResolvedPackage> {
    if let Some(root) = registry {
        let local = open_local(root)?;
        return Ok(vibe_app::from_local_registry(&local, root, spelling)
            .map_err(vibe_app::AppError::from)?);
    }
    if let Some(root) = embedded_root {
        let local = open_local(root)?;
        if vibe_app::local_registry_carries(&local, spelling)? {
            let mut resolved = vibe_app::from_local_registry(&local, root, spelling)
                .map_err(vibe_app::AppError::from)?;
            if let Some(evidence) = &mut resolved.source_evidence {
                evidence.source_kind =
                    Some(vibe_wire::generated::shared::SourceSelectionKind::Embedded);
            }
            return Ok(resolved);
        }
    }
    Ok(
        vibe_app::from_global_with_operation(settings.path(), spelling, offline, operation)
            .map_err(vibe_app::AppError::from)?,
    )
}

fn open_local(root: &Path) -> Result<vibe_registry::LocalRegistry> {
    crate::registry::application_local_registry(root.to_path_buf())
        .with_context(|| format!("opening the application registry `{}`", root.display()))
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;

/// The package resolver of one command: the same explicit (or embedded)
/// registry as the requested package, otherwise the configured registries
/// (PROP-065 `#app-dependencies`: requirements resolve like any package).
pub(crate) struct Packages {
    pub(crate) operation: vibe_package_source::SourceOperation,
    pub(crate) settings: SettingsRoot,
    pub(crate) registry: Option<PathBuf>,
    pub(crate) embedded: Option<PathBuf>,
    pub(crate) offline: bool,
}

impl Packages {
    pub(crate) fn scope(&self) -> vibe_app::ResolverScope<'_> {
        match self.registry.as_deref() {
            Some(root) => vibe_app::ResolverScope::Registry(root),
            None => vibe_app::ResolverScope::Chain {
                embedded: self.embedded.as_deref(),
            },
        }
    }
    pub(crate) fn resolve(&self, spelling: &str) -> Result<ResolvedPackage, vibe_app::AppError> {
        self.lift(
            spelling,
            resolve_package_with_operation(
                &self.settings,
                self.registry.as_deref(),
                self.embedded.as_deref(),
                spelling,
                self.offline,
                &self.operation,
            ),
        )
    }

    /// Resolve with **no** `[versions] select` policy applied — what a
    /// reader whose question is "what is newest upstream" asks
    /// (`vibe app outdated`, PROP-075 `#VERSIONS-SELECT`). What is newer
    /// upstream is a fact about upstream, not about this machine's drop,
    /// and under `drop-only` the policy path would refuse to answer at
    /// all for a package the drop does not carry.
    pub(crate) fn resolve_newest(
        &self,
        spelling: &str,
    ) -> Result<ResolvedPackage, vibe_app::AppError> {
        self.lift(
            spelling,
            resolve_package_newest(
                &self.settings,
                self.registry.as_deref(),
                self.embedded.as_deref(),
                spelling,
                self.offline,
                &self.operation,
            ),
        )
    }

    /// One resolution's answer as the application error family spells it,
    /// so a caller's `match` is the same whichever of the two it asked.
    fn lift(
        &self,
        spelling: &str,
        resolved: Result<ResolvedPackage>,
    ) -> Result<ResolvedPackage, vibe_app::AppError> {
        resolved.map_err(|error| match error.downcast::<vibe_app::AppError>() {
            Ok(error) => error,
            Err(error) => vibe_app::ResolveError::Registry {
                spelling: spelling.into(),
                reason: format!("{error:#}"),
            }
            .into(),
        })
    }
}
