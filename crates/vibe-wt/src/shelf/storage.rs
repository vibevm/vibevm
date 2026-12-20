#![deny(unsafe_code)]
//! Validated, private shelf payloads and owned GC pins.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    time::{Duration, Instant},
};
pub(super) struct ShelvesLock(File);
impl Drop for ShelvesLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
pub(super) fn relative(s: &str) -> WtResult<()> {
    if s.is_empty()
        || s.contains(['\0', '\\', ':'])
        || s.split('/').any(|p| {
            p.is_empty()
                || matches!(p, "." | "..")
                || p.eq_ignore_ascii_case(".git")
                || p.eq_ignore_ascii_case(".env.vwt")
        })
    {
        return Err(invalid("reserved or invalid shelf path"));
    }
    Ok(())
}
pub(super) fn id(s: &str) -> WtResult<()> {
    if s.is_empty()
        || s.len() > 128
        || matches!(s, "." | "..")
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(invalid("invalid shelf ID"));
    }
    Ok(())
}
pub(super) fn check(p: &Path, dir: bool) -> WtResult<bool> {
    match meta(p)? {
        None => Ok(false),
        Some(m)
            if !vibe_reflink::is_symlink_or_junction(&m)
                && if dir { m.is_dir() } else { m.is_file() } =>
        {
            Ok(true)
        }
        _ => Err(invalid(format!("unsafe shelf path {}", p.display()))),
    }
}
pub(super) fn directory(p: &Path) -> WtResult<()> {
    if !check(p, true)? {
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.create(p).map_err(|e| WtError::io(p, e))?;
    }
    Ok(())
}
pub(super) fn options() -> OpenOptions {
    let mut o = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.custom_flags(0x0020_0000);
    }
    o
}
pub(super) fn read(p: &Path) -> WtResult<Vec<u8>> {
    check(p, false)?;
    let mut f = options()
        .read(true)
        .open(p)
        .map_err(|e| WtError::io(p, e))?;
    let m = f.metadata().map_err(|e| WtError::io(p, e))?;
    if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(invalid("not an ordinary file"));
    }
    let mut b = vec![];
    f.read_to_end(&mut b).map_err(|e| WtError::io(p, e))?;
    Ok(b)
}
pub(super) fn save(p: &Path, b: &[u8]) -> WtResult<()> {
    let mut f = options()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| WtError::io(p, e))?;
    f.write_all(b)
        .and_then(|_| f.sync_all())
        .map_err(|e| WtError::io(p, e))
}
pub(super) fn sync_dir(p: &Path) -> WtResult<()> {
    #[cfg(unix)]
    File::open(p)
        .and_then(|f| f.sync_all())
        .map_err(|e| WtError::io(p, e))?;
    Ok(())
}
pub(super) fn parents(root: &Path, path: &str) -> WtResult<()> {
    relative(path)?;
    let mut p = root.to_owned();
    let mut parts = path.split('/').peekable();
    while let Some(c) = parts.next() {
        if parts.peek().is_some() {
            p.push(c);
            check(&p, true)?;
        }
    }
    Ok(())
}
pub(super) fn entry(mode: &str, b: &[u8]) -> WtResult<ShelfEntryKind> {
    let hash = digest(b);
    match mode {
        "120000" => Ok(ShelfEntryKind::Symlink {
            target: text(b)?.into(),
            sha256: hash,
        }),
        "100644" | "100755" => Ok(ShelfEntryKind::RegularFile {
            executable: mode == "100755",
            sha256: hash,
            size: b.len() as u64,
        }),
        _ => Err(invalid("unsupported entry mode or changed gitlink")),
    }
}
pub(super) fn hash(e: &ShelfEntryKind) -> Option<&str> {
    match e {
        ShelfEntryKind::Deleted => None,
        ShelfEntryKind::RegularFile { sha256, .. } | ShelfEntryKind::Symlink { sha256, .. } => {
            Some(sha256)
        }
    }
}
pub(super) fn blob(dir: &Path, e: &ShelfEntryKind) -> WtResult<Vec<u8>> {
    let Some(h) = hash(e) else {
        return Ok(vec![]);
    };
    if h.len() != 64
        || !h
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid("invalid blob digest"));
    }
    check(&dir.join("blobs"), true)?;
    let bytes = read(&dir.join("blobs").join(h))?;
    if digest(&bytes) != h
        || match e {
            ShelfEntryKind::RegularFile { size, .. } => *size != bytes.len() as u64,
            ShelfEntryKind::Symlink { target, .. } => {
                target.as_bytes() != bytes || target.contains('\0')
            }
            _ => false,
        }
    {
        return Err(invalid("corrupt private shelf blob"));
    }
    Ok(bytes)
}
pub(super) fn put(dir: &Path, mode: &str, bytes: &[u8]) -> WtResult<ShelfEntryKind> {
    let e = entry(mode, bytes)?;
    let h = hash(&e).ok_or_else(|| invalid("missing blob hash"))?;
    let p = dir.join("blobs").join(h);
    if check(&p, false)? {
        if read(&p)? != bytes {
            return Err(invalid("blob digest collision"));
        }
    } else {
        save(&p, bytes)?;
    }
    Ok(e)
}
impl ShelfStore {
    pub(super) fn acquire_shelves_lock(&self) -> WtResult<ShelvesLock> {
        directory(&self.common_dir.join("vwt"))?;
        let p = self.common_dir.join("vwt/shelves.lock");
        check(&p, false)?;
        let f = options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&p)
            .map_err(|e| WtError::io(&p, e))?;
        let m = f.metadata().map_err(|e| WtError::io(&p, e))?;
        if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
            return Err(invalid("unsafe shelves lock"));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut ms = 10;
        loop {
            match f.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::Error(e)) => return Err(WtError::io(&p, e)),
                Err(fs::TryLockError::WouldBlock) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(WtError::io(
                            &p,
                            std::io::Error::new(
                                std::io::ErrorKind::WouldBlock,
                                "shelves lock contention: timed out",
                            ),
                        ));
                    }
                    std::thread::sleep(left.min(Duration::from_millis(ms)));
                    ms = (ms * 2).min(100);
                }
            }
        }
        let lock = ShelvesLock(f);
        directory(&self.shelves_dir())?;
        Ok(lock)
    }
    /// Enumerate validated published shelves.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::list_shelves;
    /// ```
    pub fn list_shelves(&self) -> WtResult<Vec<ShelfManifest>> {
        let _lock = self.acquire_shelves_lock()?;
        let mut out = vec![];
        for e in fs::read_dir(self.shelves_dir()).map_err(|e| WtError::io(self.shelves_dir(), e))? {
            let e = e.map_err(|e| WtError::io(self.shelves_dir(), e))?;
            let name = e
                .file_name()
                .into_string()
                .map_err(|_| invalid("non-UTF-8 shelf ID"))?;
            if !name.starts_with(".staging-") {
                out.push(self.read_manifest(&name)?);
            }
        }
        Ok(out)
    }
    /// Read and validate metadata and every private payload before destination access.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::read_manifest;
    /// ```
    pub fn read_manifest(&self, shelf_id: &str) -> WtResult<ShelfManifest> {
        id(shelf_id)?;
        for p in [
            self.common_dir.join("vwt"),
            self.shelves_dir(),
            self.shelves_dir().join(shelf_id),
        ] {
            check(&p, true)?;
        }
        let dir = self.shelves_dir().join(shelf_id);
        let m: ShelfManifest =
            serde_json::from_slice(&read(&dir.join("manifest.json"))?).map_err(invalid)?;
        if m.schema != SHELF_SCHEMA_VERSION
            || m.shelf_id != shelf_id
            || !matches!(m.base_oid.len(), 40 | 64)
            || m.base_oid.bytes().all(|b| b == b'0')
            || !m
                .base_oid
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("invalid shelf manifest"));
        }
        check(&dir.join("blobs"), true)?;
        for layer in [&m.staged_entries, &m.working_entries, &m.untracked_entries] {
            let mut seen = std::collections::BTreeSet::new();
            for e in layer {
                relative(&e.path)?;
                if !seen.insert(&e.path) {
                    return Err(invalid("duplicate layer path"));
                }
                blob(&dir, &e.entry)?;
            }
        }
        for (path, layers) in &m.partial_layers {
            if !m.working_entries.iter().any(|e| &e.path == path) {
                return Err(invalid("orphan partial layers"));
            }
            layers.verify(&dir)?;
        }
        Ok(m)
    }
    /// Remove a shelf and its expected GC pin under one store lease.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::drop_shelf;
    /// ```
    pub fn drop_shelf(&self, repo: &RepoContext, shelf_id: &str) -> WtResult<()> {
        let _lock = self.acquire_shelves_lock()?;
        self.drop_shelf_locked(repo, shelf_id)
    }
    pub(super) fn drop_shelf_locked(&self, repo: &RepoContext, shelf_id: &str) -> WtResult<()> {
        if repo.git_common_dir != self.common_dir {
            return Err(invalid("different repository"));
        }
        let m = self.read_manifest(shelf_id)?;
        checked(
            &self.common_dir,
            None,
            None,
            &[
                &format!("--git-dir={}", self.common_dir.display()),
                "update-ref",
                "--no-deref",
                "-d",
                &format!("refs/vwt/shelf/{shelf_id}"),
                &m.base_oid,
            ],
        )?;
        crate::ops_trash::remove_tree_nofollow(&self.shelves_dir().join(shelf_id))?;
        sync_dir(&self.shelves_dir())
    }
}
pub(super) struct OwnedGcPin {
    common_dir: PathBuf,
    refname: String,
    expected_oid: String,
    disarmed: bool,
}
impl OwnedGcPin {
    pub(super) fn disarm(&mut self) {
        self.disarmed = true;
    }
}
impl Drop for OwnedGcPin {
    fn drop(&mut self) {
        if !self.disarmed {
            let _ = checked(
                &self.common_dir,
                None,
                None,
                &[
                    &format!("--git-dir={}", self.common_dir.display()),
                    "update-ref",
                    "--no-deref",
                    "-d",
                    &self.refname,
                    &self.expected_oid,
                ],
            );
        }
    }
}
pub(super) fn create_owned_gc_pin(
    common_dir: &Path,
    shelf_id: &str,
    base_oid: &str,
) -> WtResult<OwnedGcPin> {
    id(shelf_id)?;
    let refname = format!("refs/vwt/shelf/{shelf_id}");
    checked(
        common_dir,
        None,
        None,
        &[
            &format!("--git-dir={}", common_dir.display()),
            "update-ref",
            "--no-deref",
            &refname,
            base_oid,
            "",
        ],
    )?;
    Ok(OwnedGcPin {
        common_dir: common_dir.into(),
        refname,
        expected_oid: base_oid.into(),
        disarmed: false,
    })
}
pub(super) fn create_or_adopt_matching_gc_pin(
    common: &Path,
    shelves: &Path,
    sid: &str,
    base: &str,
) -> WtResult<OwnedGcPin> {
    match create_owned_gc_pin(common, sid, base) {
        Ok(pin) => Ok(pin),
        Err(_e) if matching_orphan(common, shelves, sid, base)? => Ok(OwnedGcPin {
            common_dir: common.into(),
            refname: format!("refs/vwt/shelf/{sid}"),
            expected_oid: base.into(),
            disarmed: false,
        }),
        Err(e) => Err(e),
    }
}
fn matching_orphan(common: &Path, shelves: &Path, sid: &str, base: &str) -> WtResult<bool> {
    id(sid)?;
    let out = git(
        common,
        None,
        None,
        &[
            &format!("--git-dir={}", common.display()),
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/vwt/shelf/{sid}"),
        ],
    )?;
    Ok(!shelves.join(sid).exists() && out.success && line(&out.stdout)? == base)
}
pub(super) fn clear_matching_orphan_pin(
    common: &Path,
    shelves: &Path,
    sid: &str,
    base: &str,
) -> WtResult<()> {
    if matching_orphan(common, shelves, sid, base)? {
        checked(
            common,
            None,
            None,
            &[
                &format!("--git-dir={}", common.display()),
                "update-ref",
                "--no-deref",
                "-d",
                &format!("refs/vwt/shelf/{sid}"),
                base,
            ],
        )?;
    }
    Ok(())
}
#[test]
fn p1a_unit_colliding_gc_pin_ref_is_preserved() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let g = |a: &[&str]| checked(root, None, None, a).unwrap();
    g(&["init", "-qb", "main"]);
    g(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@e",
        "commit",
        "--allow-empty",
        "-qm",
        "a",
    ]);
    let a = head(root).unwrap();
    g(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@e",
        "commit",
        "--allow-empty",
        "-qm",
        "b",
    ]);
    let b = head(root).unwrap();
    g(&["update-ref", "refs/vwt/shelf/shelf-collision", &a]);
    assert!(create_owned_gc_pin(&root.join(".git"), "shelf-collision", &b).is_err());
    assert_eq!(
        line(&g(&["rev-parse", "refs/vwt/shelf/shelf-collision"])).unwrap(),
        a
    );
}

