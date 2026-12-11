//! External package providers. Only installed site and user configuration grants execution authority.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH");
use super::app::{global, short_name};
use crate::{cli::InstallArgs, output::Context};
use anyhow::{Result, anyhow, bail};
use std::{collections::BTreeMap, path::Path};
use vibe_app::{SettingsRoot, provider::*};
use vibe_core::{
    GlobalRegistryConfig,
    manifest::{RegistrySection, RegistryType},
};

pub(crate) fn trusted(settings: &SettingsRoot) -> Result<BTreeMap<String, RegistrySection>> {
    let mut rows = BTreeMap::new();
    if let Some(site) = vibe_core::site_profile::installed()? {
        for r in site.profile.registry_layer().registries {
            rows.insert(r.name.clone(), r);
        }
    }
    let path = settings.path().join("registry.toml");
    if path.try_exists()? {
        for r in GlobalRegistryConfig::load_from(&path)?.registries {
            rows.insert(r.name.clone(), r);
        }
    }
    Ok(rows)
}
pub(crate) fn client(s: &SettingsRoot, r: &RegistrySection) -> Result<BoundProviderClient> {
    if r.effective_type() != RegistryType::Provider {
        bail!("not a provider: {}", r.name)
    }
    Ok(BoundProviderClient::open(
        s,
        r.provider
            .as_ref()
            .ok_or_else(|| anyhow!("missing provider binding"))?,
        r.enabled,
    )?)
}
pub(crate) fn bound(s: &SettingsRoot, id: &str) -> Result<BoundProviderClient> {
    let rows = trusted(s)?;
    let r = rows
        .get(id)
        .ok_or_else(|| anyhow!("provider {id} is not registered"))?;
    client(s, r)
}
pub(crate) fn sync(s: &SettingsRoot, key: &str, p: &vibe_app::ResolvedPackage) -> Result<()> {
    let manifest = vibe_core::manifest::Manifest::read(p.root.join("vibe.toml"))?;
    if !manifest.package_provider.is_empty() {
        sync_installed_provider_registries(s, &s.path().join("registry.toml"), key, &manifest)?;
    }
    Ok(())
}
pub(crate) fn record(s: &SettingsRoot, item: ProviderResolvedItem) -> Result<()> {
    record_provider_installation(
        s,
        ProviderInstallationRecord {
            installation_key: format!("{}/{}@{}", item.namespace_group, item.name, item.version),
            provider_id: item.provider_id,
            provider_package: item.provider_package,
            namespace_group: item.namespace_group,
            name: item.name,
            version: item.version,
            external_id: item.external_id,
        },
    )?;
    Ok(())
}
pub(super) fn install(
    ctx: &Context,
    args: &mut InstallArgs,
    embedded: Option<&Path>,
    offline: bool,
) -> Result<bool> {
    let [raw] = args.packages.as_slice() else {
        return Ok(false);
    };
    if args.git.is_some()
        || raw.contains("://")
        || args.registry.as_deref().is_some_and(Path::is_dir)
    {
        return Ok(false);
    }
    let (prefix, spelling) = match raw.split_once(':') {
        Some((kind, _)) if kind.parse::<vibe_core::PackageKind>().is_ok() => return Ok(false),
        Some(pair) => (Some(pair.0), pair.1),
        None => (None, raw.as_str()),
    };
    let settings = global::settings_root()?;
    let rows = trusted(&settings)?;
    let selector = args.registry.as_ref().and_then(|p| p.to_str());
    if prefix.zip(selector).is_some_and(|(a, b)| a != b) {
        bail!("conflicting provider selectors")
    }
    let explicit = prefix.or(selector);
    if let Some(name) = explicit {
        let r = rows
            .get(name)
            .ok_or_else(|| anyhow!("unknown registry or provider {name}"))?;
        if !r.enabled {
            bail!("registry {name} is disabled")
        }
        if r.effective_type() != RegistryType::Provider {
            if prefix.is_some() {
                bail!("{name} is not a provider")
            }
            if r.effective_type() == RegistryType::Localdir {
                args.registry = Some(vibe_registry::localdir_path(&r.url)?);
                return Ok(false);
            }
            named::install(ctx, args, r, embedded, offline)?;
            return Ok(true);
        }
    }
    let (query, req) = spelling
        .rsplit_once('@')
        .map_or((spelling, None), |(q, r)| (q, Some(r)));
    let (group, name) = query
        .split_once('/')
        .map_or((None, query), |(g, n)| (Some(g), n));
    let targets: Vec<_> = rows
        .values()
        .filter(|r| {
            r.enabled
                && r.effective_type() == RegistryType::Provider
                && explicit.is_none_or(|e| e == r.name)
                && r.provider
                    .as_ref()
                    .is_some_and(|c| group.is_none_or(|g| g == c.namespace_group.as_str()))
        })
        .collect();
    if targets.is_empty() {
        if explicit.is_some() {
            bail!("no matching provider for {spelling}")
        }
        return Ok(false);
    }
    if explicit.is_none()
        && group.is_none()
        && vibe_app::Index::load(&settings)?
            .installations
            .values()
            .any(|r| r.package.name == name)
    {
        return Ok(false);
    }
    let offline = offline || args.offline;
    let req = req.map(semver::VersionReq::parse).transpose()?;
    let platform = args.platform.as_deref().unwrap_or(std::env::consts::OS);
    let arch = args.arch.as_deref().unwrap_or(std::env::consts::ARCH);
    let mut hits = Vec::new();
    for r in targets {
        let client = client(&settings, r)?;
        match client.resolve(name, req.as_ref(), platform, arch, offline) {
            Ok(item) => hits.push((client, item)),
            Err(ProviderError::NotFound { .. }) if explicit.is_none() && group.is_none() => {}
            Err(e) => return Err(e.into()),
        }
    }
    if hits.is_empty() {
        return Ok(false);
    }
    let mut candidates: Vec<_> = hits
        .iter()
        .map(|(_, i)| {
            format!(
                "{}:{} ({}/{})",
                i.provider_id, i.name, i.namespace_group, i.name
            )
        })
        .collect();
    if explicit.is_none() && group.is_none() {
        let op = global::source_operation(args.source_policy.declaration())?;
        candidates.extend(short_name::native_candidates(
            &short_name::Sources {
                home: &settings,
                settings: &settings,
                inputs: short_name::inputs(None, embedded, offline, &op),
            },
            name,
        )?);
    }
    if candidates.len() > 1 {
        candidates.sort();
        return Err(crate::exit_code::InstallError::AmbiguousPackage {
            message: format!("ambiguous {name}: {}", candidates.join(", ")),
            candidates,
        }
        .into());
    }
    if args.plan_only || args.stop_requested {
        bail!("provider payload staging is not supported in preview or stoppable mode")
    }
    let (client, item) = hits
        .pop()
        .ok_or_else(|| anyhow!("provider returned no candidates"))?;
    ctx.decision(&format!(
        "resolved {name} → {}/{}@{} (via provider {})",
        item.namespace_group, item.name, item.version, item.provider_id
    ));
    let selected = client.stage_resolved_package(&item, platform, arch, offline, None)?;
    let mut selected_args = args.clone();
    selected_args.registry = None;
    selected_args.packages = vec![format!(
        "{}/{}@={}",
        item.namespace_group, item.name, item.version
    )];
    global::install_with_selected(
        ctx,
        selected_args,
        embedded.map(Path::to_owned),
        offline,
        Some(selected),
    )?;
    record(&settings, item)?;
    Ok(true)
}

