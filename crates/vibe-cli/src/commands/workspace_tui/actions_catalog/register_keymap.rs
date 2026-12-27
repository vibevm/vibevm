#![deny(unsafe_code)]
//! Personal register chords are strings (comma-separated alternatives) or false.
//! Keep the legacy store for actions with no writable register owner.
use super::super::shortcuts_view::aliases::ACTIONS;
use super::{WorkspaceActionBundle, alternatives};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::Path,
    sync::LazyLock,
};
use toml::Value;
use vibe_actions::{KeymapOverlay, RawBindingEntry};
use vibe_core::keymap_store::{LoadedKeymapFile, load_keymap_file, save_keymap_file};
use vibe_settings::{
    persist::patch,
    schema::register::{Access, Descriptor, inventory},
};

type Bindings = BTreeMap<String, Vec<String>>;
// Several search terms invoke the same command. Read both, use the primary
// register owner for new edits, and clear all aliases on reset.
pub(super) static OWNERS: LazyLock<BTreeMap<String, Vec<&'static Descriptor>>> =
    LazyLock::new(|| {
        let mut owners = BTreeMap::<_, Vec<_>>::new();
        for &(id, group, name) in ACTIONS {
            if let Some(row) = inventory().find(|r| r.id == id && r.access == Access::Personal) {
                owners
                    .entry(format!("action://{group}/{name}"))
                    .or_default()
                    .push(row);
            }
        }
        owners
    });