/// Rename a shelf by its one-based number or ID.
/// ```
/// let _ = vibe_wt::shelf::rename_shelf;
/// ```
pub fn rename_shelf(
    worktree_root: &Path,
    shelf_id: &str,
    new_title: &str,
) -> WtResult<ShelfManifest> {
    let (repo, root) = selected_context(worktree_root)?;
    ShelfStore::new(&repo.git_common_dir).rename_shelf(&root, shelf_id, new_title)
}
impl ShelfStore {
    /// Atomically replace just the title under the worktree and shelf locks.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::rename_shelf;
    /// ```
    pub fn rename_shelf(
        &self,
        worktree_root: &Path,
        shelf_id: &str,
        new_title: &str,
    ) -> WtResult<ShelfManifest> {
        let title = new_title.trim();
        if title.is_empty() || title.chars().count() > 160 {
            return Err(invalid("expected a title of 1–160 characters"));
        }
        let (repo, root) = selected_context(worktree_root)?;
        if repo.git_common_dir != self.common_dir {
            return Err(invalid("different repository"));
        }
        let _lease = acquire_mutation_lease_guard(&self.common_dir, &root, "retry shelf rename")?;
        let _lock = self.acquire_shelves_lock()?;
        let id = resolve_shelf_selector(&self.common_dir, shelf_id)?;
        let mut m = self.read_manifest(&id)?;
        m.title = Some(title.into());
        save_residual(self, &m)?;
        Ok(m)
    }
}
