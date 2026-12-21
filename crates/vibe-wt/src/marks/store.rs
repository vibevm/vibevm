#![deny(unsafe_code)]
use super::{AnchorFingerprint, DocKey, MarkId, StoredMarkRecord};
use crate::{RepoContext, WtEnv, WtError, WtResult, secret_filter};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    marks: Vec<StoredMarkRecord>,
}

#[derive(Clone, Debug)]
pub struct PersistentMarkStore {
    dir: PathBuf,
    git: bool,
}

impl PersistentMarkStore {
    pub fn for_git_common_dir(git_common_dir: &Path) -> WtResult<Self> {
        if !check(git_common_dir, true)? {
            return Err(invalid(git_common_dir, "missing Git common directory"));
        }
        Ok(Self {
            dir: git_common_dir.join("vwt/marks"),
            git: true,
        })
    }

    pub fn for_standalone(env: &WtEnv) -> WtResult<Self> {
        let base = env
            .vwt_data_dir()
            .ok_or_else(|| invalid(Path::new("marks"), "missing data directory"))?;
        Ok(Self {
            dir: base.join("marks/nogit"),
            git: false,
        })
    }

    pub fn discover_for_path(path: &Path, env: &WtEnv) -> WtResult<Self> {
        let path = std::path::absolute(path).map_err(|e| WtError::io(path, e))?;
        let root = if path.is_dir() {
            &path
        } else {
            path.parent().unwrap_or(&path)
        };
        match crate::git::audit::without_preview_writes(|| RepoContext::discover(root)) {
            Ok(repo) => Self::for_git_common_dir(&repo.git_common_dir),
            Err(err @ WtError::NotAGitRepo { .. }) => {
                // rev-parse also fails for corrupt repositories and broken gitfiles.
                let root = root.canonicalize().map_err(|e| WtError::io(root, e))?;
                for ancestor in root.ancestors() {
                    let marker = ancestor.join(".git");
                    match fs::symlink_metadata(&marker) {
                        Ok(_) => return Err(err),
                        Err(e) if e.kind() == ErrorKind::NotFound => (),
                        Err(e) => return Err(WtError::io(marker, e)),
                    }
                }
                Self::for_standalone(env)
            }
            Err(err) => Err(err),
        }
    }

    pub fn list(&self, doc: &DocKey) -> WtResult<Vec<StoredMarkRecord>> {
        self.relative(doc)?;
        Ok(self
            .list_all()?
            .into_iter()
            .filter(|r| &r.doc == doc)
            .collect())
    }

    pub fn get(&self, id: &MarkId) -> WtResult<Option<StoredMarkRecord>> {
        Ok(self.list_all()?.into_iter().find(|r| &r.id == id))
    }

    /// Atomic replacement gives readers a complete snapshot without creating a lock.
    pub fn list_all(&self) -> WtResult<Vec<StoredMarkRecord>> {
        let path = self.dir.join("marks.json");
        if !self.directory(false)? {
            return Ok(vec![]);
        }
        check(&self.dir.join("marks.lock"), false)?;
        if !check(&path, false)? {
            return Ok(vec![]);
        }
        let mut bytes = vec![];
        open(&path, false)?
            .read_to_end(&mut bytes)
            .map_err(|e| WtError::io(&path, e))?;
        let mut doc: Document = serde_json::from_slice(&bytes).map_err(|e| invalid(&path, e))?;
        if doc.schema != 1 {
            return Err(invalid(&path, "unsupported marks schema"));
        }
        let mut ids = HashSet::new();
        for record in &mut doc.marks {
            self.sanitize(record)?;
            if !ids.insert(&record.id) {
                return Err(invalid(&path, "duplicate mark ID"));
            }
        }
        Ok(doc.marks)
    }

    pub fn put(&self, mut record: StoredMarkRecord) -> WtResult<StoredMarkRecord> {
        self.sanitize(&mut record)?;
        self.change(|marks| {
            if let Some(old) = marks.iter_mut().find(|r| r.id == record.id) {
                *old = record.clone();
            } else {
                marks.push(record.clone());
            }
            record
        })
    }

    pub fn remove(&self, id: &MarkId) -> WtResult<bool> {
        self.change(|marks| {
            let n = marks.len();
            marks.retain(|r| &r.id != id);
            n != marks.len()
        })
    }

    pub fn update_fingerprint(
        &self,
        id: &MarkId,
        fingerprint: AnchorFingerprint,
    ) -> WtResult<bool> {
        self.change(|marks| {
            let Some(r) = marks.iter_mut().find(|r| &r.id == id) else {
                return false;
            };
            r.fingerprint = fingerprint;
            true
        })
    }

