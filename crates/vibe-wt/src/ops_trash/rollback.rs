//! Reversible working-tree and stage-zero index snapshots.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::git::canonicalize_with_parents as canon;
use crate::{RepoContext, git::audit::without_preview_writes};
use RollbackFileKind::*;
use RollbackTrashManifest as Manifest;
use serde_json::Value;
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
#[cfg(windows)]
use std::os::windows::fs::symlink_file as symlink;
/// Exact working-tree leaf state.
/// ```
/// let _ = vibe_wt::ops_trash::RollbackFileKind::Absent;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum RollbackFileKind {
    RegularFile {
        sha256: String,
        executable: bool,
        size_bytes: u64,
    },
    Symlink {
        target: String,
    },
    Absent,
}
/// A leaf and its optional stage-zero index entry (mode is octal-decoded).
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_trash::RollbackFileSnapshot>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollbackFileSnapshot {
    pub rel_path: String,
    pub before_worktree: RollbackFileKind,
    pub before_index_blob: Option<(u32, String)>,
}
/// Published recovery manifest.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_trash::RollbackTrashManifest>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollbackTrashManifest {
    pub schema: u32,
    pub rollback_id: String,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub created_at_ms: u64,
    pub retain_until_ms: Option<u64>,
    pub summary: String,
    pub files: Vec<RollbackFileSnapshot>,
}
fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "rollback".into(),
        reason: reason.to_string(),
    }
}
fn require(ok: bool, why: impl ToString) -> WtResult<()> {
    if ok { Ok(()) } else { Err(invalid(why)) }
}
fn root(c: &Path) -> PathBuf {
    trash_root(c).join("rollbacks")
}
fn read(p: &Path) -> WtResult<Vec<u8>> {
    let mut b = Vec::new();
    at(p, open_regular(p, false, None)?.read_to_end(&mut b))?;
    Ok(b)
}
fn dirs(p: &Path, create: bool) -> WtResult<()> {
    for a in p.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if create && restore::absent(a) {
            fs::create_dir(a).map_err(|e| WtError::io(a, e))?;
        }
        if !restore::absent(a) {
            ledger::dir_identity(a)?;
        }
    }
    Ok(())
}
fn lock(c: &Path) -> WtResult<TrashLockGuard> {
    dirs(&c.join("vwt"), true)?;
    let f = open_regular(&trash_lock_path(c), true, Some(false))?;
    at(c, f.lock())?;
    Ok(TrashLockGuard(f))
}
fn path(root: &Path, rel: &str) -> WtResult<PathBuf> {
    let reserved =
        |s: &str| s.is_empty() || matches!(s, "." | "..") || s.eq_ignore_ascii_case(".git");
    let bad = rel.contains(['\0', '\\', ':']) || Path::new(rel).is_absolute();
    require(
        !bad && !rel.split('/').any(reserved),
        "unsafe relative rollback path",
    )?;
    let p = root.join(rel);
    dirs(p.parent().ok_or_else(|| invalid("missing parent"))?, false)?;
    let directory = fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir());
    require(!directory, "directory leaf")?;
    Ok(p)
}
fn git(c: &Path, wt: &Path, index: Option<&Path>, args: &[&str]) -> WtResult<Vec<u8>> {
    let env = index.map(|p| ("GIT_INDEX_FILE", p.as_os_str()));
    let mut full = vec!["--no-optional-locks", "--literal-pathspecs"];
    full.extend_from_slice(args);
    let audit = crate::git::audit::CommandAuditLog::new(c);
    let out = crate::git::run_git(wt, &full, env.as_slice(), Some(&audit))?;
    require(out.success, String::from_utf8_lossy(&out.stderr))?;
    Ok(out.stdout)
}
fn atomic(p: &Path, bytes: &[u8], _executable: bool) -> WtResult<()> {
    let parent = p.parent().ok_or_else(|| invalid("missing parent"))?;
    dirs(parent, true)?;
    let identity = ledger::dir_identity(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
    tmp.write_all(bytes).map_err(|e| WtError::io(p, e))?;
    #[cfg(unix)]
    {
        let mode = fs::Permissions::from_mode(if _executable { 0o755 } else { 0o644 });
        at(p, tmp.as_file().set_permissions(mode))?;
    }
    tmp.as_file().sync_all().map_err(|e| WtError::io(p, e))?;
    require(ledger::dir_identity(parent)? == identity, "changed parent")?;
    tmp.persist(p).map_err(|e| WtError::io(p, e.error))?;
    journal::sync_dir(parent)
}
fn index_entry(c: &Path, wt: &Path, rel: &str) -> WtResult<Option<(u32, String)>> {
    let bytes = git(c, wt, None, &["ls-files", "--stage", "-z", "--", rel])?;
    let mut entry = None;
    for row in bytes.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let row = std::str::from_utf8(row).map_err(invalid)?;
        let (header, name) = row.split_once('\t').ok_or_else(|| invalid("index"))?;
        let fields = header.split(' ').collect::<Vec<_>>();
        require(fields.len() == 3 && fields[2] == "0", "unmerged index")?;
        require(name == rel && entry.is_none(), "ambiguous index path")?;
        let mode = u32::from_str_radix(fields[0], 8).map_err(invalid)?;
        entry = Some((mode, fields[1].into()));
    }
    Ok(entry)
}
/// Preserve exact bytes before rollback; never performs rollback itself.
/// ```
/// let _ = vibe_wt::ops_trash::stage_rollback_snapshot;
/// ```
pub fn stage_rollback_snapshot(
    c: &Path,
    wt: &Path,
    branch: Option<&str>,
    paths: &[String],
    retention_secs: u64,
) -> WtResult<Manifest> {
    let repo = without_preview_writes(|| RepoContext::discover(wt))?;
    let wt = repo.worktree_root.as_deref().ok_or(invalid("no root"))?;
    require(canon(c) == repo.git_common_dir, "different repository")?;
    let mut files = Vec::new();
    let mut blobs = std::collections::BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for rel in paths {
        let p = path(wt, rel)?;
        require(seen.insert(rel), "duplicate path")?;
        let before_index_blob = without_preview_writes(|| index_entry(c, wt, rel))?;
        let before_worktree = match fs::symlink_metadata(&p) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Absent,
            Err(e) => return Err(WtError::io(&p, e)),
            Ok(m) if m.is_symlink() => Symlink {
                target: at(&p, fs::read_link(&p))?
                    .to_str()
                    .ok_or_else(|| invalid("non-UTF8 symlink target"))?
                    .into(),
            },
            Ok(m) if m.is_file() && !is_symlink_or_junction(&m) => {
                let bytes = read(&p)?;
                let sha256 = restore::sha256_hex(&bytes);
                #[cfg(unix)]
                let executable = m.permissions().mode() & 0o111 != 0;
                #[cfg(not(unix))]
                let executable = false;
                let size_bytes = bytes.len() as u64;
                blobs.insert(sha256.clone(), bytes);
                RegularFile {
                    sha256,
                    executable,
                    size_bytes,
                }
            }
            _ => return Err(invalid("unsupported rollback leaf")),
        };
        files.push(RollbackFileSnapshot {
            rel_path: rel.clone(),
            before_worktree,
            before_index_blob,
        });
    }
    let _lock = lock(c)?;
    let rollback_id = allocate_unique_trash_id(&root(c), "rollback");
    let dir = root(c).join(&rollback_id);
    dirs(&dir.join("blobs"), true)?;
    for (hash, bytes) in blobs {
        atomic(&dir.join("blobs").join(hash), &bytes, false)?;
    }
    let created_at_ms = ledger::now_ms();
    let m = RollbackTrashManifest {
        schema: 1,
        rollback_id,
        worktree_path: wt.into(),
        branch: branch.map(str::to_owned),
        created_at_ms,
        retain_until_ms: (retention_secs != 0)
            .then(|| created_at_ms.saturating_add(retention_secs.saturating_mul(1000))),
        summary: format!("Rollback of {} paths", files.len()),
        files,
    };
    let data = serde_json::to_vec_pretty(&m).map_err(invalid)?;
    atomic(&dir.join("manifest.json"), &data, false)?;
    Ok(m)
}
fn manifest(c: &Path, id: &str) -> WtResult<Manifest> {
    require(ledger::id(Path::new(id))? == id, "invalid rollback ID")?;
    let dir = root(c).join(id);
    dirs(&dir, false)?;
    let m: RollbackTrashManifest =
        serde_json::from_slice(&read(&dir.join("manifest.json"))?).map_err(invalid)?;
    require(m.schema == 1 && m.rollback_id == id, "invalid manifest")?;
    Ok(m)
}
/// List newest first without creating directories or locks.
/// ```
/// let t = tempfile::tempdir().unwrap();
/// assert!(vibe_wt::ops_trash::list_rollback_snapshots(t.path()).unwrap().is_empty());
/// ```
pub fn list_rollback_snapshots(c: &Path) -> WtResult<Vec<Manifest>> {
    let root = root(c);
    dirs(&root, false)?;
    if restore::absent(&root) {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for e in fs::read_dir(&root).map_err(|e| WtError::io(&root, e))? {
        let p = e.map_err(|e| WtError::io(&root, e))?.path();
        out.push(manifest(c, ledger::id(&p)?)?);
    }
    out.sort_by(|a, b| (b.created_at_ms, &b.rollback_id).cmp(&(a.created_at_ms, &a.rollback_id)));
    Ok(out)
}
fn validate_inner(
    c: &Path,
    id: &str,
    expected_worktree: Option<&Path>,
    check_lease: bool,
) -> WtResult<(RollbackTrashManifest, Vec<Vec<u8>>, PathBuf)> {
    let m = manifest(c, id)?;
    dirs(&m.worktree_path, false)?;
    let repo = RepoContext::discover(&m.worktree_path)?;
    require(canon(c) == repo.git_common_dir, "wrong repository")?;
    require(
        repo.worktree_root.as_ref() == Some(&m.worktree_path),
        "wrong worktree",
    )?;
    if let Some(expected) = expected_worktree {
        require(
            m.worktree_path == canon(expected),
            "wrong expected worktree",
        )?;
    }
    if check_lease {
        crate::lease::ensure_unleased_strict_readonly(
            c,
            &m.worktree_path,
            "retry rollback restore",
        )?;
    }
    require(
        git(c, &m.worktree_path, None, &["ls-files", "--unmerged", "-z"])?.is_empty(),
        "unmerged index",
    )?;
    let mut seen = std::collections::BTreeSet::new();
    let mut bytes = Vec::new();
    for f in &m.files {
        path(&m.worktree_path, &f.rel_path)?;
        require(seen.insert(&f.rel_path), "duplicate rollback path")?;
        let b = match &f.before_worktree {
            RegularFile {
                sha256, size_bytes, ..
            } => {
                require(hex(sha256, &[64]), "invalid SHA-256")?;
                let dir = root(c).join(id).join("blobs");
                dirs(&dir, false)?;
                let b = read(&dir.join(sha256))?;
                let valid = restore::sha256_hex(&b) == *sha256 && b.len() as u64 == *size_bytes;
                require(valid, "SHA-256 mismatch")?;
                b
            }
            Symlink { target } if target.is_empty() || target.contains('\0') => {
                return Err(invalid("invalid symlink target"));
            }
            _ => vec![],
        };
        if let Some((mode, oid)) = &f.before_index_blob {
            let valid = matches!(*mode, 0o100644 | 0o100755 | 0o120000) && hex(oid, &[40, 64]);
            require(valid, "invalid index entry")?;
            let args = ["cat-file", "-e", &format!("{oid}^{{blob}}")];
            git(c, &m.worktree_path, None, &args)?;
        }
        bytes.push(b);
    }
    let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &m.worktree_path)?;
    dirs(&admin, false)?;
    Ok((m, bytes, admin))
}
/// Validate without writes or restore and consume only after files and index succeed.
/// ```
/// let _ = vibe_wt::ops_trash::restore_rollback_snapshot;
/// ```
pub fn restore_rollback_snapshot(c: &Path, id: &str, dry_run: bool) -> WtResult<Manifest> {
    restore_inner(c, id, None, dry_run, true, true)
}
pub(crate) fn restore_rollback_snapshot_with_held_lease(
    c: &Path,
    id: &str,
    expected_worktree: &Path,
    dry_run: bool,
) -> WtResult<Manifest> {
    restore_inner(c, id, Some(expected_worktree), dry_run, false, false)
}
fn restore_inner(
    c: &Path,
    id: &str,
    expected_worktree: Option<&Path>,
    dry_run: bool,
    acquire_lease: bool,
    consume_snapshot: bool,
) -> WtResult<Manifest> {
    let (m, bytes, admin) =
        without_preview_writes(|| validate_inner(c, id, expected_worktree, acquire_lease))?;
    if dry_run {
        return Ok(m);
    }
    let _lease = acquire_lease
        .then(|| {
            crate::lease::acquire_mutation_lease_guard(
                c,
                &m.worktree_path,
                "retry rollback restore",
            )
        })
        .transpose()?;
    let _trash = lock(c)?;
    require(manifest(c, id)? == m, "rollback manifest changed")?;
    let index = admin.join("index");
    let lock_path = admin.join("index.lock");
    let mut locked = open_regular(&lock_path, true, Some(true))?;
    let result: WtResult<()> = (|| {
        require(
            git(c, &m.worktree_path, None, &["ls-files", "--unmerged", "-z"])?.is_empty(),
            "unmerged index",
        )?;
        let temp = tempfile::tempdir_in(&admin).map_err(|e| WtError::io(&admin, e))?;
        let replacement = temp.path().join("index");
        let update = |args: &[&str]| git(c, &m.worktree_path, Some(&replacement), args);
        if !restore::absent(&index) {
            atomic(&replacement, &read(&index)?, false)?;
        } else {
            update(&["read-tree", "--empty"])?;
        }
        for f in &m.files {
            match &f.before_index_blob {
                Some((mode, oid)) => {
                    let entry = format!("{mode:o},{oid},{}", f.rel_path);
                    update(&["update-index", "--add", "--cacheinfo", &entry])?;
                }
                None => {
                    update(&["update-index", "--force-remove", "--", &f.rel_path])?;
                }
            }
        }
        at(&lock_path, locked.write_all(&read(&replacement)?))?;
        at(&lock_path, locked.sync_all())?;
        for (f, b) in m.files.iter().zip(&bytes) {
            let p = path(&m.worktree_path, &f.rel_path)?;
            match &f.before_worktree {
                RegularFile { executable, .. } => atomic(&p, b, *executable)?,
                Absent => nofollow::unlink_symlink_or_junction(&p)?,
                Symlink { target } => {
                    let parent = p.parent().ok_or_else(|| invalid("missing parent"))?;
                    dirs(parent, true)?;
                    let tmp = tempfile::tempdir_in(parent).map_err(|e| WtError::io(parent, e))?;
                    let link = tmp.path().join("link");
                    symlink(target, &link).map_err(|e| WtError::io(&link, e))?;
                    fs::rename(&link, &p).map_err(|e| WtError::io(&p, e))?;
                    journal::sync_dir(parent)?;
                }
            }
        }
        fs::rename(&lock_path, &index).map_err(|e| WtError::io(&index, e))?;
        journal::sync_dir(&admin)?;
        if consume_snapshot {
            remove_tree_nofollow(&root(c).join(id))?;
        }
        Ok(())
    })();
    drop(locked);
    if result.is_err() {
        let _ = fs::remove_file(&lock_path);
    }
    result?;
    Ok(m)
}
fn logical_bytes(m: &RollbackTrashManifest) -> u64 {
    m.files
        .iter()
        .map(|f| match &f.before_worktree {
            RegularFile { size_bytes, .. } => *size_bytes,
            Symlink { target } => target.len() as u64,
            Absent => 0,
        })
        .sum()
}
fn rollback_status_row(m: &RollbackTrashManifest) -> Value {
    serde_json::json!({"kind":"rollback","id":m.rollback_id,"phase":"ready","source":m.worktree_path.to_string_lossy(),"branch":m.branch,"logical":logical_bytes(m),"files_count":m.files.len(),"retain_until_ms":m.retain_until_ms})
}
pub(super) fn append_rollback_status_rows(c: &Path, rows: &mut Vec<Value>) -> WtResult<()> {
    rows.extend(list_rollback_snapshots(c)?.iter().map(rollback_status_row));
    Ok(())
}
type DrainTotals = (usize, u64, Vec<String>);
pub(super) fn empty_rollback_snapshots_locked(c: &Path, dry_run: bool) -> WtResult<DrainTotals> {
    let (mut n, mut bytes, mut errors) = (0, 0, Vec::new());
    for m in list_rollback_snapshots(c)? {
        let result = dry_run
            .then_some(())
            .map_or_else(|| remove_tree_nofollow(&root(c).join(&m.rollback_id)), Ok);
        match result {
            Err(e) => errors.push(e.to_string()),
            Ok(()) => {
                n += 1;
                bytes += logical_bytes(&m);
            }
        }
    }
    Ok((n, bytes, errors))
}
/// Explicitly purge snapshots, or count without writes.
/// ```
/// let t = tempfile::tempdir().unwrap();
/// assert_eq!(vibe_wt::ops_trash::empty_rollback_snapshots(t.path(), true).unwrap(), (0, 0));
/// ```
pub fn empty_rollback_snapshots(c: &Path, dry_run: bool) -> WtResult<(usize, u64)> {
    let _guard = if dry_run { None } else { Some(lock(c)?) };
    let (n, b, errors) = empty_rollback_snapshots_locked(c, dry_run)?;
    require(errors.is_empty(), errors.join("; "))?;
    Ok((n, b))
}
fn hex(s: &str, lengths: &[usize]) -> bool {
    lengths.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn drain_into_report(c: &Path, report: &mut Value) {
    let (n, b, errors) =
        empty_rollback_snapshots_locked(c, false).unwrap_or_else(|e| (0, 0, vec![e.to_string()]));
    let additions = serde_json::json!({"removed_entries":n,"logical_deleted_bytes":b,"blocked_entries":errors.len()});
    for (key, add) in additions.as_object().into_iter().flatten() {
        report[key] = (report[key].as_u64().unwrap_or(0) + add.as_u64().unwrap_or(0)).into();
    }
}
fn at<T>(p: &Path, result: io::Result<T>) -> WtResult<T> {
    result.map_err(|e| WtError::io(p, e))
}
