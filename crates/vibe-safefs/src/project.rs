//! The pinned project-root capability and its no-follow directory walk.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use cap_fs_ext::DirExt;
use specmark::spec;

use crate::component::ensure_safe_component;

pub(crate) mod absolute;
mod child_kind;
mod enumerate;
mod reset;

pub use absolute::{PinnedAbsentPath, PinnedAbsoluteFile};
pub use child_kind::ChildKind;

/// The pinned project-root capability every mutation goes through.
///
/// ```no_run
/// let project = vibe_safefs::Project::open(std::path::Path::new("/abs/project")).unwrap();
/// assert!(project.root_path().is_absolute());
/// ```
#[derive(Debug)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-054#REPLY-SHAPE")]
pub struct Project {
    pub(crate) root: cap_std::fs::Dir,
    pub(crate) root_path: PathBuf,
    pub(crate) ancestor_identities: Vec<crate::FileIdentity>,
}

/// A capability-pinned subdirectory of the project.
///
/// ```no_run
/// let project = vibe_safefs::Project::open(std::path::Path::new("/abs/project")).unwrap();
/// let docs: vibe_safefs::Pinned = project.dir(&["docs"], true).unwrap();
/// assert!(docs.join("guide.md").ends_with("guide.md"));
/// ```
#[derive(Debug)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-054#REPLY-SHAPE")]
pub struct Pinned {
    pub(crate) dir: cap_std::fs::Dir,
    pub(crate) path: PathBuf,
}

/// Why an exclusive child creation did not yield a capability — and,
/// decisively, whether this call ever created anything at that name.
///
/// `Result<Pinned>` collapses two opposite disk states into one `Err`. A caller
/// that treats them alike either walks away from a name its own `create_dir`
/// succeeded at — leaving an entry no later run can attribute — or reaches for
/// a name it never created, which belongs to whoever did.
///
/// The distinction the type carries is **what this call did**, not what is on
/// disk now. Only `create_dir` returning `Ok` is proved; between that and the
/// reopen the entry can be removed, renamed, or replaced by anything at all.
/// So `created()` licenses a *guarded revalidation* — reopen no-follow, verify,
/// and remove only what verifies as the empty directory this call made — and
/// nothing stronger.
#[derive(Debug)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-054#REPLY-SHAPE")]
pub enum ExclusiveChildError {
    /// Nothing was created: the name is unsafe, already taken, or the
    /// creation itself failed. Nothing at that name came from this caller, so
    /// touching it would be touching somebody else's entry.
    NotCreated(anyhow::Error),
    /// This call's `create_dir` succeeded, and the entry now at that name could
    /// **not** be reopened no-follow — so it could not be verified, and may
    /// have been removed, renamed or replaced since. The caller must revalidate
    /// under that doubt: clean up only what it can prove is the directory it
    /// made, and name whatever it cannot as residue. It may never be silently
    /// dropped, and it may never be deleted unverified.
    CreatedNotReopened {
        /// The absolute display path this call created, for diagnostics and for
        /// naming residue — never re-opened with ambient authority.
        path: PathBuf,
        source: anyhow::Error,
    },
}

impl ExclusiveChildError {
    /// Whether this call's own `create_dir` succeeded at that name.
    ///
    /// This is evidence about the past, not a claim about the present: it says
    /// the caller is the one that put an entry there, which is what licenses a
    /// *guarded* cleanup. It does not say the entry is still that one.
    #[must_use]
    pub const fn created(&self) -> bool {
        matches!(self, Self::CreatedNotReopened { .. })
    }
}

impl std::fmt::Display for ExclusiveChildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotCreated(source) => write!(f, "{source:#}"),
            Self::CreatedNotReopened { path, source } => write!(
                f,
                "{source:#} (this call created `{}`, but the entry now at that name could not \
                 be reopened no-follow and may have been replaced since)",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ExclusiveChildError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NotCreated(source) | Self::CreatedNotReopened { source, .. } => source.source(),
        }
    }
}

