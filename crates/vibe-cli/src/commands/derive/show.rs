specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use super::record::{DeriveRecord, DeriveRecords};
use crate::output;
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};
use vibe_workspace::vibedeps;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum LocalStatus {
    Unchanged,
    Modified,
    Deleted,
    Added,
}

impl LocalStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Modified => "modified",
            Self::Deleted => "deleted",
            Self::Added => "added",
        }
    }
}

#[derive(Serialize)]
pub(super) struct LocalFile {
    pub(super) path: String,
    pub(super) status: LocalStatus,
}

fn is_dir_without_following(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_dir()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err).with_context(|| format!("inspecting `{}`", path.display())),
    }
}

pub(super) fn walk(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    if !is_dir_without_following(dir)? {
        return Ok(files);
    }
    let mut pending = vec![dir.to_owned()];
    while let Some(parent) = pending.pop() {
        for entry in fs::read_dir(&parent)? {
            let path = entry?.path();
            let kind = fs::symlink_metadata(&path)?.file_type();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let rel = path.strip_prefix(dir)?;
                let parts = rel
                    .iter()
                    .map(|s| s.to_str().context("non-UTF-8 filename in derived copy"))
                    .collect::<Result<Vec<_>>>()?;
                files.insert(
                    parts.join("/"),
                    vibedeps::sha256_file(&path).map_err(anyhow::Error::msg)?,
                );
            }
        }
    }
    Ok(files)
}

pub(super) fn local_status(root: &Path, record: &DeriveRecord) -> Result<Vec<LocalFile>> {
    // A parent of the copy may itself have been replaced with a link.
    let mut dir = root.to_owned();
    let mut reachable = true;
    for component in record.to.split('/') {
        dir.push(component);
        if !is_dir_without_following(&dir)? {
            reachable = false;
            break;
        }
    }
    let mut local = if reachable {
        walk(&dir)?
    } else {
        BTreeMap::new()
    };
    let mut files: Vec<_> = record
        .files
        .iter()
        .map(|base| {
            let status = match local.remove(&base.path) {
                None => LocalStatus::Deleted,
                Some(hash) if hash == base.sha256 => LocalStatus::Unchanged,
                Some(_) => LocalStatus::Modified,
            };
            LocalFile {
                path: base.path.clone(),
                status,
            }
        })
        .collect();
    files.extend(local.into_keys().map(|path| LocalFile {
        path,
        status: LocalStatus::Added,
    }));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

pub(super) fn list(ctx: &output::Context, root: &Path) -> Result<()> {
    let records = DeriveRecords::read(root)?;
    let mut copies = Vec::new();
    for copy in &records.copies {
        let changed = local_status(root, copy)?
            .iter()
            .filter(|file| file.status != LocalStatus::Unchanged)
            .count();
        if ctx.is_json() {
            copies.push(json!({"name":copy.name,"package":copy.package,"version":copy.version,"path":copy.path,"to":copy.to,"changed":changed}));
        } else {
            ctx.summary(&format!(
                "{}  {}@{}:{} -> {}  ({changed} changed)",
                copy.name, copy.package, copy.version, copy.path, copy.to
            ));
        }
    }
    if ctx.is_json() {
        return ctx.emit_json(&json!({"ok":true,"command":"derive list","copies":copies}));
    }
    if records.copies.is_empty() {
        ctx.summary("no derived copies");
    }
    Ok(())
}

pub(super) fn show(ctx: &output::Context, root: &Path, name: &str) -> Result<()> {
    let records = DeriveRecords::read(root)?;
    let copy = records.find(name)?;
    let files = local_status(root, copy)?;
    if ctx.is_json() {
        return ctx.emit_json(&json!({"ok":true,"command":"derive show","name":copy.name,"package":copy.package,"version":copy.version,"path":copy.path,"to":copy.to,"files":files}));
    }
    ctx.summary(&format!(
        "{}: {}@{}:{} -> {}",
        copy.name, copy.package, copy.version, copy.path, copy.to
    ));
    for file in files {
        ctx.summary(&format!("{} {}", file.status.as_str(), file.path));
    }
    Ok(())
}
