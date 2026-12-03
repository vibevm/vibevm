//! Acquisition for callers that cannot accept a partially scanned host map.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR");

use reads::{Kind, ReadFailure, ReadWitness};
use specmap_core::{config::Config, generated::specmap::Specmap, observed as reads};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Build the current map once and retain the evidence from the reads that produced it.
/// A scan error discards the entire map, even if other files contributed rows.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub fn observed_host_map(root: &Path) -> Result<(Specmap, ReadWitness), ReadFailure> {
    reads::observe(root, || {
        // Missing optional roots are normal; a missing or inaccessible project isn't.
        fs::read_dir(root)?;
        let cfg = Config::load(root)?.unwrap_or_default();
        let map = super::host_map(root, &cfg);
        for w in &map.warnings {
            if matches!(
                w.code.as_str(),
                "doc-pages-unreadable"
                    | "unreadable-file"
                    | "unreadable-schema-vocabulary"
                    | "reference-authority"
                    | "unparseable-source"
                    | "invalid-schema-json"
                    | "xml-dialect"
            ) {
                reads::failure(&root.join(&w.file), io::ErrorKind::InvalidData, &w.message);
            }
        }
        Ok(map)
    })
}

/// A missing optional input is a witnessed decision, not a read error. A broken
/// link, in contrast, is present; its subsequent read must report the failure.
pub(super) fn present(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            reads::member(path, m.file_type().into());
            if m.is_symlink() {
                reads::incomplete();
            }
            true
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            reads::member(path, Kind::Absent);
            false
        }
        Err(e) => {
            reads::failure(path, e.kind(), e);
            false
        }
    }
}

/// Record each entry as it is enumerated. Once a directory has been admitted,
/// even NotFound is a walk failure rather than evidence of an empty directory.
pub(super) fn directories(path: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) => {
            reads::failure(path, e.kind(), e);
            return dirs;
        }
    };
    reads::directory(path);
    for result in entries {
        let entry = match result {
            Ok(entry) => entry,
            Err(e) => {
                reads::failure(path, e.kind(), e);
                continue;
            }
        };
        let child = entry.path();
        match entry.file_type() {
            Ok(t) => {
                reads::member(&child, t.into());
                // Preserve the host walk's symlink following, but a link's
                // target is not an ordinary entry in the captured tree.
                let is_dir = if t.is_symlink() {
                    reads::incomplete();
                    match fs::metadata(&child) {
                        Ok(m) => m.is_dir(),
                        Err(e) => {
                            reads::failure(&child, e.kind(), e);
                            false
                        }
                    }
                } else {
                    t.is_dir()
                };
                if is_dir {
                    dirs.push(child);
                }
            }
            Err(e) => reads::failure(&child, e.kind(), e),
        }
    }
    dirs.sort();
    dirs
}