impl Project {
    /// Open the trusted absolute project root. The only ambient-authority open
    /// in this crate.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-056#SEC-CONTAINMENT")]
    pub fn open(project_root: &Path) -> Result<Self> {
        if !project_root.is_absolute() {
            bail!(
                "project root must be absolute: `{}`",
                project_root.display()
            );
        }
        let (anchor, components) = absolute::absolute_parts(project_root)?;
        let mut pinned = absolute::open_anchor(&anchor)?;
        let mut ancestor_identities = vec![pinned.identity()?];
        for component in components {
            pinned = pinned.open_child(&component)?;
            ancestor_identities.push(pinned.identity()?);
        }
        Ok(Self {
            root: pinned.dir,
            root_path: project_root.to_path_buf(),
            ancestor_identities,
        })
    }

    /// Derive authority for an existing descendant by walking from this handle.
    /// Retain the identity chain so a caller can later reject a renamed ancestor.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-056#SEC-CONTAINMENT")]
    pub fn subproject(&self, components: &[&str]) -> Result<Self> {
        let mut pinned = self.root_dir()?;
        let mut ancestor_identities = self.ancestor_identities.clone();
        for name in components {
            pinned = pinned.open_child(name)?;
            ancestor_identities.push(pinned.identity()?);
        }
        Ok(Self {
            root: pinned.dir,
            root_path: pinned.path,
            ancestor_identities,
        })
    }

    /// The absolute trusted root this capability was opened from.
    #[must_use]
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// The project root itself as a pinned directory.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-056#SEC-CONTAINMENT")]
    pub fn root_dir(&self) -> Result<Pinned> {
        Ok(Pinned {
            dir: self
                .root
                .try_clone()
                .context("retaining the project-root capability")?,
            path: self.root_path.clone(),
        })
    }

    /// Opaque filesystem identity of the pinned project root.
    pub fn root_identity(&self) -> Result<crate::file::identity::FileIdentity> {
        self.root_dir()?.identity()
    }

    /// Walk to a descendant directory one component at a time, refusing
    /// links/reparse points; create missing components when `create`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-056#SEC-NO-FOLLOW")]
    pub fn dir(&self, components: &[&str], create: bool) -> Result<Pinned> {
        let mut dir = self
            .root
            .try_clone()
            .context("retaining the project-root capability")?;
        let mut path = self.root_path.clone();
        for component in components {
            ensure_safe_component(component)?;
            path.push(component);
            match dir.open_dir_nofollow(component) {
                Ok(child) => dir = child,
                Err(error) if create && error.kind() == std::io::ErrorKind::NotFound => {
                    // Two processes can both observe the absence and both
                    // create. Losing that race is not a failure — the loser
                    // wanted the directory to exist, and it does. Only the
                    // reopen is load-bearing, because it is what proves the
                    // winner did not plant a link.
                    match dir.create_dir(component) {
                        Ok(()) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(error) => {
                            return Err(anyhow::Error::new(error)
                                .context(format!("creating `{}`", path.display())));
                        }
                    }
                    dir = dir
                        .open_dir_nofollow(component)
                        .with_context(|| format!("reopening created `{}`", path.display()))?;
                }
                Err(error) => {
                    return Err(anyhow::Error::new(error)
                        .context(format!("opening no-follow directory `{}`", path.display())));
                }
            }
        }
        Ok(Pinned { dir, path })
    }

