//! Receipt inventory, cross-reference GC and batch rollback.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
use super::{InstalledRepoPackageReceipt as Receipt, invalid, locked};
use crate::{RegistryError, spot::accounts::SpotStorageLayout};
use std::path::Path;
use vibe_safefs::{LockGuard, Pinned, Project, ensure_safe_component};
fn fail() -> RegistryError {
    invalid("cannot safely access repo package ledger")
}
pub(super) struct Ledger<'a> {
    settings: &'a Path,
    project: Project,
    dir: Pinned,
}
impl<'a> Ledger<'a> {
    pub(super) fn open(settings: &'a Path) -> Result<Self, RegistryError> {
        let absolute = std::path::absolute(settings).map_err(|_| fail())?;
        let store = vibe_safefs::ExternalStore::open_or_create(&absolute).map_err(|_| fail())?;
        let project = Project::open(store.path()).map_err(|_| fail())?;
        let dir = project
            .dir(&["repos", "installed"], true)
            .map_err(|_| fail())?;
        Ok(Self {
            settings,
            project,
            dir,
        })
    }
    pub(super) fn lock(&self) -> Result<LockGuard, RegistryError> {
        self.dir.lock("ledger.lock").map_err(|_| fail())
    }
    fn name(r: &Receipt) -> Result<String, RegistryError> {
        ensure_safe_component(&r.name).map_err(|_| fail())?;
        let name = format!("{}__{}.json", r.group, r.name);
        ensure_safe_component(&name).map_err(|_| fail())?;
        Ok(name)
    }
    pub(super) fn list(&self) -> Result<Vec<Receipt>, RegistryError> {
        let mut out = vec![];
        for entry in self.dir.path().read_dir().map_err(|_| fail())? {
            let entry = entry.map_err(|_| fail())?;
            if entry.path().extension() != Some("json".as_ref()) {
                continue;
            }
            let name = entry.file_name().into_string().map_err(|_| fail())?;
            let bytes = self
                .project
                .read_file_bounded_in(&self.dir, &name, 4 << 20)
                .map_err(|_| fail())?
                .ok_or_else(fail)?;
            let r: Receipt = serde_json::from_slice(&bytes).map_err(|_| fail())?;
            if r.schema != 1 || Self::name(&r)? != name {
                return Err(fail());
            }
            out.push(r);
        }
        out.sort_by(|a, b| (&a.group, &a.name).cmp(&(&b.group, &b.name)));
        Ok(out)
    }
    pub(super) fn save(&self, r: &Receipt) -> Result<(), RegistryError> {
        let data = serde_json::to_vec_pretty(r).map_err(|_| fail())?;
        self.project
            .write_atomic_in_with_mode(&self.dir, &Self::name(r)?, &data, Some(0o600))
            .map_err(|_| fail())?;
        Ok(())
    }
    pub(super) fn remove(&self, r: &Receipt) -> Result<(), RegistryError> {
        self.project
            .remove_file_in(&self.dir, &Self::name(r)?)
            .map_err(|_| fail())?;
        Ok(())
    }
    pub(super) fn collect(&self, path: &Path, old: &Receipt) -> Result<(), RegistryError> {
        self.gc(path, old, false)
    }
    pub(super) fn collect_excluding(
        &self,
        path: &Path,
        old: &Receipt,
    ) -> Result<(), RegistryError> {
        self.gc(path, old, true)
    }
    fn gc(&self, path: &Path, old: &Receipt, exclude: bool) -> Result<(), RegistryError> {
        let mut others = self.list()?;
        if exclude {
            others.retain(|r| r.name != old.name || r.group != old.group);
        }
        // Take the writer lock again AFTER unpublishing. Never delete on an ambiguous read.
        locked(path, |cfg| {
            let layout = SpotStorageLayout::from_settings_dir(self.settings);
            for o in &old.owned_registries {
                let refs = || others.iter().flat_map(|r| &r.owned_registries);
                if let Some(key) = &o.spot_key_ref
                    && !refs().any(|r| r.spot_key_ref.as_ref() == Some(key))
                    && !cfg
                        .registries
                        .iter()
                        .filter_map(|r| r.spot.as_ref())
                        .any(|s| s.key_ref.as_ref() == Some(key))
                {
                    layout.delete_key_record(key).map_err(|_| fail())?;
                }
                if o.has_plain_locator
                    && let Some(id) = &o.spot_repo_id
                    && !refs().any(|r| {
                        r.alias == o.alias
                            && r.has_plain_locator
                            && r.spot_repo_id.as_ref() == Some(id)
                    })
                    && !cfg.registries.iter().any(|r| {
                        r.name == o.alias
                            && r.spot.as_ref().is_some_and(|s| {
                                s.key_ref.is_none()
                                    && s.repo_id.as_ref() == Some(id)
                                    && s.registry.url.as_deref()
                                        == Some(&crate::spot::spot_telegram_locator(id))
                            })
                    })
                {
                    remove_locator(&self.project, &o.alias, id)?;
                }
            }
            Ok(())
        })
    }
}
fn remove_locator(project: &Project, alias: &str, id: &str) -> Result<(), RegistryError> {
    if let Some(dir) = project
        .dir_if_present(&["tg", "private", "locators", alias])
        .map_err(|_| fail())?
    {
        project.remove_file_in(&dir, id).map_err(|_| fail())?;
    }
    Ok(())
}
pub fn list_installed_repo_packages(settings_dir: &Path) -> Result<Vec<Receipt>, RegistryError> {
    if !settings_dir.try_exists().map_err(|_| fail())? {
        return Ok(vec![]);
    }
    let project = Project::open(settings_dir).map_err(|_| fail())?;
    let Some(dir) = project
        .dir_if_present(&["repos", "installed"])
        .map_err(|_| fail())?
    else {
        return Ok(vec![]);
    };
    let ledger = Ledger {
        settings: settings_dir,
        project,
        dir,
    };
    let _lock = ledger.lock()?;
    ledger.list()
}

pub(super) struct Undo<'a> {
    settings: &'a Path,
    pub(super) keys: Vec<String>,
    locators: Vec<(String, String, Option<Vec<u8>>)>,
}
impl<'a> Undo<'a> {
    pub(super) fn new(settings: &'a Path) -> Self {
        Self {
            settings,
            keys: vec![],
            locators: vec![],
        }
    }
    pub(super) fn before_locator(&mut self, alias: &str, id: &str) -> Result<(), RegistryError> {
        let project = Project::open(self.settings).map_err(|_| fail())?;
        let dir = project
            .dir_if_present(&["tg", "private", "locators", alias])
            .map_err(|_| fail())?;
        let old = dir
            .map(|d| project.read_file_bounded_in(&d, id, 65536))
            .transpose()
            .map_err(|_| fail())?
            .flatten();
        self.locators.push((alias.into(), id.into(), old));
        Ok(())
    }
    pub(super) fn rollback(self) -> Result<(), RegistryError> {
        let layout = SpotStorageLayout::from_settings_dir(self.settings);
        for key in self.keys {
            layout.delete_key_record(&key).map_err(|_| fail())?;
        }
        let project = Project::open(self.settings).map_err(|_| fail())?;
        for (a, id, old) in self.locators {
            if let Some(bytes) = old {
                let dir = project
                    .dir(&["tg", "private", "locators", &a], false)
                    .map_err(|_| fail())?;
                project
                    .write_atomic_in_with_mode(&dir, &id, &bytes, Some(0o600))
                    .map_err(|_| fail())?;
            } else {
                remove_locator(&project, &a, &id)?;
            }
        }
        Ok(())
    }
}
