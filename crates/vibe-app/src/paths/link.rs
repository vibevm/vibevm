//! The one directory link: a POSIX symlink, a Windows directory junction.
//!
//! A slot's link directory is a *link to a directory*, not a copy, so the
//! payload directory it names is reachable whole and a repoint is one
//! filesystem operation. Rust's standard library can make a POSIX symlink
//! and a Windows symlink, but a Windows symlink needs
//! `SeCreateSymbolicLinkPrivilege` — unavailable to an ordinary user on a
//! managed machine with Developer Mode off, which is exactly the host this
//! feature exists for. A *junction* needs no privilege, so Windows gets a
//! junction, written through `FSCTL_SET_REPARSE_POINT` because no standard
//! API creates one. A junction resolves on the local machine only, so its
//! target must be a local absolute path (`PROP-059#path-directories`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#path-directories");

use std::fs;
use std::path::{Path, PathBuf};

/// What is at a link path, as far as this module can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Present {
    /// Nothing is there.
    Absent,
    /// A link to a directory, and where it points.
    Link(PathBuf),
    /// A real file or directory: never vibe's to replace or delete.
    Other,
}

/// Classify the path: a POSIX symlink or a Windows junction reads back as
/// [`Present::Link`]; anything else that exists is [`Present::Other`].
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#path-directories")]
pub(crate) fn inspect(path: &Path) -> std::io::Result<Present> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Present::Absent),
        Err(error) => return Err(error),
    };
    if !metadata.file_type().is_symlink() {
        return Ok(Present::Other);
    }
    // A Windows junction is a reparse point `read_link` resolves, and its
    // target comes back in the `\??\C:\…` form.
    match fs::read_link(path) {
        Ok(target) => Ok(Present::Link(normalise(target))),
        // A reparse point of a kind this host cannot read is not ours.
        Err(_) => Ok(Present::Other),
    }
}

/// Drop the Windows `\\?\` and `\??\` prefixes a reparse point carries, so a
/// recorded target and a read-back target compare equal.
pub(crate) fn normalise(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    for prefix in [r"\\?\", r"\??\"] {
        if let Some(rest) = text.strip_prefix(prefix)
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest.to_string());
        }
    }
    path
}

/// Remove the link at `path`; a missing one is already removed. Only a link
/// is ever removed here — the caller classifies first.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#path-directories")]
pub(crate) fn remove(path: &Path) -> std::io::Result<()> {
    let result = if cfg!(windows) {
        // A junction is a directory entry; a POSIX symlink is a file entry.
        fs::remove_dir(path).or_else(|_| fs::remove_file(path))
    } else {
        fs::remove_file(path).or_else(|_| fs::remove_dir(path))
    };
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Point the link at `path` to the directory `target`, replacing a link
/// already there. POSIX creates a sibling and renames it over the old link,
/// so a reader never sees the name missing; Windows has no atomic rename
/// over a junction, so the old junction is removed and the new one created
/// under the home's mutation lock.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#path-directories")]
pub(crate) fn point(path: &Path, target: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        let sibling = path.with_file_name(match path.file_name() {
            Some(name) => format!(".{}.new", name.to_string_lossy()),
            None => ".link.new".to_owned(),
        });
        let _ = fs::remove_file(&sibling);
        std::os::unix::fs::symlink(target, &sibling)?;
        match fs::rename(&sibling, path) {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = fs::remove_file(&sibling);
                Err(error)
            }
        }
    }
    #[cfg(windows)]
    {
        remove(path)?;
        vibe_reflink::create_dir_junction(path, target).map_err(link_error_to_io)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = target;
        Err(std::io::Error::other(
            "this platform has no directory link vibe can create",
        ))
    }
}

#[cfg(windows)]
fn link_error_to_io(error: vibe_reflink::LinkError) -> std::io::Error {
    match error {
        vibe_reflink::LinkError::Io { source, .. } => source,
        vibe_reflink::LinkError::DestinationExists { path } => std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("junction destination `{}` already exists", path.display()),
        ),
        other => std::io::Error::new(std::io::ErrorKind::InvalidInput, other.to_string()),
    }
}

/// Whether `target` can be the target of a link on this host. A Windows
/// junction stores a local absolute path and does not follow a UNC share,
/// so a payload on a network path is refused with a clear message instead
/// of a broken link.
pub(crate) fn supported_target(target: &Path) -> Result<(), String> {
    if !target.is_absolute() {
        return Err(format!(
            "`{}` is not an absolute path, so no link can point at it",
            target.display()
        ));
    }
    if cfg!(windows) {
        let text = target.to_string_lossy();
        let unc = text.starts_with(r"\\") || text.starts_with("//");
        if unc {
            return Err(format!(
                "`{}` is on a network path; a Windows directory junction can only point at a \
                 local absolute path, so this payload cannot be exposed on PATH as a directory. \
                 Move the library to a local disk (`vibe storage move`), or install an option \
                 that declares public commands instead",
                target.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-059#path-directories")]
    fn a_link_points_repoints_and_is_removed_without_touching_a_real_directory() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(first.join("tool"), b"first").unwrap();
        fs::write(second.join("tool"), b"second").unwrap();
        let link = dir.path().join("links/0");

        assert_eq!(inspect(&link).unwrap(), Present::Absent);
        point(&link, &first).unwrap();
        assert_eq!(inspect(&link).unwrap(), Present::Link(first.clone()));
        assert_eq!(fs::read(link.join("tool")).unwrap(), b"first");

        // A repoint replaces the link in place and the name never vanishes.
        point(&link, &second).unwrap();
        assert_eq!(inspect(&link).unwrap(), Present::Link(second.clone()));
        assert_eq!(fs::read(link.join("tool")).unwrap(), b"second");

        remove(&link).unwrap();
        assert_eq!(inspect(&link).unwrap(), Present::Absent);
        remove(&link).unwrap();
        // The targets are untouched by any of it.
        assert!(first.join("tool").is_file() && second.join("tool").is_file());

        // A real directory at the link path is not a link, so a caller that
        // asks is told so and never replaces it.
        fs::create_dir_all(&link).unwrap();
        assert_eq!(inspect(&link).unwrap(), Present::Other);
    }

    #[test]
    fn a_relative_target_is_refused_everywhere() {
        assert!(supported_target(Path::new("relative/bin")).is_err());
        let absolute = if cfg!(windows) {
            PathBuf::from(r"C:\apps\node\bin")
        } else {
            PathBuf::from("/apps/node/bin")
        };
        assert!(supported_target(&absolute).is_ok());
    }

    #[test]
    #[cfg(windows)]
    fn a_network_target_is_refused_with_a_message_naming_the_remedy() {
        let error = supported_target(Path::new(r"\\server\share\node\bin")).unwrap_err();
        assert!(error.contains("network path"), "{error}");
        assert!(error.contains("vibe storage move"), "{error}");
    }
}