pub(super) fn fixed(group: &str, name: &str) -> bool {
    static FIXED: LazyLock<BTreeSet<(&str, &str)>> = LazyLock::new(|| {
        ACTIONS
            .iter()
            .filter_map(|&(id, g, n)| {
                inventory()
                    .any(|r| r.id == id && r.access == Access::External)
                    .then_some((g, n))
            })
            .collect()
    });
    FIXED.contains(&(group, name))
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid shortcut settings")
}
fn encode(row: &Descriptor, keys: &[String]) -> io::Result<Value> {
    let value = if keys.is_empty() {
        Value::Boolean(false)
    } else {
        Value::String(keys.join(", "))
    };
    if !row.rule.valid(&value) || decode(&value)? != keys {
        return Err(invalid());
    }
    Ok(value)
}
fn decode(v: &Value) -> io::Result<Vec<String>> {
    if v.as_bool() == Some(false) {
        return Ok(vec![]);
    }
    let s = v.as_str().ok_or_else(invalid)?;
    if s.ends_with(", ") {
        return Err(invalid());
    }
    // The comma itself is a valid shortcut, including Ctrl+,.
    if s == "," {
        return Ok(vec![s.into()]);
    }
    Ok(alternatives(s).map(|k| k.trim().to_owned()).collect())
}
fn leaf(row: &Descriptor) -> &str {
    row.key
        .strip_prefix("agents.keybindings.common.")
        .expect("shortcut owner")
}
fn common(table: &toml::Table) -> io::Result<Option<&toml::Table>> {
    let mut t = table;
    for name in ["agents", "keybindings", "common"] {
        let Some(v) = t.get(name) else {
            return Ok(None);
        };
        t = v.as_table().ok_or_else(invalid)?;
    }
    Ok(Some(t))
}
fn source(path: &Path) -> io::Result<Option<String>> {
    patch::check(path)?;
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn parse(raw: &Option<String>) -> io::Result<toml::Table> {
    toml::from_str(raw.as_deref().unwrap_or_default()).map_err(|_| invalid())
}
#[derive(Default)]
pub(super) struct RegisterMap {
    snapshot: Option<String>,
    local_path: Option<std::path::PathBuf>,
    local_snapshot: Option<String>,
    values: Bindings,
    pub warnings: Vec<String>,
    blocked: bool,
}
impl RegisterMap {
    pub fn load(
        path: &Path,
        root: Option<&Path>,
        loaded: &mut LoadedKeymapFile,
        overlay: &mut KeymapOverlay,
        b: &WorkspaceActionBundle,
    ) -> Self {
        let mut state = Self::default();
        if state.read(path, root, loaded, overlay, b).is_err() {
            state.blocked = true;
            state.warnings.push("agents.keybindings.common".into());
        }
        state
    }
    fn read(
        &mut self,
        path: &Path,
        root: Option<&Path>,
        loaded: &mut LoadedKeymapFile,
        overlay: &mut KeymapOverlay,
        b: &WorkspaceActionBundle,
    ) -> io::Result<()> {
        let settings = path.with_file_name("settings.toml");
        self.snapshot = source(&settings)?;
        let table = parse(&self.snapshot)?;
        let empty = toml::Table::new();
        let global = common(&table)?.unwrap_or(&empty);
        self.local_path = root.map(|r| r.join(".vibe/settings.local.toml"));
        if let Some(local) = &self.local_path {
            self.local_snapshot = source(local)?;
        }
        let local = parse(&self.local_snapshot)?;
        let project = common(&local)?.unwrap_or(&empty);
        let mut bindings = overlay.to_raw_bindings();
        let mut migrated = BTreeSet::new();
        let mut changes = BTreeMap::new();
        for (addr, owners) in OWNERS.iter() {
            let mut keys = vec![];
            let mut present = false;
            let mut valid = false;
            // All aliases for one action belong to the highest layer defining any of them.
            let active = if owners.iter().any(|r| project.contains_key(leaf(r))) {
                project
            } else {
                global
            };
            for row in owners {
                let Some(v) = active.get(leaf(row)) else {
                    continue;
                };
                present = true;
                let Ok(list) = decode(v) else {
                    self.warnings.push(row.key.clone());
                    continue;
                };
                let raw = BTreeMap::from([(
                    addr.clone(),
                    RawBindingEntry {
                        line: 0,
                        keys: list.clone(),
                    },
                )]);
                if !row.rule.valid(v)
                    || !KeymapOverlay::from_raw_bindings(&raw, &b.registry)
                        .1
                        .is_empty()
                {
                    self.warnings.push(row.key.clone());
                    continue;
                }
                valid = true;
                keys.extend(list);
            }
            if present && !valid {
                continue;
            }
            if let Some(old) = bindings.get(addr) {
                if !owners.iter().any(|r| global.contains_key(leaf(r))) {
                    changes.insert(leaf(owners[0]), Some(encode(owners[0], old)?));
                }
                migrated.insert(addr.clone());
            }
            if present {
                bindings.insert(addr.clone(), keys);
            }
        }
        let raw = bindings
            .into_iter()
            .map(|(addr, keys)| (addr, RawBindingEntry { line: 0, keys }))
            .collect();
        *overlay = KeymapOverlay::from_raw_bindings(&raw, &b.registry).0;
        self.values = overlay.to_raw_bindings();
        if !migrated.is_empty() {
            // Install first. On interruption the next load sees canonical
            // precedence and can safely retry just the legacy cleanup.
            self.snapshot = install(&settings, &self.snapshot, &changes)?;
            let keep = loaded
                .entries
                .keys()
                .filter(|k| !migrated.contains(*k))
                .cloned()
                .collect();
            save_keymap_file(path, loaded, &Bindings::new(), &keep)?;
            *loaded = load_keymap_file(path);
        }
        Ok(())
    }
    pub fn save(
        &self,
        path: &Path,
        prev: &LoadedKeymapFile,
        mut next: Bindings,
        preserve: &BTreeSet<String>,
    ) -> io::Result<()> {
        if self.blocked {
            return Err(invalid());
        }
        let table = parse(&self.snapshot)?;
        let global = common(&table)?;
        let mut global_changes = BTreeMap::new();
        let mut local_changes = BTreeMap::new();
        let local = parse(&self.local_snapshot)?;
        let project = common(&local)?;
        for (addr, owners) in OWNERS.iter() {
            let keys = next.remove(addr);
            if self.values.get(addr) == keys.as_ref() {
                continue;
            }
            let local_owner = owners
                .iter()
                .find(|r| project.is_some_and(|t| t.contains_key(leaf(r))));
            let (changes, primary) = if let Some(row) = local_owner {
                (&mut local_changes, *row)
            } else {
                let primary = owners
                    .iter()
                    .copied()
                    .find(|r| global.is_some_and(|t| t.contains_key(leaf(r))))
                    .unwrap_or(owners[0]);
                (&mut global_changes, primary)
            };
            for row in owners {
                changes.insert(leaf(row), None);
            }
            if let Some(keys) = keys {
                changes.insert(leaf(primary), Some(encode(primary, &keys)?));
            }
        }
        if let Some(local) = &self.local_path
            && source(local)? != self.local_snapshot
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "reload settings.local.toml",
            ));
        }
        let settings = path.with_file_name("settings.toml");
        let after = install(&settings, &self.snapshot, &global_changes)?;
        let save = || {
            let local_after = if let Some(local) = &self.local_path {
                install(local, &self.local_snapshot, &local_changes)?
            } else {
                None
            };
            if let Err(e) = save_keymap_file(path, prev, &next, preserve) {
                if let Some(local) = &self.local_path
                    && local_after != self.local_snapshot
                {
                    replace(local, &local_after, self.local_snapshot.as_deref())?;
                }
                return Err(e);
            }
            Ok(())
        };
        if let Err(e) = save() {
            if after != self.snapshot {
                replace(&settings, &after, self.snapshot.as_deref())?;
            }
            return Err(e);
        }
        Ok(())
    }
}
fn install(
    path: &Path,
    before: &Option<String>,
    changes: &BTreeMap<&str, Option<Value>>,
) -> io::Result<Option<String>> {
    if changes.is_empty() {
        return Ok(before.clone());
    }
    let mut table = parse(before)?;
    let mut t = &mut table;
    for name in ["agents", "keybindings", "common"] {
        t = t
            .entry(name)
            .or_insert_with(|| Value::Table(Default::default()))
            .as_table_mut()
            .ok_or_else(invalid)?;
    }
    for (&name, v) in changes {
        if let Some(value) = v {
            t.insert(name.into(), value.clone());
        } else {
            t.remove(name);
        }
    }
    let text = toml::to_string(&table).map_err(|_| invalid())?;
    replace(path, before, Some(&text))?;
    Ok(Some(text))
}
fn replace(path: &Path, before: &Option<String>, text: Option<&str>) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let lock = path.with_added_extension("lock");
    patch::check(&lock)?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(lock)?;
    guard.try_lock().map_err(io::Error::from)?;
    if &source(path)? != before {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "reload settings.toml",
        ));
    }
    if let Some(text) = text {
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|e| e.error)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}
