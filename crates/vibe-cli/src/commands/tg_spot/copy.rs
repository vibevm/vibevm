//! CLI and owner-reviewed TUI adapters for verified package-only copies.
use super::*;
use crate::cli::SpotCopyArgs;
use crate::commands::workspace_tui::repos::cherry_pick::{CopyPlan, CopyRepoPin};
use anyhow::{Context as _, ensure};
use sha2::{Digest, Sha256};
use vibe_registry::spot::{
    accounts::AccountManager,
    copy::{self, CopyPackagesRequest, CopySource, PreparedCopy},
};

struct Endpoint {
    alias: String,
    root: PathBuf,
    registry: Option<RegistrySection>,
}

pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    args: SpotCopyArgs,
    offline: bool,
) -> Result<()> {
    ensure!(!offline, "offline writes are forbidden");
    let root = std::env::current_dir()?;
    let source = resolve(settings, &root, &args.source, None)?;
    let target = resolve(settings, &root, &args.target, None)?;
    execute(
        ctx,
        settings,
        source,
        target,
        CopyPackagesRequest {
            coordinates: args.coordinates,
            replace: args.replace,
            delete_old: args.delete_old,
            new_meta: args.new_meta,
            delay_min_ms: args.delay_min_ms,
            delay_max_ms: args.delay_max_ms,
        },
        None,
    )
}

pub(crate) fn run_reviewed(
    ctx: &output::Context,
    settings: &Path,
    plan: &CopyPlan,
    offline: bool,
) -> Result<()> {
    ensure!(!offline && !plan.offline, "offline writes are forbidden");
    let source = resolve(
        settings,
        &plan.source.root,
        &plan.source.alias,
        Some(&plan.source.scope),
    )?;
    let target = resolve(
        settings,
        &plan.target.root,
        &plan.target.alias,
        Some(&plan.target.scope),
    )?;
    check_declaration(&source, &plan.source)?;
    check_declaration(&target, &plan.target)?;
    execute(
        ctx,
        settings,
        source,
        target,
        CopyPackagesRequest {
            coordinates: plan.packages.iter().map(|p| p.coordinate.clone()).collect(),
            replace: plan.replace,
            delete_old: plan.delete_old,
            new_meta: false,
            delay_min_ms: 1500,
            delay_max_ms: 3500,
        },
        Some(plan),
    )
}

fn resolve(settings: &Path, root: &Path, alias: &str, scope: Option<&str>) -> Result<Endpoint> {
    if alias == "embedded" && scope.is_none_or(|s| s == "project") {
        // Inventory supplies the embedded directory itself as its root.
        let path = if root.ends_with("vibevm/vibepacks") {
            root.to_path_buf()
        } else {
            root.join("vibevm/vibepacks")
        };
        ensure!(path.is_dir(), "embedded repository unavailable");
        return Ok(Endpoint {
            alias: alias.into(),
            root: path,
            registry: None,
        });
    }
    let mut registry = None;
    if scope.is_none_or(|s| s == "project") && root.join("vibe.toml").is_file() {
        registry = vibe_core::manifest::Manifest::read(root.join("vibe.toml"))?
            .registries
            .into_iter()
            .find(|r| r.name == alias);
    }
    if registry.is_none() && scope.is_none_or(|s| s == "global") {
        registry = GlobalRegistryConfig::load_from(&settings.join("registry.toml"))?
            .registries
            .into_iter()
            .find(|r| r.name == alias);
    }
    let registry =
        registry.with_context(|| format!("repository not found in reviewed scope: {alias}"))?;
    ensure!(registry.enabled, "repository is disabled: {alias}");
    ensure!(
        matches!(
            registry.effective_type(),
            RegistryType::Spot | RegistryType::Localdir
        ),
        "copy supports only Spot, Local, and Embedded sources"
    );
    Ok(Endpoint {
        alias: alias.into(),
        root: root.into(),
        registry: Some(registry),
    })
}

