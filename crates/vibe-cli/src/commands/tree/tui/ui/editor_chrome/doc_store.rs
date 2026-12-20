#![deny(unsafe_code)]
use crate::commands::workspace_tui::tui_store::TuiStoreLayout;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io, path::Path};

const MAX_ENTRIES: usize = 512;
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub(crate) struct DocOverrides {
    pub soft_wrap: Option<bool>,
    pub column_width: Option<u16>,
    pub sheet_left_offset: Option<i16>,
    pub sheet_right_offset: Option<i16>,
    pub margins: Option<[u16; 4]>,
    pub width_mode: Option<String>,
    pub special_chars: Option<String>,
    pub last_used: u64,
}
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct DocStore {
    docs: BTreeMap<String, DocOverrides>,
}

fn key(path: &Path) -> io::Result<String> {
    let path = match path.canonicalize() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // After a rename the leaf is gone, but its parent may still be a symlink.
            let absolute = std::path::absolute(path)?;
            match (absolute.parent(), absolute.file_name()) {
                (Some(parent), Some(name)) => parent
                    .canonicalize()
                    .map(|p| p.join(name))
                    .unwrap_or(absolute),
                _ => absolute,
            }
        }
        result => result?,
    };
    Ok(format!(
        "{:x}",
        Sha256::digest(path.as_os_str().as_encoded_bytes())
    ))
}
impl DocStore {
    pub fn load(layout: &TuiStoreLayout) -> Self {
        let mut store: Self = layout.read_toml(&layout.editor_docs_file());
        store
            .docs
            .retain(|k, _| k.len() == 64 && k.bytes().all(|c| c.is_ascii_hexdigit()));
        store.trim();
        store
    }
    fn trim(&mut self) {
        if self.docs.len() > MAX_ENTRIES {
            let mut ages: Vec<_> = self
                .docs
                .iter()
                .map(|(k, v)| (v.last_used, k.clone()))
                .collect();
            ages.sort_unstable();
            for (_, key) in ages.into_iter().take(self.docs.len() - MAX_ENTRIES) {
                self.docs.remove(&key);
            }
        }
    }
    // Logical time avoids ties and clock rollback; compact before TOML's signed limit.
    fn tick(&mut self) -> u64 {
        let last = self
            .docs
            .values()
            .map(|v| v.last_used)
            .max()
            .unwrap_or_default();
        if last < i64::MAX as u64 {
            return last + 1;
        }
        let mut entries: Vec<_> = self.docs.values_mut().collect();
        entries.sort_by_key(|v| v.last_used);
        for (i, v) in entries.into_iter().enumerate() {
            v.last_used = i as u64;
        }
        self.docs.len() as u64
    }
    pub fn get(&mut self, path: &Path) -> io::Result<Option<&DocOverrides>> {
        let k = key(path)?;
        let now = self.tick();
        Ok(self.docs.get_mut(&k).map(|v| {
            v.last_used = now;
            &*v
        }))
    }
    pub fn set(&mut self, path: &Path, mut value: DocOverrides) -> io::Result<()> {
        let k = key(path)?;
        value.last_used = self.tick();
        self.docs.insert(k, value);
        self.trim();
        Ok(())
    }
    pub fn rename_path(&mut self, old: &Path, new: &Path) -> io::Result<bool> {
        let old_key = key(old)?;
        if !self.docs.contains_key(&old_key) {
            return Ok(false);
        }
        let new_key = key(new)?;
        let now = self.tick();
        let mut entry = self.docs.remove(&old_key).expect("entry checked above");
        entry.last_used = now;
        self.docs.insert(new_key, entry);
        Ok(true)
    }
    pub fn reset(&mut self, path: &Path) -> io::Result<()> {
        self.docs.remove(&key(path)?);
        Ok(())
    }
    pub fn save(&self, layout: &TuiStoreLayout) -> io::Result<()> {
        layout.write_toml(&layout.editor_docs_file(), self)
    }
}
#[test]
fn private_roundtrip_reset_and_lru() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    let path = dir.path().join("session.md");
    std::fs::write(&path, "")?;
    let mut store = DocStore::load(&layout);
    let val = DocOverrides {
        soft_wrap: Some(false),
        sheet_left_offset: Some(-42),
        special_chars: Some("all".into()),
        ..Default::default()
    };
    store.set(&path, val.clone())?;
    for i in 1..MAX_ENTRIES {
        store.set(&dir.path().join(i.to_string()), Default::default())?;
    }
    store.get(&path)?;
    store.set(&dir.path().join("20261219.md"), Default::default())?;
    store.save(&layout)?;
    let raw = std::fs::read_to_string(layout.editor_docs_file())?;
    assert!(!raw.contains("session.md") && !raw.contains("20261219.md"));
    let mut store = DocStore::load(&layout);
    assert_eq!(store.docs.len(), MAX_ENTRIES);
    assert!(store.get(&dir.path().join("1"))?.is_none());
    let mut actual = store.get(&path)?.unwrap().clone();
    actual.last_used = 0;
    assert_eq!(actual, val);
    store.reset(&path)?;
    store.save(&layout)?;
    assert!(DocStore::load(&layout).get(&path)?.is_none());
    Ok(())
}

#[test]
fn rename_after_file_left_its_original_directory() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let parent = dir.path().join("source");
    std::fs::create_dir(&parent)?;
    #[cfg(unix)]
    let parent = {
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(parent, &alias)?;
        alias
    };
    let old = parent.join("before.md");
    let new = dir.path().join("after.md");
    std::fs::write(&old, "")?;
    let mut store = DocStore::default();
    store.set(
        &old,
        DocOverrides {
            soft_wrap: Some(false),
            ..Default::default()
        },
    )?;
    std::fs::rename(&old, &new)?;
    assert!(store.rename_path(&old, &new)?);
    assert!(!store.rename_path(&old, &new)?);
    assert_eq!(store.docs[&key(&new)?].last_used, 2);
    assert_eq!(store.get(&new)?.unwrap().soft_wrap, Some(false));
    Ok(())
}
