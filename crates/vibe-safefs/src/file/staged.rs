specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL");

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use specmark::spec;

use super::{
    create_unique_stage_mode, file_identity, refuse_unpublishable_destination,
    regular_read_options, stable,
};
use crate::{EntryIdentity, EntryState, EntryStateKind, OwnedTreeCleanupError, Pinned, Project};

/// One synced stage. Call `discard` for a checked cleanup result; drop is best effort.
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let tmp = tempfile::tempdir()?;
/// let project = vibe_safefs::Project::open(&tmp.path().canonicalize()?)?;
/// let mut stage = project.prepare_in(&project.root_dir()?, "first.xml", b"data", None)?;
/// assert!(!tmp.path().join("first.xml").exists());
/// stage.discard()?;
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct PreparedFile {
    pending: Option<CommittedFile>,
}

/// Receipt from the stage handle, not from observing the destination after publication.
/// A late error can leave two names; neither is removed on receipt drop.
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let tmp = tempfile::tempdir()?;
/// let project = vibe_safefs::Project::open(&tmp.path().canonicalize()?)?;
/// let mut stage = project.prepare_in(&project.root_dir()?, "first.xml", b"data", None)?;
/// let receipt: vibe_safefs::CommittedFile = stage.commit_new()?;
/// assert!(receipt.matches_current()?);
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct CommittedFile {
    parent: Pinned,
    name: String,
    stage: Option<String>,
    held: File,
    expected: EntryState,
}

/// A prepublication refusal leaves the stage with the caller. A late failure moves
/// both names and the original identity into the error for explicit recovery.
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let tmp = tempfile::tempdir()?;
/// let project = vibe_safefs::Project::open(&tmp.path().canonicalize()?)?;
/// let mut stage = project.prepare_in(&project.root_dir()?, "second.xml", b"same bytes", None)?;
/// std::fs::write(tmp.path().join("second.xml"), b"same bytes")?;
/// assert!(matches!(stage.commit_new(), Err(vibe_safefs::CommitFailure::BeforePublication(_))));
/// stage.discard()?;
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub enum CommitFailure {
    BeforePublication(anyhow::Error),
    Published {
        receipt: Box<CommittedFile>,
        source: anyhow::Error,
    },
}

impl std::fmt::Display for CommitFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BeforePublication(e) => write!(f, "before publication: {e:#}"),
            Self::Published { receipt, source } => write!(
                f,
                "published {}; stage residue {:?}: {source:#}",
                receipt.path().display(),
                receipt.stage_path()
            ),
        }
    }
}
impl std::error::Error for CommitFailure {}

impl Project {
    /// Prepare a single safe component through its pinned parent without touching the final name.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
    pub fn prepare_in(
        &self,
        parent: &Pinned,
        name: &str,
        bytes: &[u8],
        mode: Option<u32>,
    ) -> Result<PreparedFile> {
        crate::ensure_safe_component(name)?;
        refuse_unpublishable_destination(parent, name)?;
        let parent = parent.shallow_clone()?;
        let (stage, file) = create_unique_stage_mode(&parent, mode)?;
        let mut file = file.into_std();
        let path = parent.join(&stage);
        let prepared = (|| -> Result<_> {
            file.write_all(bytes)?;
            file.flush()?;
            stable::set_unix_mode(&file, mode)?;
            file.sync_all()?;
            // Retain a reader rather than a writer: native guarded deletion excludes writers.
            let held = parent
                .dir
                .open_with(&stage, regular_read_options().read(true))?
                .into_std();
            let identity = file_identity(&file, &path)?;
            ensure!(
                file_identity(&held, &path)? == identity,
                "stage was replaced"
            );
            super::verify_regular_single_link(&held, &path)?;
            let expected = EntryState {
                kind: EntryStateKind::File,
                identity: EntryIdentity::from_token(&crate::transaction::identity_token(
                    b"vibe-safefs-tree-entry-identity-e1\0",
                    identity,
                ))?,
                sha256: Some(format!("{:x}", Sha256::digest(bytes))),
                bytes: Some(bytes.len() as u64),
                unix_mode: stable::unix_mode(&file.metadata()?),
            };
            ensure!(
                stable::mode_matches(expected.unix_mode, mode),
                "stage mode changed"
            );
            Ok((held, expected))
        })();
        let (held, expected) =
            prepared.map_err(
                |e| match super::owned::clean_held_stage(&parent, &stage, &file) {
                    Ok(()) => e.context(format!("preparing {}", path.display())),
                    Err(cleanup) => e.context(format!(
                        "preparing {}; cleanup refused: {cleanup:#}",
                        path.display()
                    )),
                },
            )?;
        Ok(PreparedFile {
            pending: Some(CommittedFile {
                parent,
                name: name.into(),
                stage: Some(stage),
                held,
                expected,
            }),
        })
    }
}

impl PreparedFile {
    /// Explicitly discard the unpublished stage, never a replacement at its name.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
    pub fn discard(&mut self) -> Result<()> {
        if let Some(pending) = &mut self.pending {
            pending.clean_stage()?;
        }
        self.pending = None;
        Ok(())
    }

