//! Projected files whose bytes start with `#!` are published owner-executable (0755) on Unix; elsewhere the platform default applies.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-018#vibe-skill");

use std::path::Path;
use vibe_safefs::{Pinned, Project};

#[cfg(unix)]
pub(crate) fn projected_mode(bytes: &[u8]) -> Option<u32> {
    bytes.starts_with(b"#!").then_some(0o755)
}

#[cfg(not(unix))]
pub(crate) fn projected_mode(bytes: &[u8]) -> Option<u32> {
    let _ = bytes;
    None
}

#[cfg(unix)]
pub(crate) fn mark_executable(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = projected_mode(bytes) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn mark_executable(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let _ = (path, bytes);
    Ok(())
}

#[cfg(unix)]
pub(crate) fn needs_execute_heal(
    project: &Project,
    directory: &Pinned,
    relative: &str,
    bytes: &[u8],
) -> anyhow::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    if projected_mode(bytes).is_none() {
        return Ok(false);
    }
    Ok(project
        .read_source_observation_in(directory, relative)?
        .is_some_and(|observed| observed.permissions().mode() & 0o100 == 0))
}

#[cfg(not(unix))]
pub(crate) fn needs_execute_heal(
    project: &Project,
    directory: &Pinned,
    relative: &str,
    bytes: &[u8],
) -> anyhow::Result<bool> {
    let _ = (project, directory, relative, bytes);
    Ok(false)
}

#[cfg(all(test, unix))]
#[path = "exec_mode_tests.rs"]
mod tests;
