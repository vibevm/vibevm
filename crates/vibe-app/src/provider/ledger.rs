//! The sidecar only binds live index keys; it never substitutes for the index.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#PROVIDER-APP-LIFECYCLE-AND-SEARCH");
use super::{ProviderError, ProviderInstallationRecord};
use crate::{Index, SettingsRoot};
use std::{collections::BTreeMap, fs, io, path::Path};
pub(super) fn publish(path: &Path, value: &impl serde::Serialize) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("invalid record path"))?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, value)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
type Records = BTreeMap<String, ProviderInstallationRecord>;
pub fn load_provider_installations(
    settings: &SettingsRoot,
) -> Result<BTreeMap<String, ProviderInstallationRecord>, ProviderError> {
    let path = settings.path().join("providers/installations.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| ProviderError::op("ledger", "malformed installations sidecar")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Records::new()),
        Err(e) => Err(ProviderError::op("ledger", e)),
    }
}
fn edit<T>(settings: &SettingsRoot, f: impl FnOnce(&mut Records) -> T) -> Result<T, ProviderError> {
    let _guard = settings
        .lock()
        .map_err(|e| ProviderError::op("ledger", e))?;
    let mut records = load_provider_installations(settings)?;
    let result = f(&mut records);
    publish(
        &settings.path().join("providers/installations.json"),
        &records,
    )
    .map_err(|e| ProviderError::op("ledger", e))?;
    Ok(result)
}
pub fn record_provider_installation(
    settings: &SettingsRoot,
    record: ProviderInstallationRecord,
) -> Result<(), ProviderError> {
    if record.installation_key
        != format!(
            "{}/{}@{}",
            record.namespace_group, record.name, record.version
        )
    {
        return Err(ProviderError::op(
            &record.provider_id,
            "installation key mismatch",
        ));
    }
    edit(settings, |map| {
        map.insert(record.installation_key.clone(), record);
    })
}
pub fn remove_provider_installation_record(
    settings: &SettingsRoot,
    installation_key: &str,
) -> Result<Option<ProviderInstallationRecord>, ProviderError> {
    edit(settings, |map| map.remove(installation_key))
}
pub fn active_dependents_of_provider(
    settings: &SettingsRoot,
    index: &Index,
    provider_id: &str,
) -> Result<Vec<ProviderInstallationRecord>, ProviderError> {
    Ok(load_provider_installations(settings)?
        .into_values()
        .filter(|r| {
            r.provider_id == provider_id && index.installations.contains_key(&r.installation_key)
        })
        .collect())
}
