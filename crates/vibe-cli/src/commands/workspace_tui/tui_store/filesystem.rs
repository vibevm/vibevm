use std::{
    fs, io,
    path::{Component, Path},
};

use vibe_safefs::Project;

use super::MAX_BYTES;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Preserve OS error kinds through safefs' contextual anyhow error chains.
fn io_error(error: anyhow::Error) -> io::Error {
    let kind = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<io::Error>().map(io::Error::kind))
        .unwrap_or(io::ErrorKind::InvalidData);
    io::Error::new(kind, error)
}

pub(super) fn validate_path(path: &Path) -> io::Result<()> {
    use std::path::Prefix;
    let raw = path.as_os_str().to_string_lossy();
    let verbatim_drive = raw.strip_prefix(r"\\?\").is_some_and(
        |rest| matches!(rest.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic()),
    );
    if !path.is_absolute()
        || raw.starts_with("//")
        || (raw.starts_with(r"\\") && !verbatim_drive)
        || path.components().any(|c| match c {
            Component::Prefix(p) => !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)),
            Component::ParentDir | Component::CurDir => true,
            _ => false,
        })
        || raw.contains('\0')
    {
        return Err(invalid(
            "TUI store requires an absolute, traversal-free path",
        ));
    }
    // Components normalizes embedded '.' away, so check the spelling as well.
    if raw.split(['/', '\\']).any(|s| s == "." || s == "..") {
        return Err(invalid("TUI store path contains traversal components"));
    }
    Ok(())
}

pub(super) fn validate_ancestors(path: &Path) -> io::Result<()> {
    validate_path(path)?;
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) if unsafe_metadata(&metadata) || !metadata.is_dir() => {
                return Err(invalid("TUI store ancestor is not a plain directory"));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn unsafe_metadata(metadata: &fs::Metadata) -> bool {
    vibe_reflink::is_symlink_or_junction(metadata)
}

/// Pin the filesystem anchor, not a possibly absent settings directory. All
/// descendants are subsequently walked no-follow by safefs; only writes pass
/// `create = true`. Callers have already enforced the layout's containment.
fn anchored(path: &Path) -> io::Result<(Project, Vec<&str>)> {
    validate_path(path)?;
    let anchor = path
        .ancestors()
        .last()
        .ok_or_else(|| invalid("missing path anchor"))?;
    let project = Project::open(anchor).map_err(io_error)?;
    let parts = path
        .components()
        .filter_map(|component| {
            if let Component::Normal(value) = component {
                Some(value)
            } else {
                None
            }
        })
        .map(|value| {
            value
                .to_str()
                .ok_or_else(|| invalid("non-UTF-8 TUI store component"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    for part in &parts {
        vibe_safefs::ensure_safe_component(part).map_err(io_error)?;
    }
    Ok((project, parts))
}

pub(super) fn read(path: &Path) -> io::Result<Vec<u8>> {
    read_bounded(path, MAX_BYTES)
}
pub(in crate::commands::workspace_tui) fn read_bounded(
    path: &Path,
    cap: usize,
) -> io::Result<Vec<u8>> {
    let (project, parts) = anchored(path)?;
    // Safefs performs nonblocking, regular-single-link admission, enforces the
    // allocation cap, and verifies that the final name still identifies the file.
    project
        .read_file_bounded(&parts.join("/"), cap)
        .map_err(io_error)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "TUI state is absent"))
}

pub(super) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (project, parts) = anchored(path)?;
    let (name, parents) = parts
        .split_last()
        .ok_or_else(|| invalid("missing state filename"))?;
    let directory = project.dir(parents, true).map_err(io_error)?;
    // The pinned capability prevents ancestor-swap redirection. Safefs rejects
    // unsafe final occupants, syncs its owned sibling stage, then renames and
    // reports directory durability. A restrictive file mode is explicit here.
    // Non-secret TUI preferences use restrictive 0600 on Unix and ordinary
    // inherited permissions on Windows; exact Unix mode requests remain strict in safefs.
    let mode = if cfg!(unix) { Some(0o600) } else { None };
    project
        .write_atomic_durable_in_with_mode(&directory, name, bytes, mode)
        .map(|_| ())
        .map_err(|error| io_error(error.into_report()))
}
