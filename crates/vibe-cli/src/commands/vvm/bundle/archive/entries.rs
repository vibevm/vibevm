use super::*;

pub(super) fn extract_hashed_entry(
    archive: &mut ZipArchive<fs::File>,
    component: &DistributionComponent,
    destination: &Path,
) -> Result<()> {
    if component.size > DISTRIBUTION_COMPONENT_MAX_BYTES {
        bail!("component exceeds distribution policy");
    }
    extract_hashed_named_entry(
        archive,
        &component.path,
        component.size,
        &component.digest,
        destination,
    )
}

pub(super) fn extract_hashed_named_entry(
    archive: &mut ZipArchive<fs::File>,
    name: &str,
    expected_size: u64,
    expected_digest: &str,
    destination: &Path,
) -> Result<()> {
    if name == DISTRIBUTION_SOURCE_ARCHIVE_FILENAME
        && expected_size > DISTRIBUTION_SOURCE_ARCHIVE_MAX_BYTES
    {
        bail!("source archive exceeds distribution policy");
    }
    let mut entry = archive.by_name(name)?;
    if entry.size() != expected_size {
        bail!(
            "ZIP entry `{name}` size {} does not match manifest {expected_size}",
            entry.size()
        );
    }
    let mut destination_file = fs::File::create(destination)?;
    let (actual_size, actual_digest) =
        copy_and_hash_bounded(&mut entry, &mut destination_file, expected_size)?;
    require_digest(
        &format!("ZIP entry `{name}`"),
        actual_size,
        &actual_digest,
        expected_size,
        expected_digest,
    )
}

pub(super) fn read_bounded_entry(
    archive: &mut ZipArchive<fs::File>,
    name: &str,
    maximum: u64,
) -> Result<Vec<u8>> {
    let mut entry = archive.by_name(name)?;
    if entry.size() > maximum {
        bail!("ZIP entry `{name}` exceeds the {maximum}-byte limit");
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    copy_bounded(&mut entry, &mut bytes, maximum)?;
    Ok(bytes)
}

pub(super) fn copy_bounded_entry(
    archive: &mut ZipArchive<fs::File>,
    name: &str,
    maximum: u64,
    staging: &Path,
) -> Result<()> {
    let mut entry = archive.by_name(name)?;
    if entry.size() > maximum {
        bail!("ZIP entry `{name}` exceeds the {maximum}-byte limit");
    }
    let mut destination = fs::File::create(staging.join(name))?;
    copy_bounded(&mut entry, &mut destination, maximum)?;
    Ok(())
}

pub(super) fn safe_root_file(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != ".."
}

pub(super) fn require_digest(
    what: &str,
    actual_size: u64,
    actual_digest: &str,
    expected_size: u64,
    expected_digest: &str,
) -> Result<()> {
    if actual_size != expected_size || actual_digest != expected_digest {
        bail!(
            "{what} integrity mismatch: expected {expected_size} bytes/{expected_digest}, got {actual_size} bytes/{actual_digest}"
        );
    }
    Ok(())
}

pub(super) fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
