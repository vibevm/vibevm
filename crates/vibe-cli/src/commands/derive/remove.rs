specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use super::{
    record::DeriveRecords,
    show::{LocalStatus, local_status},
};
use crate::output;
use anyhow::{Result, bail};
use std::{fs, path::Path};

fn prune_empty_dirs(dir: &Path) {
    if !fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir()) {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                prune_empty_dirs(&entry.path());
            }
        }
        // A retained file or link makes this fail, leaving its directory intact.
        let _ = fs::remove_dir(dir);
    }
}

pub(super) fn run_remove(
    ctx: &output::Context,
    root: &Path,
    name: &str,
    force: bool,
) -> Result<()> {
    let mut records = DeriveRecords::read(root)?;
    let record = records.find(name)?;
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    for file in local_status(root, record)? {
        match file.status {
            LocalStatus::Unchanged => removed.push(file.path),
            LocalStatus::Modified | LocalStatus::Added => kept.push(file.path),
            LocalStatus::Deleted => {}
        }
    }
    if !force && !kept.is_empty() {
        bail!(
            "derived copy `{name}` has edited files ({}); nothing was removed. Rerun with --force to drop the record and keep those files",
            kept.join(", ")
        );
    }
    let project = vibe_safefs::Project::open(root)?;
    for path in &removed {
        project.remove_file(&format!("{}/{path}", record.to))?;
    }
    // Do not prune through a link if a parent of the copy was replaced.
    let mut dir = root.to_owned();
    if record.to.split('/').all(|part| {
        dir.push(part);
        fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir())
    }) {
        prune_empty_dirs(&dir);
    }
    records.copies.retain(|copy| copy.name != name);
    records.write(root)?;
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({"ok":true, "command":"derive remove", "name":name, "removed":removed, "kept":kept}));
    }
    ctx.summary(&format!(
        "removed {name}: {} files deleted, {} kept",
        removed.len(),
        kept.len()
    ));
    Ok(())
}
