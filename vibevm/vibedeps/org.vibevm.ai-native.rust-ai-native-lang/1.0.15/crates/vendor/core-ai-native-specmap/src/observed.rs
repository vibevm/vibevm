//! Acquisition evidence from the synchronous build that actually consumed the inputs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE");
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Absent,
    Directory,
    File,
    Link,
    Other,
}
impl From<fs::FileType> for Kind {
    fn from(t: fs::FileType) -> Self {
        if t.is_file() {
            Self::File
        } else if t.is_dir() {
            Self::Directory
        } else if t.is_symlink() {
            Self::Link
        } else {
            Self::Other
        }
    }
}
#[derive(Debug)]
pub struct Blob {
    pub path: PathBuf,
    /// Git regular-file mode. Unavailable platforms cannot certify executable identity.
    pub mode: Option<u32>,
    /// Lowercase SHA-256 of raw bytes, without newline normalization or Git framing.
    pub sha256: String,
}
#[derive(Debug, Default)]
pub struct ReadWitness {
    pub membership: Vec<(PathBuf, Kind)>,
    /// Directories actually enumerated (as distinct from discovered children).
    pub directories: Vec<PathBuf>,
    pub blobs: Vec<Blob>,
    pub incomplete: bool,
}
#[derive(Debug)]
pub struct ReadFailure {
    pub path: PathBuf,
    pub source: io::Error,
}
impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}
impl std::error::Error for ReadFailure {}
type Hook = fn(&Path, Operation) -> io::Result<()>;
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Operation {
    Read,
    Entry,
}
#[derive(Default)]
struct Scope {
    root: PathBuf,
    witness: ReadWitness,
    failure: Option<ReadFailure>,
    hook: Option<Hook>,
}
thread_local! { static ACTIVE: RefCell<Option<Scope>> = const { RefCell::new(None) }; }
fn active(f: impl FnOnce(&mut Scope)) {
    ACTIVE.with_borrow_mut(|s| {
        if let Some(s) = s {
            f(s)
        }
    });
}
impl Scope {
    fn path(&mut self, p: &Path) -> PathBuf {
        if let Ok(abs) = std::path::absolute(p)
            && let Ok(rel) = abs.strip_prefix(&self.root)
            && rel
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return rel.into();
        }
        self.witness.incomplete = true;
        p.into()
    }
}
/// Run a single fallible host or engine build; discarded I/O errors take precedence.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub fn observe<T>(
    root: &Path,
    build: impl FnOnce() -> anyhow::Result<T>,
) -> Result<(T, ReadWitness), ReadFailure> {
    let error = |source| ReadFailure {
        path: root.into(),
        source,
    };
    let absolute = std::path::absolute(root).map_err(error)?;
    if ACTIVE.with_borrow(Option::is_some) {
        return Err(error(io::Error::other("nested observed build")));
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE.take();
        }
    }
    ACTIVE.replace(Some(Scope {
        root: absolute,
        ..Scope::default()
    }));
    let _reset = Reset;
    let value = build();
    let scope = ACTIVE
        .take()
        .ok_or_else(|| error(io::Error::other("missing read scope")))?;
    if let Some(e) = scope.failure {
        return Err(e);
    }
    value
        .map(|v| (v, scope.witness))
        .map_err(|e| error(io::Error::other(e)))
}
#[doc(hidden)]
pub fn set_io_hook(hook: Hook) {
    active(|s| s.hook = Some(hook));
}
fn probe(path: &Path, op: Operation) -> io::Result<()> {
    let hook = ACTIVE.with_borrow(|s| s.as_ref().and_then(|s| s.hook));
    hook.map_or(Ok(()), |f| f(path, op))
}
pub fn incomplete() {
    active(|s| s.witness.incomplete = true);
}
pub fn failure(path: &Path, kind: io::ErrorKind, e: impl std::fmt::Display) {
    active(|s| {
        if s.failure.is_none() {
            s.failure = Some(ReadFailure {
                path: s.path(path),
                source: io::Error::new(kind, e.to_string()),
            });
        }
    });
}
pub fn member(path: &Path, kind: Kind) {
    active(|s| {
        let p = s.path(path);
        let missing = kind == Kind::Absent;
        let seen = |(old, k): &(PathBuf, Kind)| old == &p && *k != Kind::Absent;
        if missing && s.failure.is_none() && s.witness.membership.iter().any(seen) {
            s.failure = Some(ReadFailure {
                path: p.clone(),
                source: io::ErrorKind::NotFound.into(),
            });
        }
        s.witness.membership.push((p, kind));
    });
}
pub fn directory(path: &Path) {
    active(|s| {
        let p = s.path(path);
        s.witness.directories.push(p);
    });
}
pub fn record_blob(path: &Path, meta: &fs::Metadata, bytes: &[u8]) {
    active(|s| {
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            Some(if meta.permissions().mode() & 0o100 != 0 {
                0o100755
            } else {
                0o100644
            })
        };
        #[cfg(not(unix))]
        let mode = None;
        let path = s.path(path);
        s.witness.incomplete |= mode.is_none() || !meta.is_file();
        s.witness.blobs.push(Blob {
            path,
            mode,
            sha256: format!("{:x}", Sha256::digest(bytes)),
        });
    });
}
pub fn read_to_string(path: &Path) -> io::Result<String> {
    if !ACTIVE.with_borrow(Option::is_some) {
        return fs::read_to_string(path);
    }
    let read = || {
        probe(path, Operation::Read)?;
        let mut f = fs::File::open(path)?;
        let meta = f.metadata()?;
        let mut text = String::new();
        f.read_to_string(&mut text)?;
        if !crate::authority::same_file(&meta, &f.metadata()?) {
            incomplete();
        }
        record_blob(path, &meta, text.as_bytes());
        Ok(text)
    };
    read().inspect_err(|e: &io::Error| failure(path, e.kind(), e))
}
pub fn optional_metadata(path: &Path) -> Option<fs::Metadata> {
    match fs::metadata(path) {
        Ok(m) => {
            member(path, m.file_type().into());
            Some(m)
        }
        Err(e) => {
            if e.kind() == io::ErrorKind::NotFound {
                member(path, Kind::Absent)
            } else {
                failure(path, e.kind(), e)
            }
            None
        }
    }
}
pub(crate) fn child_dirs(path: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match fs::read_dir(path) {
        Ok(rd) => {
            directory(path);
            let mut entries: Vec<_> = rd
                .filter_map(|r| r.inspect_err(|e| failure(path, e.kind(), e)).ok())
                .collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                match fs::metadata(&p) {
                    Ok(m) => {
                        member(&p, m.file_type().into());
                        if m.is_dir() {
                            dirs.push(p)
                        }
                    }
                    Err(e) => failure(&p, e.kind(), e),
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => member(path, Kind::Absent),
        Err(e) => failure(path, e.kind(), e),
    }
    dirs
}
/// Capture iterator errors before applying the ordinary walk's skip behavior.
pub(crate) fn walk(
    root: &Path,
    mut admit: impl FnMut(&walkdir::DirEntry) -> bool,
) -> impl Iterator<Item = walkdir::DirEntry> {
    walkdir::WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(move |e| {
            member(e.path(), e.file_type().into());
            let yes = admit(e);
            if yes && e.file_type().is_dir() {
                directory(e.path());
            }
            yes
        })
        .filter_map(move |result| {
            let entry = result
                .map_err(|e| (e.path().unwrap_or(root).to_owned(), io::Error::from(e)))
                .and_then(|e| {
                    probe(e.path(), Operation::Entry).map_err(|err| (e.path().into(), err))?;
                    Ok(e)
                });
            entry
                .inspect_err(|(path, e)| {
                    if path == root && e.kind() == io::ErrorKind::NotFound {
                        member(path, Kind::Absent)
                    } else {
                        failure(path, e.kind(), e)
                    }
                })
                .ok()
        })
}
// The containment resolver has an opaque display-only error. Its I/O failures
// refuse acquisition; rejected declarations keep their ordinary semantic warning.
pub(crate) fn vocabulary_error(root: &Path, declared: &str, message: &str) {
    if [
        "project root cannot be canonicalised:",
        "candidate cannot be canonicalised:",
        "candidate metadata cannot be read:",
    ]
    .iter()
    .any(|prefix| message.starts_with(prefix))
    {
        failure(&root.join(declared), io::ErrorKind::Other, message);
    }
}
