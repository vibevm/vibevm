//! Data-only repository package enrollment. The lifecycle lock serializes
//! receipts and credentials; the registry lock also excludes non-package writers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
mod export;
mod ledger;
mod spot;
use crate::{RegistryError, vibepkg::invalid};
pub use export::export_spot_repo_package;
pub use ledger::list_installed_repo_packages;
use ledger::{Ledger, Undo};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};
use vibe_core::{
    GlobalRegistryConfig, Group, PackageKind,
    global_registry::{GlobalRegistryError, mutate_registry_file_locked},
    manifest::{Manifest, RegistrySection, RegistryType},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledRepoPackageReceipt {
    pub schema: u32,
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    pub content_hash: String,
    pub source_origin: String,
    pub description: Option<String>,
    pub owned_registries: Vec<OwnedRegistryRecord>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedRegistryRecord {
    pub alias: String,
    pub registry_type: RegistryType,
    pub spot_repo_id: Option<String>,
    pub spot_key_ref: Option<String>,
    pub has_plain_locator: bool,
}
pub struct RepoSpotOnline<'a> {
    pub account_alias: Option<&'a str>,
    pub transport: &'a dyn crate::spot::transport::TelegramTransport,
    pub join_consent: &'a mut dyn crate::spot::peers::JoinConsentPrompt,
}
impl InstalledRepoPackageReceipt {
    fn stamp(&self) -> String {
        format!("{}/{}@{}", self.group, self.name, self.version)
    }
    fn owns(&self, row: &RegistrySection) -> bool {
        row.provided_by.as_deref() == Some(&self.stamp())
            && self.owned_registries.iter().any(|r| r.alias == row.name)
    }
}
fn locked<T>(
    path: &Path,
    f: impl FnOnce(&mut GlobalRegistryConfig) -> Result<T, RegistryError>,
) -> Result<T, RegistryError> {
    let mut cause = None;
    mutate_registry_file_locked(path, |cfg| {
        f(cfg).map_err(|e| {
            cause = Some(e);
            GlobalRegistryError::Io {
                path: path.into(),
                source: std::io::Error::other("repo package operation refused"),
            }
        })
    })
    .map_err(|_| cause.unwrap_or_else(|| invalid("cannot update registry configuration")))
}
fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn origin(s: &str) -> String {
    if s.strip_prefix("vibepkg:sha256:").is_some_and(digest) {
        s.into()
    } else {
        crate::spot::share_link::parse_telegram_message_link(s)
            .map(|m| m.canonical_url)
            .unwrap_or_else(|| "local".into())
    }
}

#[allow(clippy::too_many_arguments)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES"
)]
pub fn enroll_repo_package(
    settings_dir: &Path,
    reg_path: &Path,
    effective_protected_aliases: &BTreeSet<String>,
    stage_root: &Path,
    manifest: &Manifest,
    content_hash: &str,
    source_origin: &str,
    offline: bool,
    mut spot_online: Option<RepoSpotOnline<'_>>,
) -> Result<InstalledRepoPackageReceipt, RegistryError> {
    // Public API can also be called directly: validate the on-disk manifest and bind it to the supplied one.
    let actual = Manifest::read(stage_root.join(Manifest::FILENAME))
        .map_err(|_| invalid("invalid package manifest"))?;
    if &actual != manifest {
        return Err(invalid("staged manifest changed"));
    }
    let p = actual.require_package()?;
    if p.kind != PackageKind::Repo || manifest.repository.is_empty() {
        return Err(invalid("expected a repo package"));
    }
    if !content_hash.strip_prefix("sha256:").is_some_and(digest) {
        return Err(invalid("invalid package tree hash"));
    }
    let mut aliases = BTreeSet::new();
    for d in &manifest.repository {
        if matches!(d.alias.as_str(), "default" | "vibespecs")
            || effective_protected_aliases.contains(&d.alias)
            || !aliases.insert(d.alias.clone())
            || vibe_safefs::ensure_safe_component(&d.alias).is_err()
        {
            return Err(invalid("duplicate, protected or invalid repository alias"));
        }
        if d.registry_type == RegistryType::Spot && (offline || spot_online.is_none()) {
            return Err(invalid(
                "Spot enrollment requires an online account and join consent",
            ));
        }
    }
    let ledger = Ledger::open(settings_dir)?;
    let _lock = ledger.lock()?;
    let receipts = ledger.list()?;
    let old = receipts
        .iter()
        .find(|r| r.group == p.group && r.name == p.name);
    let mut result = InstalledRepoPackageReceipt {
        schema: 1,
        group: p.group.clone(),
        name: p.name.clone(),
        version: p.version.clone(),
        content_hash: content_hash.into(),
        source_origin: origin(source_origin),
        description: p.description.clone(),
        owned_registries: vec![],
    };
    let mut undo = Undo::new(settings_dir);
    let mut receipt_written = false;
    let updated = locked(reg_path, |cfg| {
        for row in &cfg.registries {
            if aliases.contains(&row.name) && !old.is_some_and(|o| o.owns(row)) {
                return Err(invalid("repository alias already owned by another source"));
            }
        }
        // Verify the whole batch before writing a single key or private locator.
        let prepared = manifest
            .repository
            .iter()
            .map(|d| spot::prepare(settings_dir, stage_root, d, spot_online.as_mut()))
            .collect::<Result<Vec<_>, _>>()?;
        let disabled: BTreeSet<_> = cfg
            .registries
            .iter()
            .filter(|r| !r.enabled)
            .map(|r| r.name.clone())
            .collect();
        cfg.registries.retain(|r| !old.is_some_and(|o| o.owns(r)));
        for (d, prep) in manifest.repository.iter().zip(prepared) {
            let (mut row, has_plain_locator) = prep.persist(settings_dir, d, &mut undo)?;
            row.enabled = !disabled.contains(&d.alias);
            row.provided_by = Some(result.stamp());
            result.owned_registries.push(OwnedRegistryRecord {
                alias: d.alias.clone(),
                registry_type: d.registry_type,
                spot_repo_id: row.spot.as_ref().and_then(|s| s.repo_id.clone()),
                spot_key_ref: row.spot.as_ref().and_then(|s| s.key_ref.clone()),
                has_plain_locator,
            });
            cfg.registries.push(row);
        }
        ledger.save(&result)?;
        receipt_written = true;
        Ok(())
    });
    if let Err(err) = updated {
        if receipt_written {
            if let Some(prev) = old {
                ledger.save(prev)?;
            } else {
                ledger.remove(&result)?;
            }
        }
        undo.rollback()?;
        return Err(err);
    }
    if let Some(old) = old {
        ledger.collect(reg_path, old)?;
    }
    Ok(result)
}

pub fn uninstall_repo_package(
    settings_dir: &Path,
    reg_path: &Path,
    target: &str,
    keep_repo: bool,
) -> Result<InstalledRepoPackageReceipt, RegistryError> {
    let ledger = Ledger::open(settings_dir)?;
    let _lock = ledger.lock()?;
    let all = ledger.list()?;
    let mut matches = all
        .into_iter()
        .filter(|r| target == r.name || target == format!("{}/{}", r.group, r.name));
    let receipt = matches
        .next()
        .ok_or_else(|| invalid("repo package not installed"))?;
    if matches.next().is_some() {
        return Err(invalid("ambiguous repo package name; specify group/name"));
    }
    locked(reg_path, |cfg| {
        cfg.registries.retain_mut(|r| {
            if !receipt.owns(r) {
                true
            } else if keep_repo {
                r.provided_by = None;
                true
            } else {
                false
            }
        });
        Ok(())
    })?;
    ledger.collect_excluding(reg_path, &receipt)?;
    ledger.remove(&receipt)?;
    Ok(receipt)
}