    /// Publish once, refusing every existing destination, including identical bytes.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn commit_new(&mut self) -> Result<CommittedFile, CommitFailure> {
        self.publish(false, || Ok(()))
    }

    /// Rename through the held parent over an absent or ordinary single-link file.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
    pub fn commit_replace(&mut self) -> Result<CommittedFile, CommitFailure> {
        self.publish(true, || Ok(()))
    }

    fn publish(
        &mut self,
        replace: bool,
        after_link: impl FnOnce() -> Result<()>,
    ) -> Result<CommittedFile, CommitFailure> {
        let mut receipt = self
            .pending
            .take()
            .context("stage already consumed")
            .map_err(CommitFailure::BeforePublication)?;
        let install = (|| -> Result<()> {
            let stage = receipt.stage.as_deref().context("no staging name")?;
            ensure!(
                receipt.matches(stage, 1)?,
                "stage {} changed before publication",
                receipt.parent.join(stage).display()
            );
            let dir = &receipt.parent.dir;
            if replace {
                refuse_unpublishable_destination(&receipt.parent, &receipt.name)?;
                dir.rename(stage, dir, &receipt.name)?;
                receipt.stage = None;
            } else {
                dir.hard_link(stage, dir, &receipt.name)?;
            }
            Ok(())
        })();
        if let Err(e) = install {
            let e = e.context(format!("publishing {}", receipt.path().display()));
            self.pending = Some(receipt);
            return Err(CommitFailure::BeforePublication(e));
        }
        let verify = (|| -> Result<()> {
            if !replace {
                after_link()?;
                receipt.clean_stage()?;
            }
            crate::race_hook::before_publish_verify(&receipt.parent, &receipt.name);
            ensure!(
                receipt.matches_current()?,
                "published entry changed during verification"
            );
            Ok(())
        })();
        match verify {
            Ok(()) => Ok(receipt),
            Err(source) => Err(CommitFailure::Published {
                receipt: Box::new(receipt),
                source,
            }),
        }
    }
}

impl Drop for PreparedFile {
    fn drop(&mut self) {
        let _ = self.discard();
    }
}

impl CommittedFile {
    /// Display path only; mutations always use the retained directory capability.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn path(&self) -> PathBuf {
        self.parent.join(&self.name)
    }

    /// Stage name to inspect if a post-link cleanup failed.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn stage_path(&self) -> Option<PathBuf> {
        self.stage.as_ref().map(|s| self.parent.join(s))
    }

    fn open_owned(&self, name: &str) -> Result<Option<File>> {
        let path = self.parent.join(name);
        match self.parent.dir.symlink_metadata(name) {
            Ok(m) if !m.is_file() => return Ok(None),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
            _ => (),
        }
        let file = match self
            .parent
            .dir
            .open_with(name, regular_read_options().read(true))
        {
            Ok(f) => f.into_std(),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok((file_identity(&file, &path)? == file_identity(&self.held, &path)?).then_some(file))
    }

    fn matches(&self, name: &str, links: u64) -> Result<bool> {
        let Some(file) = self.open_owned(name)? else {
            return Ok(false);
        };
        let meta = file.metadata()?;
        if Some(meta.len()) != self.expected.bytes
            || stable::unix_mode(&meta) != self.expected.unix_mode
            || super::number_of_links(&file, &meta, &self.parent.join(name))? != links
        {
            return Ok(false);
        }
        let mut digest = Sha256::new();
        let length = std::io::copy(&mut file.take(meta.len().saturating_add(1)), &mut digest)?;
        Ok(length == meta.len()
            && Some(format!("{:x}", digest.finalize())) == self.expected.sha256
            && self.open_owned(name)?.is_some())
    }

    // Only the private staging name has the cooperative check-to-unlink contract.
    fn clean_stage(&mut self) -> Result<()> {
        if let Some(name) = &self.stage {
            let path = self.parent.join(name);
            ensure!(
                self.open_owned(name)?.is_some(),
                "stage {} absent or changed; left untouched",
                path.display()
            );
            self.parent
                .dir
                .remove_file(name)
                .with_context(|| format!("removing owned stage {}", path.display()))?;
            self.stage = None;
        }
        Ok(())
    }

    /// Inspect identity, bytes, mode and link count; a cooperative observation, not a CAS.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
    pub fn matches_current(&self) -> Result<bool> {
        let stage_link = match &self.stage {
            Some(name) => self.open_owned(name)?.is_some(),
            None => false,
        };
        self.matches(&self.name, 1 + u64::from(stage_link))
    }

    /// Undo an unpublished transaction's payload under its exclusive writer lock.
    /// A final proof recheck through the held parent is cooperative, not a namespace CAS.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn undo_under_guard(&mut self, project: &Project) -> Result<()> {
        let path = self.path();
        let proof = crate::EntryProof::from_held(&self.held, &path)?;
        self.clean_stage()?;
        ensure!(
            self.matches_current()?,
            "{} absent or changed; left untouched",
            path.display()
        );
        Ok(project.remove_file_proved_in(&self.parent, &self.name, &proof)?)
    }

    /// Remove an unchanged final name only by native guarded deletion. On unsupported
    /// hosts leave both names available for inspection, including any surviving stage.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn remove_if_owned(&mut self) -> Result<(), OwnedTreeCleanupError> {
        if !self.matches_current().map_err(OwnedTreeCleanupError::Io)? {
            return Err(OwnedTreeCleanupError::Third {
                detail: format!("{} changed", self.path().display()),
            });
        }
        #[cfg(windows)]
        self.clean_stage().map_err(OwnedTreeCleanupError::Io)?;
        self.parent
            .remove_child_expected(&self.name, &self.expected)
            .map(|_| ())
    }
}

#[cfg(test)]
#[path = "staged_cases.rs"]
mod staged_cases;