pub(crate) fn for_target(
    s: &SettingsRoot,
    target: &str,
) -> Result<Option<ProviderInstallationRecord>> {
    let records = load_provider_installations(s)?;
    if records.is_empty() {
        return Ok(None);
    }
    let index = vibe_app::Index::load(s)?;
    let Ok((key, _)) = vibe_app::installed(s, &index, target) else {
        return Ok(None);
    };
    Ok(records.get(key).cloned())
}
pub(crate) fn staged_update(
    s: &SettingsRoot,
    r: &ProviderInstallationRecord,
    offline: bool,
    platform: &str,
    arch: &str,
) -> Result<(vibe_app::ResolvedPackage, ProviderResolvedItem)> {
    let client = bound(s, &r.provider_id)?;
    let i = client.resolve(&r.external_id, None, platform, arch, offline)?;
    if i.name != r.name || i.namespace_group != r.namespace_group {
        bail!("provider returned a different package during update")
    }
    let staged = client.stage_resolved_package(&i, platform, arch, offline, None)?;
    Ok((staged, i))
}

pub(crate) mod removal;

mod named;

pub(crate) fn select_update(
    ctx: &Context,
    s: &SettingsRoot,
    args: &mut crate::cli::UpdateArgs,
    spelling: &str,
    origin: Option<&ProviderInstallationRecord>,
    offline: bool,
) -> Result<Option<vibe_app::ResolvedPackage>> {
    let Some(path) = args.registry.as_deref() else {
        return Ok(None);
    };
    if path.is_dir() {
        if origin.is_some() {
            bail!("directory selector conflicts with installed provider provenance")
        }
        return Ok(None);
    }
    let selector = path
        .to_str()
        .ok_or_else(|| anyhow!("invalid registry selector"))?;
    let rows = trusted(s)?;
    let row = rows
        .get(selector)
        .filter(|r| r.enabled)
        .ok_or_else(|| anyhow!("unknown or disabled registry {selector}"))?;
    if let Some(origin) = origin {
        if origin.provider_id != selector {
            bail!(
                "selector does not match installed provider {}",
                origin.provider_id
            )
        }
        args.registry = None;
        return Ok(None);
    }
    if row.effective_type() == RegistryType::Localdir {
        args.registry = Some(vibe_registry::localdir_path(&row.url)?);
        return Ok(None);
    }
    if row.effective_type() == RegistryType::Provider {
        bail!("target was not installed from provider {selector}")
    }
    let mut input = crate::commands::update::acquisition_args(args);
    input.packages = vec![spelling.to_owned()];
    let (cached, _stage) = named::acquire(ctx, &input, row, offline, false)?
        .ok_or_else(|| anyhow!("update requires an app package"))?;
    args.registry = None;
    Ok(Some(vibe_app::ResolvedPackage::from_cached(
        cached, spelling,
    )?))
}
