use super::*;

/// Describe a bare platform zip by its own embedded `DISTRIBUTION.json`
/// (`PROP-019#release-sources`). The outer digest is the file's own, so
/// such a release is verified for internal consistency only — every
/// component against the embedded manifest — and the caller says so.
pub(in crate::commands::vvm::bundle) fn synthesize_platform(
    zip: &Path,
    version: &str,
    target: &str,
) -> Result<PlatformDistributionFragment> {
    let shown = zip.display().to_string();
    let file = std::fs::File::open(zip).with_context(|| format!("opening `{shown}`"))?;
    let mut archive = zip::ZipArchive::new(file).with_context(|| format!("reading `{shown}`"))?;
    let mut bytes = Vec::new();
    archive
        .by_name(DISTRIBUTION_MANIFEST_FILENAME)
        .with_context(|| format!("`{shown}` carries no `{DISTRIBUTION_MANIFEST_FILENAME}`"))?
        .take(DISTRIBUTION_MANIFEST_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("reading `{DISTRIBUTION_MANIFEST_FILENAME}` in `{shown}`"))?;
    let bundle = BundleDistributionManifest::from_json_slice(&bytes)
        .with_context(|| format!("the manifest inside `{shown}`"))?;
    if bundle.version != version || bundle.target != target {
        bail!(
            "`{shown}` holds vibevm {} for {}, not {version} for {target} \
             (violates spec://org.vibevm.core/vibevm/common/PROP-019#release-sources; \
              fix: name the file after the release it holds)",
            bundle.version,
            bundle.target
        );
    }
    let digest = file_digest(zip)?;
    let size = std::fs::metadata(zip)
        .with_context(|| format!("reading `{shown}`"))?
        .len();
    let vibe = bundle
        .components
        .iter()
        .find(|component| component.name == DistributionComponentName::Vibe)
        .with_context(|| format!("`{shown}` declares no `vibe` component"))?;
    let windows = target.contains("windows");
    let bootstrap = DistributionAsset {
        name: format!(
            "vibe-bootstrap-{target}{}",
            if windows { ".exe" } else { "" }
        ),
        size: vibe.size,
        digest: vibe.digest.clone(),
    };
    let asset = DistributionAsset {
        name: bundle_file_name(version, target),
        size,
        digest,
    };
    PlatformDistributionFragment::new(asset, bootstrap, bundle).map_err(Into::into)
}

/// `sha256:<hex>` of a file, streamed.
fn file_digest(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file =
        std::fs::File::open(path).with_context(|| format!("opening `{}`", path.display()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)
        .with_context(|| format!("reading `{}`", path.display()))?;
    Ok(format!("sha256:{:x}", hasher.finalize()))
}