    /// Walk to a descendant directory, returning `Ok(None)` only when it (or
    /// an ancestor of it) does not exist. Every other failure propagates:
    /// removal paths must not collapse arbitrary errors into absence.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-056#SEC-NO-FOLLOW")]
    pub fn dir_if_present(&self, components: &[&str]) -> Result<Option<Pinned>> {
        let mut dir = self
            .root
            .try_clone()
            .context("retaining the project-root capability")?;
        let mut path = self.root_path.clone();
        for component in components {
            ensure_safe_component(component)?;
            path.push(component);
            match dir.open_dir_nofollow(component) {
                Ok(child) => dir = child,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(None);
                }
                Err(error) => {
                    return Err(anyhow::Error::new(error)
                        .context(format!("opening no-follow directory `{}`", path.display())));
                }
            }
        }
        Ok(Some(Pinned { dir, path }))
    }

    /// Open a chain of directories below an already-pinned `base`, recording
    /// every directory this invocation actually created. A caller that later
    /// fails needs that list: an empty `docs/nested/` is observable state, so
    /// "no output file landed" is not the same claim as "nothing changed".
    pub(crate) fn dir_at_recording(
        &self,
        base: &Pinned,
        components: &[&str],
        created: &mut Vec<PathBuf>,
    ) -> Result<Pinned> {
        let mut current = base.shallow_clone()?;
        for component in components {
            let (child, made) = current.ensure_child_recording(component)?;
            if made {
                created.push(child.path.clone());
            }
            current = child;
        }
        Ok(current)
    }

    /// Remove one directory directly inside `directory` when it is empty;
    /// `Ok(false)` for non-empty or absent. Links refuse. Emptiness is
    /// inspected through a no-follow child capability which is dropped before
    /// removal — Windows refuses to delete a directory an open handle still
    /// names.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-056#SEC-NO-FOLLOW")]
    pub fn remove_dir_if_empty(&self, directory: &Pinned, name: &str) -> Result<bool> {
        ensure_safe_component(name)?;
        let child = match directory.dir.open_dir_nofollow(name) {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => {
                return Err(anyhow::Error::new(error).context(format!(
                    "opening no-follow directory `{}`",
                    directory.join(name).display()
                )));
            }
        };
        let empty = child
            .entries()
            .with_context(|| format!("listing `{}`", directory.join(name).display()))?
            .next()
            .is_none();
        drop(child);
        if !empty {
            return Ok(false);
        }
        match directory.dir.remove_dir(name) {
            Ok(()) => Ok(true),
            Err(error) if crate::file::is_not_empty(&error) => Ok(false),
            Err(error) => Err(anyhow::Error::new(error).context(format!(
                "removing directory `{}`",
                directory.join(name).display()
            ))),
        }
    }

    /// Open (creating when absent) `.vibe/<name>` through the capability,
    /// verify it is a regular single-link file, take an exclusive OS file lock
    /// on it, and then prove the path still names the object that was locked.
    /// The handle is released by drop or process death; a second holder blocks
    /// until this one finishes.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-056#EXTERNAL-EXISTING-OBSERVATION"
    )]
    pub fn lock(&self, name: &str) -> Result<LockGuard> {
        match self.acquire(name, true)? {
            Some(guard) => Ok(guard),
            // A blocking acquisition only returns without a guard if the OS
            // said "would block", which `lock()` never does.
            None => bail!("locking `.vibe/{name}` returned no guard"),
        }
    }

    /// Try to take the same lock without blocking; `Ok(None)` while another
    /// holder owns it.
    pub fn try_lock(&self, name: &str) -> Result<Option<LockGuard>> {
        self.acquire(name, false)
    }

    /// The whole acquisition, including the recheck the naive version is
    /// missing.
    ///
    /// An OS file lock is taken on an **open file description**, not on a
    /// name. Between opening `.vibe/<name>` and locking the handle, another
    /// process can unlink that name and create a fresh file at it — and then
    /// two holders each own a lock, on two different objects, while both
    /// believe they own the project. So after the lock is held, the name is
    /// reopened through the same pinned capability and its identity compared
    /// to the locked handle's. A mismatch means the lock is on a stale object:
    /// it is released and the acquisition retried, because the winner of that
    /// race is whoever locks the file the path currently names.
    fn acquire(&self, name: &str, blocking: bool) -> Result<Option<LockGuard>> {
        ensure_safe_component(name)?;
        self.dir(&[".vibe"], true)?.acquire(name, blocking)
    }
}

