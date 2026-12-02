specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use vibe_core::manifest::Lockfile;
use vibe_workspace::vibedeps::{self, SlotRecord};

pub(super) struct Installed {
    pub(super) version: semver::Version,
    pub(super) slot: PathBuf,
    pub(super) record: SlotRecord,
}
pub(super) struct Member {
    pub(super) slot_path: String,
    pub(super) rel: String,
    pub(super) sha256: String,
}

pub(super) fn installed(root: &Path, package: &str) -> Result<Installed> {
    let lock = Lockfile::read(root.join(Lockfile::FILENAME))?;
    let Some(row) = lock
        .packages
        .iter()
        .find(|row| format!("{}/{}", row.group, row.name) == package)
    else {
        bail!("`{package}` is not installed in this project; run `vibe install {package}` first");
    };
    if row.materialization.is_in_place() {
        bail!("`{package}` is installed in place; `vibe derive` copies only from versioned slots");
    }
    let slot = vibedeps::slot_abs_path(root, &row.group, row.name.as_str(), &row.version);
    let record = vibedeps::read_slot_record(&slot).map_err(anyhow::Error::msg)?;
    vibedeps::verify_recorded_files(&slot, &record).map_err(|e| {
        anyhow::anyhow!(
            "installed slot of `{package}` does not match its record: {e}; run `vibe reinstall`"
        )
    })?;
    Ok(Installed {
        version: row.version.clone(),
        slot,
        record,
    })
}

pub(super) fn members(record: &SlotRecord, path: &str) -> Vec<Member> {
    let prefix = format!("{path}/");
    let mut files: Vec<_> = record
        .files
        .iter()
        .filter_map(|file| {
            let rel = if file.path == path {
                path.rsplit('/').next()?
            } else {
                file.path.strip_prefix(&prefix)?
            };
            Some(Member {
                slot_path: file.path.clone(),
                rel: rel.into(),
                sha256: file.sha256.clone(),
            })
        })
        .collect();
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    files
}

pub(super) fn read_member(slot: &Path, member: &Member) -> Result<Vec<u8>> {
    let bytes = std::fs::read(slot.join(&member.slot_path))?;
    if vibedeps::sha256_bytes(&bytes) != member.sha256 {
        bail!(
            "installed file `{}` changed since install; run `vibe reinstall`",
            member.slot_path
        );
    }
    Ok(bytes)
}
