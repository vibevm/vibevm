//! No-follow validation before retiring recorded paths.
use super::*;
pub(super) fn inspect_stale_paths(slot: &Path, stale: &[PathBuf]) -> Result<(), WorkspaceError> {
    for relative in stale {
        inspect_stale_parents(slot, relative)?;
        let path = slot.join(relative);
        match fs::symlink_metadata(&path) {
            Ok(metadata)
                if vibe_reflink::is_symlink_or_junction(&metadata)
                    && fs::read_link(&path).is_ok() => {}
            Ok(metadata) if vibe_reflink::is_symlink_or_junction(&metadata) => {
                return Err(materialisation_error(&path, "unknown stale reparse point"));
            }
            Ok(metadata) if metadata.is_dir() => {
                return Err(materialisation_error(
                    &path,
                    "recorded stale payload became a directory; refusing to remove unrecorded contents",
                ));
            }
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(materialisation_error(
                    &path,
                    "recorded stale payload is neither a regular file nor a symbolic link",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_err(&path, error)),
        }
    }
    Ok(())
}

fn inspect_stale_parents(slot: &Path, relative: &Path) -> Result<(), WorkspaceError> {
    let mut parents = relative
        .ancestors()
        .skip(1)
        .filter(|path| !path.as_os_str().is_empty())
        .collect::<Vec<_>>();
    parents.reverse();
    for parent in parents {
        let path = slot.join(parent);
        match fs::symlink_metadata(&path) {
            Ok(metadata)
                if !vibe_reflink::is_symlink_or_junction(&metadata) && metadata.is_dir() => {}
            Ok(metadata) if vibe_reflink::is_symlink_or_junction(&metadata) => {
                return Err(materialisation_error(
                    &path,
                    "recorded payload parent became a symbolic link; refusing to escape the slot",
                ));
            }
            Ok(_) => {
                return Err(materialisation_error(
                    &path,
                    "recorded payload parent is not a directory",
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_err(&path, error)),
        }
    }
    Ok(())
}
