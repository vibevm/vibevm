//! Verified package placement: decide the destination before promotion to the shared store.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
use crate::{
    cli::{InstallArgs, UninstallArgs},
    output::Context,
};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use vibe_core::{
    PackageKind,
    manifest::{Manifest, RegistryType},
};
use vibe_registry::{repo_packages::*, vibepkg::VerifiedArchiveStage};

pub(super) fn archive(args: &InstallArgs) -> Option<&Path> {
    let [s] = args.packages.as_slice() else {
        return None;
    };
    let p = Path::new(s);
    (!s.contains("://")
        && (p.is_file()
            || [".vibepkg", ".zip", ".tar.gz"]
                .iter()
                .any(|e| s.ends_with(e))))
    .then_some(p)
}
pub(super) fn install_from_stage(
    ctx: &Context,
    mut args: InstallArgs,
    embedded: Option<PathBuf>,
    offline: bool,
    stage: VerifiedArchiveStage,
) -> Result<()> {
    let p = stage.manifest.require_package()?;
    let kind = p.kind;
    let spelling = format!("{}/{}@={}", p.group, p.name, p.version);
    if kind == PackageKind::Repo {
        return enroll(
            ctx,
            &args,
            offline,
            stage.stage_dir.path(),
            &stage.manifest,
            &stage.tree_sha256,
            &stage.origin_locator,
        );
    }
    if args.global && !matches!(kind, PackageKind::App | PackageKind::Remap) {
        bail!("use `vibe install <file>` without -g for kind {kind}")
    }
    let cached = stage.into_store(&vibe_registry::store_root()?)?;
    args.packages = vec![spelling.clone()];
    if args.global {
        if kind == PackageKind::Remap {
            return super::remap::packages::install_cached(ctx, &cached, &spelling);
        }
        let app = vibe_app::ResolvedPackage::from_cached(cached, &spelling)?;
        return super::app::global::install_with_selected(ctx, args, embedded, offline, Some(app));
    }
    let r = &cached.resolved;
    args.message_pin = Some(Box::new(serde_json::from_value(
        serde_json::json!({"group":r.group,"name":r.name,"version":r.version,"kind":kind,"content_hash":cached.content_hash,"source_url":cached.source_uri,"source_kind":"registry"}),
    )?));
    super::install::run_direct(ctx, args, embedded, offline)
}
pub(super) fn enroll(
    ctx: &Context,
    args: &InstallArgs,
    offline: bool,
    stage: &Path,
    manifest: &Manifest,
    hash: &str,
    origin: &str,
) -> Result<()> {
    if args.plan_only || args.stop_requested {
        bail!("preview or stoppable enrollment is not supported; no repository enrolled")
    }
    let spot = manifest
        .repository
        .iter()
        .any(|r| r.registry_type == RegistryType::Spot);
    if spot && !args.global {
        bail!("use `vibe install -g` to enroll a Spot repository")
    }
    let offline = offline || args.offline;
    if spot && offline {
        bail!("Spot enrollment requires an online connection")
    }
    let settings = super::secrets::admitted_settings()?;
    let (ledger, path) = if args.global {
        (settings.clone(), settings.join("registry.toml"))
    } else {
        let root = args.path.canonicalize()?;
        Manifest::read(root.join("vibe.toml"))?;
        (
            root.join(".vibe"),
            vibe_core::project_local_registry_path(&root),
        )
    };
    let protected = vibe_core::site_profile::installed()?
        .into_iter()
        .flat_map(|s| s.profile.registry_layer().registries)
        .map(|r| r.name)
        .collect();
    let transport = spot
        .then(|| super::tg::open_spot_transport(&settings, offline))
        .transpose()?;
    let mut consent = super::tg_spot::join_consent(ctx, args.assume_yes);
    if let Some(t) = &transport {
        super::tg_auth::ensure_for_command(&settings, args.tg_account.as_deref(), t.as_ref())?;
    }
    let online = transport.as_ref().map(|t| RepoSpotOnline {
        account_alias: args.tg_account.as_deref(),
        transport: t.as_ref(),
        join_consent: &mut consent,
    });
    let receipt = enroll_repo_package(
        &ledger, &path, &protected, stage, manifest, hash, origin, offline, online,
    )?;
    report(ctx, "install", &receipt)
}
fn report(ctx: &Context, action: &str, r: &InstalledRepoPackageReceipt) -> Result<()> {
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"ok":true,"command":action,"kind":"repo","receipt":r}))
    } else {
        ctx.summary(&format!(
            "{action}: repo {}/{}@{}",
            r.group, r.name, r.version
        ));
        Ok(())
    }
}
pub(super) fn uninstall(ctx: &Context, a: &UninstallArgs) -> Result<bool> {
    let settings = super::secrets::admitted_settings()?;
    if !list_installed_repo_packages(&settings)?
        .iter()
        .any(|r| a.package == r.name || a.package == format!("{}/{}", r.group, r.name))
    {
        return Ok(false);
    }
    if a.plan_only {
        bail!("repo uninstall does not support --plan-only; nothing removed")
    }
    let receipt = uninstall_repo_package(
        &settings,
        &settings.join("registry.toml"),
        &a.package,
        a.keep_repo,
    )?;
    report(ctx, "uninstall", &receipt)?;
    Ok(true)
}

pub(super) fn enroll_selected_spot(
    ctx: &Context,
    args: &InstallArgs,
    offline: bool,
    c: &vibe_registry::source_candidates::RetainedSourceCandidate,
) -> Result<bool> {
    use vibe_registry::spot::catalog::{SpotCatalogClient, materialize_verified_package};
    let Some(alias) = c.source_evidence().registry.as_deref() else {
        return Ok(false);
    };
    let settings = super::app::global::settings_root()?;
    let rows = super::provider_packages::trusted(&settings)?;
    let Some(row) = rows
        .get(alias)
        .filter(|r| r.effective_type() == RegistryType::Spot)
    else {
        return Ok(false);
    };
    let offline = offline || args.offline;
    if args.plan_only || args.stop_requested {
        bail!("Spot enrollment requires a non-preview, non-stoppable transaction")
    }
    let transport = super::tg::open_spot_transport(settings.path(), offline)?;
    super::tg_auth::ensure_for_command(
        settings.path(),
        row.spot.as_ref().and_then(|s| s.account.as_deref()),
        transport.as_ref(),
    )?;
    let client = SpotCatalogClient::open(row, settings.path(), transport, offline, None)?;
    if c.source_evidence().source_url.as_deref()
        != Some(&format!("spot://telegram/{}", client.repo_id))
    {
        bail!("selected Spot registry identity changed")
    }
    let fetched = client.fetch_package_default(
        c.group().as_str(),
        c.name(),
        &c.version().to_string(),
        None,
    )?;
    let scratch = tempfile::tempdir()?;
    let root = scratch.path().join("package");
    let result = materialize_verified_package(&fetched, &root)?;
    let hash = format!(
        "sha256:{}",
        result.content_sha256.trim_start_matches("sha256:")
    );
    enroll(
        ctx,
        args,
        offline,
        &root,
        c.manifest(),
        &hash,
        c.source_evidence().source_url.as_deref().unwrap_or("spot"),
    )?;
    Ok(true)
}
