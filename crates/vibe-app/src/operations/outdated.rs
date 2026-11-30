//! `vibe app outdated` (`PROP-065#outdated`): every installed application
//! beside the newest version the configured registries offer for the same
//! package, without changing anything; held installations are reported as
//! held, kept previous installations are left out.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#outdated");

use specmark::spec;
use std::collections::BTreeMap;

use vibe_wire::generated::application_outdated as wire;

use crate::error::AppError;
use crate::index::{Index, Installation, PackageCoordinate};
use crate::settings::SettingsRoot;

/// Report every current installation of a home with the newest version
/// `latest` finds for its package (`group/name`, looked up once each).
///
/// ```
/// let dir = tempfile::tempdir().unwrap();
/// let settings = vibe_app::SettingsRoot::new(dir.path());
/// let report = vibe_app::outdated(&settings, &|_| Ok("1.0.0".into())).unwrap();
/// assert_eq!(report.protocol, "vibe-app-outdated/1");
/// assert!(report.installations.is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-065#outdated")]
pub fn outdated(
    settings: &SettingsRoot,
    latest: &dyn Fn(&PackageCoordinate) -> Result<String, String>,
) -> Result<wire::ApplicationOutdated, AppError> {
    let found =
        std::cell::RefCell::new(BTreeMap::<(String, String), Result<String, String>>::new());
    outdated_detailed(settings, &|record| {
        let package = &record.package;
        let result = found
            .borrow_mut()
            .entry((package.group.clone(), package.name.clone()))
            .or_insert_with(|| latest(package))
            .clone();
        result.map(|version| LatestVersion {
            version,
            content_hash: None,
        })
    })
}

/// Latest available version and optional content identity from the same source.
/// ```
/// use vibe_app::LatestVersion;
/// let latest = LatestVersion { version: "1.0.0".into(), content_hash: None };
/// assert!(latest.content_hash.is_none()); // A source may report only versions.
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestVersion {
    pub version: String,
    pub content_hash: Option<String>,
}

/// Report version updates and same-version upstream content changes.
pub fn outdated_detailed(
    settings: &SettingsRoot,
    latest: &dyn Fn(&Installation) -> Result<LatestVersion, String>,
) -> Result<wire::ApplicationOutdated, AppError> {
    let index = Index::load(settings)?;
    let mut installations = Vec::new();
    for (key, record) in &index.installations {
        if record.lifecycle.superseded_by.is_some() {
            continue;
        }
        let package = &record.package;
        let newest = latest(record);
        let held = record.lifecycle.held;
        let (latest, status, reason) = match newest {
            Err(reason) => (None, wire::Status::Unknown, Some(reason)),
            Ok(found) => {
                let newest = found.version;
                let newer = match (
                    semver::Version::parse(&newest),
                    semver::Version::parse(&package.version),
                ) {
                    (Ok(newest), Ok(installed)) => newest > installed,
                    _ => newest != package.version,
                };
                let status = match (held, newer) {
                    (true, _) => wire::Status::Held,
                    (false, true) => wire::Status::Outdated,
                    (false, false) => wire::Status::Current,
                };
                let reason = if !held && !newer && newest == package.version {
                    match (&record.content_hash, &found.content_hash) {
                        (Some(old), Some(new)) if old != new => Some(format!(
                            "Content hash changed: {} → {}; run `vibe install -g {}/{}@={} --refresh`",
                            short_hash(old),
                            short_hash(new),
                            package.group,
                            package.name,
                            package.version
                        )),
                        _ => None,
                    }
                } else {
                    None
                };
                (Some(newest), status, reason)
            }
        };
        installations.push(wire::Installation {
            key: key.clone(),
            slot: record.slot.clone(),
            package: wire::Package {
                group: package.group.clone(),
                name: package.name.clone(),
                version: package.version.clone(),
            },
            installed: package.version.clone(),
            latest,
            status,
            held,
            hidden: record.lifecycle.hidden,
            reason,
        });
    }
    Ok(wire::ApplicationOutdated {
        protocol: "vibe-app-outdated/1".into(),
        installations,
    })
}

fn short_hash(hash: &str) -> String {
    match hash.strip_prefix("sha256:") {
        Some(hex) => format!("sha256:{}", hex.chars().take(12).collect::<String>()),
        None => hash.chars().take(19).collect(),
    }
}
