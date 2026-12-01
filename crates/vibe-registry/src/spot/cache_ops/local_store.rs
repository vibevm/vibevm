//! Read-only canonical recovery from the extracted Vibe package store.
use super::*;
use anyhow::{Context, ensure};
use vibe_safefs::{Pinned, Project};

pub(super) fn recover(settings: &Path, entry: &MirrorEntry) -> Result<Option<Vec<u8>>, CacheError> {
    component(&entry.group)?;
    component(&entry.name)?;
    ensure!(
        semver::Version::parse(&entry.version).is_ok(),
        "invalid store version"
    );
    let source = project(settings)?;
    let parts = [
        "cache",
        &entry.group,
        &entry.name,
        &format!("v{}", entry.version),
    ];
    let Some(dir) = source.dir_if_present(&parts)? else {
        return Ok(None);
    };
    let stage = tempfile::tempdir()?;
    let target = Project::open(stage.path())?;
    let mut count = 0;
    let mut total = 0;
    copy(
        &source,
        &dir,
        &target,
        &target.root_dir()?,
        0,
        &mut count,
        &mut total,
    )?;
    let (bytes, digest) = crate::spot::wire::pack_package_dir(stage.path())?;
    ensure!(
        digest == entry.content_sha256,
        "local store canonical digest mismatch"
    );
    crate::spot::wire::extract_verified_package(
        &bytes,
        Some(&entry.group),
        Some(&entry.name),
        Some(&entry.version),
        Some(&entry.content_sha256),
    )?;
    Ok(Some(bytes))
}
fn copy(
    source: &Project,
    from: &Pinned,
    target: &Project,
    to: &Pinned,
    depth: usize,
    count: &mut usize,
    total: &mut u64,
) -> Result<(), CacheError> {
    ensure!(depth <= 16, "store nesting exceeds bound");
    for name in source.child_names_bounded(from, MAX_FILES)? {
        *count += 1;
        ensure!(*count <= MAX_FILES, "store file count exceeds bound");
        if let Ok(child) = from.open_child(&name) {
            let dest = to.ensure_child(&name)?;
            copy(source, &child, target, &dest, depth + 1, count, total)?;
        } else {
            let snapshot = source
                .read_file_snapshot_bounded_in(from, &name, MAX_ARCHIVE)?
                .context("store file disappeared")?;
            *total = total
                .checked_add(snapshot.size)
                .context("store size overflow")?;
            ensure!(*total <= MAX_ARCHIVE as u64, "store exceeds archive bound");
            target.write_atomic_in_with_mode(
                to,
                &name,
                &snapshot.bytes,
                snapshot
                    .unix_mode
                    .map(|m| if m & 0o111 != 0 { 0o755 } else { 0o644 }),
            )?;
        }
    }
    Ok(())
}
