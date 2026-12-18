//! User-local shortcut overrides. Action lookup and shortcut validation belong
//! to the caller; an empty array explicitly unbinds an action.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use toml_edit::{Array, Document, DocumentMut, Item, Table, value};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeymapFileIssueKind {
    ReadError,
    SyntaxError,
    UnsupportedSchema,
    InvalidBindingsTable,
    InvalidBindingValue,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeymapFileIssue {
    pub line: Option<usize>,
    pub entry: Option<String>,
    pub kind: KeymapFileIssueKind,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawBindingEntry {
    pub line: usize,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoadedKeymapFile {
    pub path: PathBuf,
    pub existed: bool,
    pub syntax_corrupt: bool,
    pub entries: BTreeMap<String, RawBindingEntry>,
    pub issues: Vec<KeymapFileIssue>,
    raw_source: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SaveOutcome {
    /// True for a replacement or a deletion.
    pub wrote: bool,
    pub backup_path: Option<PathBuf>,
}

/// None means the settings directory could not be resolved.
pub fn load_default_keymap_file() -> Option<LoadedKeymapFile> {
    Some(load_keymap_file(&crate::settings::keymap_toml_path()?))
}

/// Read without creating settings or moving a damaged file aside.
pub fn load_keymap_file(path: &Path) -> LoadedKeymapFile {
    let mut loaded = LoadedKeymapFile {
        path: path.to_owned(),
        existed: false,
        syntax_corrupt: false,
        entries: BTreeMap::new(),
        issues: Vec::new(),
        raw_source: None,
    };
    match fs::read_to_string(path) {
        Ok(src) => {
            loaded.existed = true;
            loaded.parse(&src);
            loaded.raw_source = Some(src);
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            loaded.existed = true;
            loaded.issues.push(KeymapFileIssue {
                line: None,
                entry: None,
                kind: KeymapFileIssueKind::ReadError,
                detail: err.to_string(),
            });
        }
    }
    loaded
}

impl LoadedKeymapFile {
    fn parse(&mut self, src: &str) {
        // DocumentMut discards source spans. Keep the immutable parse until
        // diagnostics are complete and only convert to editable TOML on save.
        let newlines: Vec<_> = src.match_indices('\n').map(|(i, _)| i).collect();
        let line = |span: std::ops::Range<usize>| newlines.partition_point(|&i| i < span.start) + 1;
        let doc = match Document::parse(src) {
            Ok(doc) => doc,
            Err(err) => {
                self.syntax_corrupt = true;
                self.issues.push(KeymapFileIssue {
                    line: err.span().map(line),
                    entry: None,
                    kind: KeymapFileIssueKind::SyntaxError,
                    detail: err.to_string(),
                });
                return;
            }
        };
        let root = doc.as_table();
        if root.get("schema").and_then(Item::as_integer) != Some(1) {
            self.syntax_corrupt = true;
            self.issues.push(KeymapFileIssue {
                line: Some(root.key("schema").and_then(|k| k.span()).map_or(1, line)),
                entry: None,
                kind: KeymapFileIssueKind::UnsupportedSchema,
                detail: "expected schema = 1".into(),
            });
            return;
        }
        let Some(item) = root.get("bindings") else {
            return;
        };
        let Some(bindings) = item.as_table() else {
            self.issues.push(KeymapFileIssue {
                line: root
                    .key("bindings")
                    .and_then(|k| k.span())
                    .or_else(|| item.span())
                    .map(line),
                entry: None,
                kind: KeymapFileIssueKind::InvalidBindingsTable,
                detail: "expected a [bindings] table".into(),
            });
            return;
        };
        for (key, item) in bindings {
            let number = item
                .span()
                .or_else(|| bindings.key(key)?.span())
                .map_or(1, line);
            let keys = item.as_array().and_then(|array| {
                array
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            });
            if let Some(keys) = keys {
                self.entries
                    .insert(key.into(), RawBindingEntry { line: number, keys });
            } else {
                self.issues.push(KeymapFileIssue {
                    line: Some(number),
                    entry: Some(key.into()),
                    kind: KeymapFileIssueKind::InvalidBindingValue,
                    detail: "expected an array of shortcut strings".into(),
                });
            }
        }
    }
}

/// Save the complete desired diff. Omitted addresses are reset unless marked
/// for preservation by the caller or unreadable as an array of strings.
pub fn save_keymap_file(
    path: &Path,
    prev: &LoadedKeymapFile,
    desired: &BTreeMap<String, Vec<String>>,
    preserve_keys: &BTreeSet<String>,
) -> io::Result<SaveOutcome> {
    let exists = path.try_exists()?;
    if !exists && !prev.existed && desired.is_empty() {
        return Ok(SaveOutcome::default());
    }
    // Do not discard edits made since load, or overwrite an unreadable file.
    let current = if exists {
        Some(fs::read_to_string(path)?)
    } else {
        None
    };
    if current != prev.raw_source || (prev.existed && prev.raw_source.is_none()) {
        return Err(io::Error::other(
            "reload keymap before saving: source changed or unreadable",
        ));
    }
    let mut result = SaveOutcome::default();
    let mut doc = if prev.syntax_corrupt || !exists {
        if let Some(src) = &current {
            let mut name = path.as_os_str().to_owned();
            name.push(".bak");
            let backup = PathBuf::from(name);
            atomic_write(&backup, src.as_bytes())?;
            result.backup_path = Some(backup);
        }
        let mut doc = DocumentMut::new();
        doc["schema"] = value(1);
        doc
    } else {
        current
            .as_deref()
            .unwrap_or_default()
            .parse::<DocumentMut>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
    };
    if !doc.get("bindings").is_some_and(Item::is_table) {
        doc["bindings"] = Item::Table(Table::new());
    }
    let bindings = doc["bindings"]
        .as_table_mut()
        .expect("table installed above");
    bindings.retain(|key, _| {
        desired.contains_key(key) || preserve_keys.contains(key) || !prev.entries.contains_key(key)
    });
    for (key, keys) in desired {
        if prev
            .entries
            .get(key)
            .is_some_and(|entry| entry.keys == *keys)
        {
            continue;
        }
        let mut array: Array = keys.iter().map(String::as_str).collect();
        if let Some(old) = bindings.get(key).and_then(Item::as_value) {
            *array.decor_mut() = old.decor().clone();
        }
        bindings[key] = value(array);
    }
    if bindings.is_empty() {
        if exists {
            fs::remove_file(path)?;
            result.wrote = true;
        }
    } else {
        let output = doc.to_string();
        if current.as_ref() != Some(&output) {
            atomic_write(path, output.as_bytes())?;
            result.wrote = true;
        }
    }
    Ok(result)
}

/// Remove all understood overrides, retaining unknown or malformed entries.
pub fn reset_all_keymap_file(
    path: &Path,
    prev: &LoadedKeymapFile,
    preserve_keys: &BTreeSet<String>,
) -> io::Result<SaveOutcome> {
    save_keymap_file(path, prev, &BTreeMap::new(), preserve_keys)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests;