    pub fn rename_doc(&self, old: &DocKey, new: &DocKey) -> WtResult<usize> {
        self.relative(old)?;
        self.relative(new)?;
        self.change(|marks| {
            let mut count = 0;
            for r in marks.iter_mut().filter(|r| &r.doc == old) {
                r.doc = new.clone();
                count += 1;
            }
            count
        })
    }

    // The shared history filter expects relative paths. For absolute keys omit
    // only the volume and root, retaining sensitive ancestors such as .ssh.
    fn relative<'a>(&self, doc: &'a DocKey) -> WtResult<&'a Path> {
        match doc {
            DocKey::Git { place_id, rel_path }
                if self.git
                    && !place_id.trim().is_empty()
                    && !place_id.contains('\0')
                    && !rel_path.contains(['\\', ':'])
                    && !rel_path.split('/').any(|p| p.eq_ignore_ascii_case(".git"))
                    && secret_filter::is_safe_relative_path(Path::new(rel_path)) =>
            {
                return Ok(Path::new(rel_path));
            }
            DocKey::Standalone { canonical_path }
                if !self.git && Path::new(canonical_path).is_absolute() =>
            {
                let mut parts = Path::new(canonical_path).components();
                if matches!(parts.clone().next(), Some(Component::Prefix(_))) {
                    parts.next();
                }
                if parts.next() == Some(Component::RootDir)
                    && secret_filter::is_safe_relative_path(parts.as_path())
                {
                    return Ok(parts.as_path());
                }
            }
            _ => (),
        }
        Err(invalid(&self.dir, "invalid document key for marks store"))
    }

    fn sanitize(&self, record: &mut StoredMarkRecord) -> WtResult<()> {
        if record.id.0.trim().is_empty() {
            return Err(invalid(&self.dir, "empty mark ID"));
        }
        if secret_filter::is_secret_path(self.relative(&record.doc)?) {
            record.fingerprint.snippet = None;
        }
        Ok(())
    }

    fn directory(&self, create: bool) -> WtResult<bool> {
        let parent = self.dir.parent().unwrap();
        let base = parent.parent().unwrap();
        for dir in [base, parent, &self.dir] {
            if check(dir, true)? {
                continue;
            }
            if !create {
                return Ok(false);
            }
            if self.git && dir == base {
                return Err(invalid(dir, "missing Git common directory"));
            }
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            if let Err(e) = builder.recursive(dir == base).create(dir)
                && e.kind() != ErrorKind::AlreadyExists
            {
                return Err(WtError::io(dir, e));
            }
            if !check(dir, true)? {
                return Err(invalid(dir, "missing marks directory"));
            }
        }
        Ok(true)
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Vec<StoredMarkRecord>) -> T) -> WtResult<T> {
        self.directory(true)?;
        let lock_path = self.dir.join("marks.lock");
        check(&lock_path, false)?;
        let lock = open(&lock_path, true)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(e) => return Err(WtError::io(&lock_path, e.into())),
            }
        }
        let mut marks = self.list_all()?;
        let result = edit(&mut marks);
        for record in &mut marks {
            self.sanitize(record)?;
        }
        let path = self.dir.join("marks.json");
        let bytes = serde_json::to_vec_pretty(&Document { schema: 1, marks })
            .map_err(|e| invalid(&path, e))?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(&self.dir).map_err(|e| WtError::io(&self.dir, e))?;
        tmp.write_all(&bytes)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|e| WtError::io(tmp.path(), e))?;
        check(&path, false)?;
        tmp.persist(&path)
            .map_err(|e| WtError::io(&path, e.error))?;
        #[cfg(unix)]
        File::open(&self.dir)
            .and_then(|f| f.sync_all())
            .map_err(|e| WtError::io(&self.dir, e))?;
        Ok(result)
    }
}

fn invalid(path: &Path, message: impl ToString) -> WtError {
    WtError::ConfigParse {
        path: path.into(),
        message: message.to_string(),
    }
}

fn check(path: &Path, directory: bool) -> WtResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(m)
            if !vibe_reflink::is_symlink_or_junction(&m)
                && if directory { m.is_dir() } else { m.is_file() } =>
        {
            Ok(true)
        }
        Ok(_) => Err(invalid(path, "unsafe marks storage path")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(WtError::io(path, e)),
    }
}

fn open(path: &Path, lock: bool) -> WtResult<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(lock).create(lock);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0020_0000);
    }
    let file = opts.open(path).map_err(|e| WtError::io(path, e))?;
    let meta = file.metadata().map_err(|e| WtError::io(path, e))?;
    if !meta.is_file() || vibe_reflink::is_symlink_or_junction(&meta) {
        return Err(invalid(path, "unsafe marks file"));
    }
    Ok(file)
}
