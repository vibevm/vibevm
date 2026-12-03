//! Compare the private payload with the previous release in the verified Spot catalog.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use anyhow::{Context, Result};
use specmark::spec;
use std::path::Path;
use vibe_publish::{
    PublishError::AnchorBaselineUnavailable,
    compat::{self, CompatReport},
};
use vibe_registry::spot::catalog::{SpotCatalogClient, materialize_verified_package};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
pub(super) fn check(
    client: &SpotCatalogClient,
    staged_payload: &Path,
    allow: bool,
) -> Result<Option<CompatReport>> {
    let candidate = compat::inventory(staged_payload)?;
    let (group, name) = candidate
        .coordinate
        .split_once('/')
        .context("invalid candidate coordinate")?;
    let versions = client
        .list_versions(group, name)
        .map_err(|_| AnchorBaselineUnavailable)?;
    let Some(version) = versions
        .into_iter()
        .filter(|v| v.cmp_precedence(&candidate.version).is_lt())
        .max()
    else {
        return Ok(None);
    };
    let fetched = client
        .fetch_package_default(group, name, &version.to_string(), None)
        .map_err(|_| AnchorBaselineUnavailable)?;
    let dir = tempfile::tempdir()?;
    materialize_verified_package(&fetched, dir.path()).map_err(|_| AnchorBaselineUnavailable)?;
    let baseline = compat::inventory(dir.path()).map_err(|_| AnchorBaselineUnavailable)?;
    if baseline.version != version || baseline.coordinate != candidate.coordinate {
        return Err(AnchorBaselineUnavailable.into());
    }
    Ok(compat::gate(&candidate, Some(&baseline), allow)?)
}
