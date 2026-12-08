//! Publish only the source-admitted, representation-specific image of a fresh slot.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");
use super::{
    MaterialiseReport, SLOT_RECORD_FILENAME, SlotRecord, cas, io_err,
    slot_diff::{PreparedSlotFile, reconcile_declared_slot, reconcile_slot},
};
use crate::WorkspaceError;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_core::Group;
use vibe_reflink::{CapabilityCache, LinkMode, is_symlink_or_junction};

pub(super) struct Target<'a> {
    pub slot: &'a Path,
    pub store: Option<(&'a Path, LinkMode)>,
    pub group: &'a Group,
    pub name: &'a str,
    pub version: &'a semver::Version,
}

impl Target<'_> {
    pub(super) fn publish(
        &self,
        declared: bool,
        files: &[PreparedSlotFile],
        record: &SlotRecord,
    ) -> Result<MaterialiseReport, WorkspaceError> {
        let reconcile = if declared {
            reconcile_declared_slot
        } else {
            reconcile_slot
        };
        let Some((store, mode)) = self.store else {
            return reconcile(self.slot, files, record);
        };
        let key = cas::cas_key(
            record.source_hash.as_str(),
            record.spec_format.as_str(),
            record.converter_recipe.as_deref().unwrap_or(""),
            record
                .overlay_hash
                .as_ref()
                .map_or("", |hash| hash.as_str()),
        );
        let entry = cas::ensure_cas_entry(
            store,
            &format!("{}.{}", self.group, self.name),
            &self.version.to_string(),
            &key,
            |stage| {
                reconcile(stage, files, record)?;
                validate(stage, record)
            },
        )?;
        validate(&entry.path, record)?;
        cas::materialize_slot_from_cas(&entry.path, self.slot, mode, &mut CapabilityCache::new())?;
        let paths: Vec<_> = record
            .files
            .iter()
            .map(|f| PathBuf::from(&f.path))
            .collect();
        Ok(MaterialiseReport::new(
            paths.clone(),
            paths,
            Vec::new(),
            false,
            None,
            record,
        ))
    }
}

fn validate(entry: &Path, expected: &SlotRecord) -> Result<(), WorkspaceError> {
    let bad = |reason| WorkspaceError::SpecMaterialization {
        path: entry.into(),
        reason,
    };
    // Reject links (including directory ancestors), special objects, and extra paths
    // before hashing or copying any bytes. Slot verification alone ignores extras.
    let mut files: BTreeSet<_> = expected
        .files
        .iter()
        .map(|f| PathBuf::from(&f.path))
        .collect();
    files.insert(SLOT_RECORD_FILENAME.into());
    let dirs: BTreeSet<_> = files
        .iter()
        .flat_map(|f| f.ancestors().skip(1).map(Path::to_owned))
        .collect();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        let path = entry.join(&dir);
        for child in fs::read_dir(&path).map_err(|e| io_err(&path, e))? {
            let child = child.map_err(|e| io_err(&path, e))?;
            let rel = dir.join(child.file_name());
            let p = child.path();
            let m = fs::symlink_metadata(&p).map_err(|e| io_err(&p, e))?;
            if is_symlink_or_junction(&m) || child.file_name().eq_ignore_ascii_case(".git") {
                return Err(bad(format!("refused CAS entry {}", rel.display())));
            }
            if m.is_dir() && dirs.contains(&rel) {
                pending.push(rel)
            } else if !m.is_file() || !files.remove(&rel) {
                return Err(bad(format!("unexpected CAS entry {}", rel.display())));
            }
        }
    }
    if !files.is_empty() || super::read_slot_record(entry).map_err(bad)? != *expected {
        return Err(bad(
            "CAS footprint or record differs from admitted source".into()
        ));
    }
    super::verify_recorded_files(entry, expected).map_err(bad)
}
