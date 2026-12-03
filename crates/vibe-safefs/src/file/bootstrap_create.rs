specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND");

use std::fmt;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use super::{file_identity, regular_read_options};
use crate::{FileIdentity, Pinned, ensure_safe_component};

/// The still-open file returned by exclusive creation, ready to journal before writing.
/// Its identity describes the handle, not a promise about what its name resolves to later.
///
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let temp = tempfile::tempdir()?;
/// let out = vibe_safefs::Project::open(temp.path())?.dir(&["out"], true)?;
/// let mut created = out.bootstrap_create_file("copy.md")?;
/// let original = created.identity();
/// created.write_bytes(b"first")?;
/// assert_eq!(original, created.identity());
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct BootstrapCreatedFile {
    handle: File,
    identity: FileIdentity,
    #[cfg(test)]
    fail_write_after: Option<usize>,
}

/// Whether exclusive creation refused the name, failed before creation, or created a
/// file whose identity could not be obtained. Only the last case owns a file.
///
/// ```
/// # fn main() -> anyhow::Result<()> {
/// use vibe_safefs::{BootstrapCreateError, Project};
/// let temp = tempfile::tempdir()?;
/// let parent = Project::open(temp.path())?.root_dir()?;
/// let _first = parent.bootstrap_create_file("copy.md")?;
/// assert!(matches!(parent.bootstrap_create_file("copy.md"),
///                  Err(BootstrapCreateError::Occupied)));
/// # Ok(()) }
/// ```
#[derive(Debug)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
)]
pub enum BootstrapCreateError {
    /// A peer or a pre-existing entry owns the name.
    Occupied,
    /// Validation or the exclusive open failed without creating an entry.
    Io(io::Error),
    /// Creation succeeded but identity acquisition failed.
    CreatedButUnsealed {
        /// The original creation handle, still owned by the caller.
        handle: File,
        /// Failure observing the identity of that handle.
        source: io::Error,
    },
}

impl fmt::Display for BootstrapCreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Occupied => write!(
                f,
                "bootstrap target exists; choose an unused target (spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND)"
            ),
            Self::Io(source) => write!(
                f,
                "bootstrap file was not created: {source}; check the target name and parent permissions (spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND)"
            ),
            Self::CreatedButUnsealed { source, .. } => write!(
                f,
                "bootstrap file was created but its identity is unavailable: {source}; retain the handle for cleanup or report the residue (spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND)"
            ),
        }
    }
}

impl std::error::Error for BootstrapCreateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Occupied => None,
            Self::Io(source) | Self::CreatedButUnsealed { source, .. } => Some(source),
        }
    }
}

#[cfg(feature = "inject-failures")]
thread_local! { static FAIL_ID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

impl BootstrapCreateError {
    /// Dispose the original handle of an unsealed creation; all other errors refuse.
    #[cfg(windows)]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn dispose_unsealed(self) -> io::Result<()> {
        let Self::CreatedButUnsealed { handle, .. } = self else {
            return Err(io::Error::other(self));
        };
        crate::transaction::dispose_bootstrap_handle(handle)
    }
}

impl Pinned {
    /// Fail identity acquisition for the next bootstrap creation on this test thread.
    #[cfg(feature = "inject-failures")]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn bootstrap_fail_next_identity() {
        FAIL_ID.set(true);
    }
    /// Claim one portable component exclusively. The empty file is immediately visible;
    /// no staging name or replacement rename is involved.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn bootstrap_create_file(
        &self,
        name: &str,
    ) -> Result<BootstrapCreatedFile, BootstrapCreateError> {
        self.bootstrap_create_with_identity(name, |file, path| {
            #[cfg(feature = "inject-failures")]
            anyhow::ensure!(!FAIL_ID.replace(false), "injected identity failure");
            file_identity(file, path)
        })
    }

    fn bootstrap_create_with_identity(
        &self,
        name: &str,
        identify: impl FnOnce(&File, &Path) -> anyhow::Result<FileIdentity>,
    ) -> Result<BootstrapCreatedFile, BootstrapCreateError> {
        ensure_safe_component(name).map_err(|e| {
            BootstrapCreateError::Io(io::Error::new(io::ErrorKind::InvalidInput, e))
        })?;
        let mut options = regular_read_options();
        options.create_new(true).read(true).write(true);
        #[cfg(windows)]
        {
            use cap_std::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{
                DELETE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
                FILE_SHARE_READ,
            };
            options
                .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .share_mode(FILE_SHARE_READ);
        }
        let handle = self
            .dir
            .open_with(name, &options)
            .map_err(|err| {
                // Some occupants produce access or sharing errors instead of AlreadyExists.
                // This no-follow observation only classifies an unsuccessful open.
                if err.kind() == io::ErrorKind::AlreadyExists
                    || self.dir.symlink_metadata(name).is_ok()
                {
                    BootstrapCreateError::Occupied
                } else {
                    BootstrapCreateError::Io(err)
                }
            })?
            .into_std();
        match identify(&handle, &self.join(name)) {
            Ok(identity) => Ok(BootstrapCreatedFile {
                handle,
                identity,
                #[cfg(test)]
                fail_write_after: None,
            }),
            Err(cause) => Err(BootstrapCreateError::CreatedButUnsealed {
                handle,
                source: io::Error::other(cause),
            }),
        }
    }
}

