//! No-follow metadata for a single name below a held directory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS");

use std::io;

use anyhow::{Context, Result};
use cap_std::fs::{FileType, Metadata};

use super::Pinned;

/// The kind observed at one name, without following a link or reading a body.
///
/// ```
/// # fn main() -> anyhow::Result<()> {
/// use vibe_safefs::{ChildKind, Project};
/// let root = tempfile::tempdir()?;
/// std::fs::create_dir(root.path().join("docs"))?;
/// let parent = Project::open(root.path())?.root_dir()?;
/// assert_eq!(parent.child_kind("docs")?, Some(ChildKind::Directory));
/// # Ok(()) }
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChildKind {
    Regular,
    Directory,
    /// A symbolic link or any Windows reparse point.
    Link,
    /// An entry such as a socket, FIFO or device.
    Special,
}

impl Pinned {
    /// Read a direct child's link text, even for an absolute or dangling target.
    /// No component of the target is opened.
    /// ```
    /// # fn main() -> anyhow::Result<()> {
    /// let temp = tempfile::tempdir()?;
    /// let parent = vibe_safefs::Project::open(temp.path())?.root_dir()?;
    /// assert!(parent.read_link_child("../escape").is_err());
    /// # Ok(()) }
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    pub fn read_link_child(&self, name: &str) -> Result<std::path::PathBuf> {
        crate::ensure_safe_component(name)?;
        self.dir
            .read_link_contents(name)
            .context("reading held child link text")
    }

    /// Inspect a direct child; only a missing name yields `None`. The name
    /// can change before a subsequent open, which must make its own checks.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS"
    )]
    pub fn child_kind(&self, name: &str) -> Result<Option<ChildKind>> {
        crate::ensure_safe_component(name)?;
        classify_metadata(self.dir.symlink_metadata(name))
            .with_context(|| format!("inspecting child `{}`", self.join(name).display()))
    }
}

fn classify_metadata(result: io::Result<Metadata>) -> io::Result<Option<ChildKind>> {
    let metadata = match result {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    #[cfg(windows)]
    let kind = windows_kind(
        metadata.file_type(),
        cap_std::fs::MetadataExt::file_attributes(&metadata),
    );
    #[cfg(not(windows))]
    let kind = file_kind(metadata.file_type());
    Ok(Some(kind))
}

#[cfg(windows)]
fn windows_kind(file_type: FileType, attributes: u32) -> ChildKind {
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        ChildKind::Link
    } else {
        file_kind(file_type)
    }
}

fn file_kind(file_type: FileType) -> ChildKind {
    if file_type.is_symlink() {
        ChildKind::Link
    } else if file_type.is_file() {
        ChildKind::Regular
    } else if file_type.is_dir() {
        ChildKind::Directory
    } else {
        ChildKind::Special
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    fn link_text_is_read_under_the_held_parent() -> Result<()> {
        let root = tempfile::tempdir()?;
        let parent = crate::Project::open(root.path())?.dir(&["links"], true)?;
        let target = root.path().join("absent");
        std::os::unix::fs::symlink(&target, parent.join("one"))?;
        std::fs::rename(parent.path(), root.path().join("moved"))?;
        std::fs::create_dir(parent.path())?;
        std::os::unix::fs::symlink("elsewhere", parent.join("one"))?;
        assert_eq!(parent.read_link_child("one")?, target);
        assert!(parent.read_link_child("../one").is_err());
        Ok(())
    }

    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS"
    )]
    fn pinned_child_kind_never_opens_bodies() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path();
        std::fs::write(path.join("plain.md"), b"payload")?;
        std::fs::create_dir(path.join("folder"))?;
        std::fs::write(path.join("folder/child.md"), b"ignored")?;
        let parent = crate::Project::open(path)?.root_dir()?;
        assert_eq!(parent.child_kind("plain.md")?, Some(ChildKind::Regular));
        assert_eq!(parent.child_kind("folder")?, Some(ChildKind::Directory));
        assert_eq!(parent.child_kind("absent")?, None);
        assert!(parent.child_kind("folder/child.md").is_err());

        #[cfg(unix)]
        {
            use std::os::unix::{fs::symlink, net::UnixListener};
            symlink("absent", path.join("dangling"))?;
            symlink("folder", path.join("linked-folder"))?;
            let _socket = UnixListener::bind(path.join("sock"))?;
            assert_eq!(parent.child_kind("dangling")?, Some(ChildKind::Link));
            assert_eq!(parent.child_kind("linked-folder")?, Some(ChildKind::Link));
            assert_eq!(parent.child_kind("sock")?, Some(ChildKind::Special));
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
            };
            let directory = parent.dir.symlink_metadata("folder")?.file_type();
            assert_eq!(
                windows_kind(
                    directory,
                    FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT
                ),
                ChildKind::Link
            );
        }
        let denied = io::ErrorKind::PermissionDenied;
        assert_eq!(
            classify_metadata(Err(denied.into())).unwrap_err().kind(),
            denied
        );
        Ok(())
    }
}