fn fingerprint(registry: &RegistrySection) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(registry)?)
    ))
}
fn check_declaration(endpoint: &Endpoint, pin: &CopyRepoPin) -> Result<()> {
    let identity = endpoint.registry.as_ref().map(fingerprint).transpose()?;
    ensure!(
        identity == pin.registry_identity,
        "repository declaration changed; inspect and submit again"
    );
    Ok(())
}
fn directory(endpoint: &Endpoint) -> Result<PathBuf> {
    if let Some(reg) = &endpoint.registry {
        ensure!(
            reg.effective_type() == RegistryType::Localdir,
            "not a local repository"
        );
        let path = PathBuf::from(reg.url.strip_prefix("file://").unwrap_or(&reg.url));
        Ok(if path.is_absolute() {
            path
        } else {
            endpoint.root.join(path)
        })
    } else {
        Ok(endpoint.root.clone())
    }
}
fn check_client(client: &SpotCatalogClient, pin: &CopyRepoPin) -> Result<()> {
    ensure!(
        pin.repo_id.as_deref() == Some(client.repo_id.as_str())
            && pin.peer_id.as_deref() == Some(client.peer.id.0.as_str())
            && pin.account_id.as_deref() == Some(client.account.account_id.as_str()),
        "repository identity changed or was not pinned; inspect and submit again"
    );
    Ok(())
}
fn check_selection(prepared: &PreparedCopy, plan: &CopyPlan) -> Result<()> {
    ensure!(
        prepared.selections().len() == plan.packages.len(),
        "copy selection changed"
    );
    for (actual, expected) in prepared.selections().iter().zip(&plan.packages) {
        ensure!(
            actual.coordinate == expected.coordinate
                && actual
                    .coordinate
                    .rsplit_once('@')
                    .is_some_and(|(_, version)| version == expected.version),
            "coordinate/version changed"
        );
        ensure!(
            expected.content_sha256.is_some(),
            "source digest was not pinned"
        );
        if let Some(hash) = &expected.content_sha256 {
            ensure!(
                &actual.content_sha256 == hash,
                "source content changed; inspect again"
            );
        }
        ensure!(
            actual.target_content_sha256.is_some() == expected.target_exists
                && actual.target_content_sha256 == expected.target_content_sha256,
            "destination selection changed; inspect again"
        );
    }
    Ok(())
}

fn execute(
    ctx: &output::Context,
    settings: &Path,
    source: Endpoint,
    target: Endpoint,
    request: CopyPackagesRequest,
    reviewed: Option<&CopyPlan>,
) -> Result<()> {
    let target_reg = target
        .registry
        .as_ref()
        .context("destination must be a Spot repository")?;
    ensure!(
        target_reg.effective_type() == RegistryType::Spot,
        "destination must be Spot"
    );
    ensure!(
        source.alias != target.alias || source.root != target.root,
        "source and target are the same repository"
    );
    let transport = open_spot_transport(settings, false)?;
    let source_reg = source
        .registry
        .as_ref()
        .filter(|r| r.effective_type() == RegistryType::Spot);
    for reg in source_reg.into_iter().chain(std::iter::once(target_reg)) {
        crate::commands::tg_auth::ensure_for_command(
            settings,
            reg.spot.as_ref().and_then(|s| s.account.as_deref()),
            transport.as_ref(),
        )?;
    }
    let source_client = source_reg
        .map(|reg| SpotCatalogClient::open(reg, settings, transport.clone(), false, None))
        .transpose()?;
    let target_client =
        SpotCatalogClient::open(target_reg, settings, transport.clone(), false, None)?;
    let local_root = if source_client.is_none() {
        Some(directory(&source)?)
    } else {
        None
    };
    let copy_source = match (&source_client, &local_root) {
        (Some(client), _) => CopySource::Spot(client),
        (_, Some(root)) => CopySource::Directory {
            label: &source.alias,
            root,
        },
        _ => anyhow::bail!("missing copy source"),
    };
    if let Some(plan) = reviewed {
        check_client(&target_client, &plan.target)?;
        if let Some(client) = &source_client {
            check_client(client, &plan.source)?;
        }
    }
    let prepared =
        copy::prepare_copy_packages(settings, &copy_source, &target_client, &request, false)?;
    if let Some(plan) = reviewed {
        check_selection(&prepared, plan)?;
    }
    // Re-resolve every declaration and pinned account immediately before mutation.
    for (endpoint, client, pin) in [
        (&source, source_client.as_ref(), reviewed.map(|p| &p.source)),
        (&target, Some(&target_client), reviewed.map(|p| &p.target)),
    ] {
        if let Some(reg) = &endpoint.registry {
            let scope = pin.map(|p| p.scope.as_str());
            let current = resolve(settings, &endpoint.root, &endpoint.alias, scope)?;
            ensure!(
                current.registry.as_ref().map(fingerprint).transpose()? == Some(fingerprint(reg)?),
                "repository binding changed during copy"
            );
            if let Some(client) = client {
                let accounts = AccountManager::for_transport(settings, transport.as_ref());
                let account = accounts
                    .resolve_account_for_op(reg.spot.as_ref().and_then(|s| s.account.as_deref()))?;
                ensure!(
                    account.account_id == client.account.account_id
                        && account.session.0 == client.account.session.0,
                    "account binding changed during copy"
                );
            }
        }
    }
    let report = copy::copy_prepared_packages(prepared, &target_client, false, transport.as_ref())?;
    if ctx.is_json() {
        ctx.emit_json(&report)?;
    } else {
        ui::done(
            ctx,
            tr("Package copy report", "Отчёт о копировании пакетов"),
            &[
                (tr("Source", "Источник"), report.source.clone()),
                (tr("Target", "Назначение"), report.target.clone()),
                (tr("Copied", "Скопировано"), report.copied.len().to_string()),
                (tr("Skipped", "Пропущено"), report.skipped.len().to_string()),
                (tr("Failed", "Ошибки"), report.failed.len().to_string()),
                ("META", report.meta_generation.to_string()),
            ],
        );
    }
    ensure!(
        report.failed.is_empty() && report.cleanup_errors.is_empty(),
        "copy incomplete; inspect structured report before retrying"
    );
    Ok(())
}