impl BootstrapCreatedFile {
    /// Compare a no-follow child with the held bootstrap creation handle.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn matches_child(&self, parent: &Pinned, name: &str) -> anyhow::Result<bool> {
        ensure_safe_component(name)?;
        let named = parent
            .dir
            .open_with(name, regular_read_options().read(true))?;
        Ok(self.identity == file_identity(&named.into_std(), &parent.join(name))?)
    }

    /// Mark this bootstrap file for deletion through its original creation handle.
    #[cfg(windows)]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn dispose(self) -> io::Result<()> {
        crate::transaction::dispose_bootstrap_handle(self.handle)
    }
    /// Identity captured from the exclusive creation handle before any writes.
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn identity(&self) -> FileIdentity {
        self.identity
    }

    /// Write at the current position, flush and sync the file. On error the caller
    /// still owns the original handle and must account for any partial contents.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
    )]
    pub fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        #[cfg(test)]
        if let Some(prefix) = self.fail_write_after.take() {
            self.handle.write_all(&bytes[..bytes.len().min(prefix)])?;
            return Err(io::Error::other("injected write failure"));
        }
        self.handle.write_all(bytes)?;
        self.handle.flush()?;
        self.handle.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;
    use std::fs;

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND")]
    fn bootstrap_exclusive_file_owns_only_its_created_handle() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let project = Project::open(temp.path())?;
        let out = project.dir(&["out"], true)?;
        let name = "copy.md";
        let path = out.join(name);
        let mut file = out.bootstrap_create_file(name)?;
        assert!(matches!(
            out.bootstrap_create_file(name),
            Err(BootstrapCreateError::Occupied)
        ));
        file.write_bytes(b"first")?;
        let original = file.identity();
        #[cfg(windows)]
        {
            assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
            assert!(fs::rename(&path, out.join("moved")).is_err());
        }
        drop(file);
        fs::rename(&path, out.join("kept"))?;
        fs::write(&path, b"replacement")?;
        let visible = project
            .read_file_snapshot_bounded_in(&out, name, 32)?
            .unwrap();
        assert_ne!(visible.identity, original);
        assert_eq!(visible.bytes, b"replacement");
        assert_eq!(fs::read(out.join("kept"))?, b"first");

        let err = out
            .bootstrap_create_with_identity("unsealed", |_, _| anyhow::bail!("identity fault"))
            .unwrap_err();
        let BootstrapCreateError::CreatedButUnsealed { handle, source } = err else {
            panic!("lost the creation handle: {err}")
        };
        assert_eq!(source.to_string(), "identity fault");
        assert_eq!(handle.metadata()?.len(), 0);
        let unsealed = out.join("unsealed");
        let named = File::open(&unsealed)?;
        assert_eq!(named.metadata()?.len(), 0);
        assert_eq!(
            file_identity(&handle, &unsealed)?,
            file_identity(&named, &unsealed)?
        );

        let mut partial = out.bootstrap_create_file("partial")?;
        let expected = partial.identity();
        partial.fail_write_after = Some(2);
        assert_eq!(
            partial.write_bytes(b"first").unwrap_err().to_string(),
            "injected write failure"
        );
        assert_eq!(
            file_identity(&partial.handle, &out.join("partial"))?,
            expected
        );
        assert_eq!(fs::read(out.join("partial"))?, b"fi");

        assert!(matches!(
            out.bootstrap_create_file("../escape"),
            Err(BootstrapCreateError::Io(_))
        ));
        out.ensure_child("directory")?;
        assert!(matches!(
            out.bootstrap_create_file("directory"),
            Err(BootstrapCreateError::Occupied)
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("missing", out.join("dangling"))?;
            assert!(matches!(
                out.bootstrap_create_file("dangling"),
                Err(BootstrapCreateError::Occupied)
            ));
            assert!(!out.join("missing").exists());
        }
        Ok(())
    }
}
