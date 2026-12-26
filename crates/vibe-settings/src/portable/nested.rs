#![deny(unsafe_code)]
//! Apply table fragments as leaf edits, not table replacements.
use super::{Revision, patch, valid};
use std::{io, path::Path};
use toml_edit::{DocumentMut, Item, TableLike};
fn invalid(_: impl std::fmt::Display) -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn apply(target: &mut dyn TableLike, changes: &toml::Table) -> io::Result<()> {
    for (k, v) in changes {
        if let Some(sub) = v.as_table() {
            if !target.contains_key(k) {
                target.insert(k, Item::Table(toml_edit::Table::new()));
            }
            let next = target
                .get_mut(k)
                .and_then(Item::as_table_like_mut)
                .ok_or(io::ErrorKind::InvalidData)?;
            apply(next, sub)?;
        } else {
            let source = toml::to_string(&toml::Table::from_iter([("x".into(), v.clone())]))
                .map_err(invalid)?;
            let mut item = source
                .parse::<DocumentMut>()
                .map_err(invalid)?
                .remove("x")
                .ok_or(io::ErrorKind::InvalidData)?;
            if let Some(old) = target.get_mut(k) {
                if let (Some(a), Some(b)) = (old.as_value(), item.as_value_mut()) {
                    *b.decor_mut() = a.decor().clone()
                }
                *old = item;
            } else {
                target.insert(k, item);
            }
        }
    }
    Ok(())
}
pub(super) fn write(path: &Path, base: &Revision, changes: &toml::Table) -> io::Result<Revision> {
    if !changes.values().any(toml::Value::is_table) {
        return patch::patch(path, base, "agents", changes);
    }
    if changes.iter().any(|(k, v)| !valid(k, v)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let raw = base.0.as_deref().unwrap_or_default();
    let mut doc = raw
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(invalid)?;
    let agents = doc
        .entry("agents")
        .or_insert(Item::Table(toml_edit::Table::new()))
        .as_table_like_mut()
        .ok_or(io::ErrorKind::InvalidData)?;
    apply(agents, changes)?;
    let mut text = doc.to_string();
    if raw.starts_with('\u{feff}') {
        text.insert(0, '\u{feff}')
    }
    if !raw.is_empty() && !raw.ends_with('\n') && text.ends_with('\n') {
        text.pop();
    }
    if raw.contains("\r\n") {
        text = text.replace("\r\n", "\n").replace('\n', "\r\n")
    }
    toml::from_str::<toml::Table>(&text).map_err(invalid)?;
    patch::install(path, base, text)
}
