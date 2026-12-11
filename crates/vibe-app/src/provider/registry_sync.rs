//! Reconcile declarations under the app-home lock, then the shared registry lock.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
);
use super::{protocol::launcher_id, *};
use crate::{Index, SettingsRoot};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};
use vibe_core::{
    global_registry::{GlobalRegistryError, mutate_registry_file_locked},
    manifest::{Manifest, ProviderRegistryConfig, RegistrySection, RegistryType},
};
pub(super) fn declarations_path(settings: &SettingsRoot, key: &str) -> PathBuf {
    settings
        .path()
        .join("providers/declarations")
        .join(format!("{:x}.json", Sha256::digest(key.as_bytes())))
}
fn owner(key: &str) -> Option<&str> {
    key.rsplit_once('@').map(|x| x.0)
}
fn newer(index: &Index, key: &str) -> Result<bool, ProviderError> {
    let (who, v) = key
        .rsplit_once('@')
        .ok_or_else(|| ProviderError::op("registry", "invalid package key"))?;
    let v: Version = v
        .parse()
        .map_err(|_| ProviderError::op("registry", "invalid owner version"))?;
    Ok(index.installations.iter().any(|(k, a)| {
        owner(k) == Some(who)
            && a.lifecycle.superseded_by.is_none()
            && a.package
                .version
                .parse::<Version>()
                .is_ok_and(|other| other > v)
    }))
}
fn owned(row: &RegistrySection, key: &str) -> bool {
    row.provider.as_ref().is_some_and(|p| {
        row.provided_by.as_deref() == Some(&p.provider_package)
            && owner(&p.provider_package) == owner(key)
    })
}
fn abort(path: &Path) -> GlobalRegistryError {
    GlobalRegistryError::Io {
        path: path.to_owned(),
        source: io::Error::other("provider registry reconciliation refused"),
    }
}
fn protect(settings: &SettingsRoot, index: &Index, id: &str) -> Result<(), ProviderError> {
    let deps = active_dependents_of_provider(settings, index, id)?;
    if deps.is_empty() {
        Ok(())
    } else {
        Err(ProviderError::HasDependents {
            provider_id: id.into(),
            dependents: deps.into_iter().map(|r| r.installation_key).collect(),
        })
    }
}
pub fn sync_installed_provider_registries(
    settings: &SettingsRoot,
    user_reg_path: &Path,
    installed_key: &str,
    manifest: &Manifest,
) -> Result<Vec<String>, ProviderError> {
    let err = |e| ProviderError::op("registry", e);
    let _lock = settings.lock().map_err(|e| err(e.to_string()))?;
    let index = Index::load(settings).map_err(|e| err(e.to_string()))?;
    let installed = index
        .installations
        .get(installed_key)
        .ok_or_else(|| err("installation not found".into()))?;
    if !manifest
        .package
        .as_ref()
        .is_some_and(|p| format!("{}/{}@{}", p.group, p.name, p.version) == installed_key)
        || installed.package.key() != installed_key
    {
        return Err(err("manifest owner mismatch".into()));
    }
    if newer(&index, installed_key)? {
        return Ok(vec![]);
    }
    let decls = &manifest.package_provider;
    for d in decls {
        let launcher = launcher_id(d)?;
        if !installed.launchers.iter().any(|l| l.id == launcher) {
            return Err(ProviderError::op(
                &d.id,
                "selected installer lacks provider launcher",
            ));
        }
    }
    let mut rejected = None;
    let result = mutate_registry_file_locked(user_reg_path, |cfg| {
        let mut rows = Vec::new();
        for row in &cfg.registries {
            if owned(row, installed_key) {
                let p = row.provider.as_ref().ok_or_else(|| abort(user_reg_path))?;
                if !decls
                    .iter()
                    .any(|d| d.id == p.provider_id && d.namespace_group == p.namespace_group)
                {
                    if let Err(e) = protect(settings, &index, &p.provider_id) {
                        rejected = Some(e);
                        return Err(abort(user_reg_path));
                    }
                }
            } else {
                if decls.iter().any(|d| {
                    row.name == d.id
                        || row.provider.as_ref().is_some_and(|p| {
                            p.provider_id == d.id || p.namespace_group == d.namespace_group
                        })
                }) {
                    rejected = Some(err("foreign registry alias or namespace collision".into()));
                    return Err(abort(user_reg_path));
                }
                rows.push(row.clone());
            }
        }
        let mut ids = Vec::new();
        for d in decls {
            let mut row = RegistrySection::new(d.id.clone(), "");
            row.r#type = Some(RegistryType::Provider);
            row.provided_by = Some(installed_key.into());
            row.provider = Some(ProviderRegistryConfig {
                provider_id: d.id.clone(),
                namespace_group: d.namespace_group.clone(),
                provider_package: installed_key.into(),
            });
            row.enabled = !cfg.registries.iter().any(|r| {
                owned(r, installed_key)
                    && r.provider.as_ref().is_some_and(|p| p.provider_id == d.id)
                    && !r.enabled
            });
            rows.push(row);
            ids.push(d.id.clone());
        }
        if !decls.is_empty() {
            ledger::publish(&declarations_path(settings, installed_key), decls).map_err(
                |source| GlobalRegistryError::Io {
                    path: declarations_path(settings, installed_key),
                    source,
                },
            )?;
        }
        cfg.registries = rows;
        Ok(ids)
    });
    result.map_err(|e| rejected.unwrap_or_else(|| err(e.to_string())))
}
pub fn unregister_provider_registries(
    settings: &SettingsRoot,
    user_reg_path: &Path,
    uninstalling_key: &str,
) -> Result<Vec<String>, ProviderError> {
    let err = |e| ProviderError::op("registry", e);
    let _lock = settings.lock().map_err(|e| err(e.to_string()))?;
    let index = Index::load(settings).map_err(|e| err(e.to_string()))?;
    if newer(&index, uninstalling_key)? {
        return Ok(vec![]);
    }
    let mut rejected = None;
    let result = mutate_registry_file_locked(user_reg_path, |cfg| {
        let mut removed = Vec::new();
        for row in cfg.registries.iter().filter(|r| owned(r, uninstalling_key)) {
            let id = &row
                .provider
                .as_ref()
                .ok_or_else(|| abort(user_reg_path))?
                .provider_id;
            if let Err(e) = protect(settings, &index, id) {
                rejected = Some(e);
                return Err(abort(user_reg_path));
            }
            removed.push(row.name.clone());
        }
        cfg.registries.retain(|r| !owned(r, uninstalling_key));
        Ok(removed)
    });
    result.map_err(|e| rejected.unwrap_or_else(|| err(e.to_string())))
}
