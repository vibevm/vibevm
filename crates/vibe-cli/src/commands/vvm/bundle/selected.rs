use super::*;

/// Install one selected platform bundle, returning whether an existing
/// immutable instance was reused instead of a new one allocated.
///
/// The manifest already names the bundle's digest, and an instance already
/// installed from those exact bytes is verified in place — so an unchanged
/// release is recognised BEFORE the bundle is fetched, and costs no download
/// at all. Every actual install still walks the full verified path: fetch,
/// hash, open, cross-check the embedded manifest, extract.
pub(super) fn install_selected(
    remote: &RemoteContext<'_>,
    platform: &PlatformDistributionFragment,
    dir: &ReleaseDir,
    token: Option<&Token>,
    force: bool,
) -> Result<bool> {
    let existing = remote.progress.task("Checking installed generation");
    if !force
        && let Some(outcome) = archive::installed_from_published_bundle_observed(
            remote.store,
            &platform.bundle,
            &platform.asset,
            &existing.progress(),
        )?
    {
        existing.detail(format!("reusing intact {}", outcome.record.selector()));
        existing.finish();
        if remote.command == "self:update"
            && report_if_current(
                remote.ctx,
                remote.env,
                remote.store,
                &outcome.record,
                remote.command,
            )?
        {
            return Ok(true);
        }
        let _lock = InstallLock::acquire(remote.store)?;
        return finish_install(remote, &outcome);
    }
    if force {
        existing.skip("fresh generation requested");
    } else {
        existing.detail("no intact generation matches the published bundle");
        existing.finish();
    }
    let bundle_url = dir.asset(&platform.asset.name)?;
    // The bundle is the lane's only other request. Getting here means the
    // release is NOT already held from these exact bytes, so there is
    // nothing local left to satisfy the verb with and an offline run says
    // so — before the download path is even allocated.
    refuse_remote_offline(remote, &bundle_url)?;
    let download = remote.progress.task("Downloading release bundle");
    download.detail(format!("GET {}", safe_url(&bundle_url)));
    download.set_progress(0, Some(platform.asset.size), "bytes");
    let bundle_path = download_path(remote.store, &platform.asset.name);
    if let Err(error) = remote.store.guard_mutation_path(&bundle_path) {
        download.fail("release bundle destination was rejected");
        return Err(error.into());
    }
    if let Err(error) = remote.downloader.download_authorized(
        &cache_busted(&bundle_url),
        &bundle_path,
        platform.asset.size,
        Some(platform.asset.size),
        &download,
        token,
    ) {
        download.fail("release bundle download failed");
        return Err(error);
    }
    download.finish();
    let _cleanup = DownloadCleanup(bundle_path.clone());
    let _lock = InstallLock::acquire(remote.store)?;
    let install = remote
        .progress
        .task("Verifying and extracting release bundle");
    let outcome = match archive::install_bundle_observed(
        remote.store,
        &bundle_path,
        &platform.bundle,
        &platform.asset,
        force,
        &install.progress(),
    ) {
        Ok(outcome) => {
            install.finish();
            outcome
        }
        Err(error) => {
            install.fail("release bundle verification or extraction failed");
            return Err(error);
        }
    };
    px_lane::ensure_px(remote, &px_lane::px_dirs(dir), token, false)?; // PROP-019 `#companion-tools`
    finish_install(remote, &outcome)
}