impl Pinned {
    /// Acquire a persistent portable OS lock directly in this held directory.
    pub fn lock(&self, name: &str) -> Result<LockGuard> {
        self.acquire(name, true)?
            .ok_or_else(|| anyhow::anyhow!("blocking lock unavailable"))
    }

    fn acquire(&self, name: &str, blocking: bool) -> Result<Option<LockGuard>> {
        ensure_safe_component(name)?;
        let vibe = self;
        let display = vibe.join(name);
        for _ in 0..LOCK_ATTEMPTS {
            let mut options = crate::file::cap_options();
            let file = vibe
                .dir
                .open_with(name, options.read(true).write(true).create(true))
                .with_context(|| format!("opening lock `{}`", display.display()))?
                .into_std();
            crate::file::verify_regular_single_link(&file, &display)?;
            crate::race_hook::before_lock(vibe, name);
            let held = if blocking {
                file.lock()
                    .map(|()| true)
                    .with_context(|| format!("locking `{}`", display.display()))?
            } else {
                match file.try_lock() {
                    Ok(()) => true,
                    Err(std::fs::TryLockError::WouldBlock) => false,
                    Err(error) => {
                        return Err(anyhow::Error::new(error)
                            .context(format!("try-locking `{}`", display.display())));
                    }
                }
            };
            if !held {
                return Ok(None);
            }
            // Every successfully locked handle has the same release law,
            // including a rejected identity check or its I/O failure.
            let guard = LockGuard { _file: file };
            if still_named(vibe, name, &guard._file, &display)? {
                return Ok(Some(guard));
            }
            // Release explicitly before closing the stale handle: a concurrent
            // Unix fork can temporarily retain its open file description.
            drop(guard);
        }
        bail!(
            "`{}` was replaced under every one of {LOCK_ATTEMPTS} lock attempts; refusing to \
             hold a lock on an object the path no longer names",
            display.display()
        )
    }
}

/// How many times an acquisition re-contends after losing the object it
/// locked. A name that is rebound this many times in a row is not a lock file
/// anyone is cooperating over.
const LOCK_ATTEMPTS: u32 = 8;

#[cfg(test)]
#[path = "pinned_lock_tests.rs"]
mod pinned_lock_tests;

/// Whether `name` still resolves to the very object `locked` holds.
fn still_named(vibe: &Pinned, name: &str, locked: &std::fs::File, display: &Path) -> Result<bool> {
    let mut options = crate::file::cap_options();
    match vibe.dir.open_with(name, options.read(true)) {
        Ok(current) => {
            let current = current.into_std();
            crate::file::verify_regular_single_link(&current, display)?;
            let held = crate::file::identity::file_identity(locked, display)?;
            let named = crate::file::identity::file_identity(&current, display)?;
            Ok(crate::race_hook::lock_identity_matches(held == named))
        }
        // Unlinked under us: the lock is on an object with no name at all.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => {
            Err(anyhow::Error::new(error)
                .context(format!("rechecking lock `{}`", display.display())))
        }
    }
}

/// An exclusive cross-process lock held for one whole transaction.
#[derive(Debug)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-054#REPLY-SHAPE")]
pub struct LockGuard {
    /// Held until the guard explicitly unlocks it, then closes the handle.
    pub(crate) _file: std::fs::File,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        // Unix flock belongs to the open file description. A descriptor
        // inherited by another thread's fork keeps it alive until exec, even
        // after our close. Unlock now so the guard's lifetime remains the
        // authority; close still runs as the fallback if unlocking fails.
        let _ = self._file.unlock();
    }
}

include!("project/pinned.rs");

#[cfg(test)]
#[path = "project/race_tests.rs"]
mod race_tests;

#[cfg(test)]
#[path = "project/reset_tests.rs"]
mod reset_tests;

#[cfg(test)]
#[path = "project/absolute_tests.rs"]
mod absolute_tests;
