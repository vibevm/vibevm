//! Verified deferred disposal ledger. Only direct children named by validated records are eligible.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::{lock_guard::refused, ops_promote::journal};
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Record {
    pub(super) id: String,
    pub(super) source: PathBuf,
    pub(super) identity: (u64, u64),
    pub(super) phase: String,
    pub(super) logical: u64,
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) record_schema: u8,
    #[serde(default)]
    pub(super) awaiting_git_detach: bool,
    #[serde(default)]
    pub(super) sibling_parent_trash: bool,
    #[serde(default)]
    pub(super) created_at_ms: u64,
    #[serde(default)]
    pub(super) retain_until_ms: Option<u64>,
    #[serde(default)]
    pub(super) branch: Option<String>,
    #[serde(default)]
    pub(super) head_oid: Option<String>,
    #[serde(default)]
    pub(super) slot: Option<u32>,
    #[serde(default)]
    pub(super) evicted_cache_dirs: Vec<String>,
    #[serde(default)]
    pub(super) evicted_cache_dirs_total: usize,
    #[serde(default)]
    pub(super) evicted_symlinks: Vec<EvictedSymlinkRecord>,
    #[serde(default)]
    pub(super) evicted_symlinks_total: usize,
    #[serde(default)]
    pub(super) evicted_cache_bytes: u64,
    #[serde(default)]
    pub(super) preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub(super) preserved_outside_git_total: usize,
    #[serde(default)]
    pub(super) eviction_warning: Option<String>,
}
pub(super) fn dir_identity(p: &Path) -> WtResult<(u64, u64)> {
    let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
    if !m.is_dir() || is_symlink_or_junction(&m) {
        return Err(refused(p, "expected an ordinary payload directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((m.dev(), m.ino()))
    }
    #[cfg(windows)]
    {
        windows_identity(p, true).map(|(a, b, _)| (a, b))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(refused(p, "directory identity unavailable"))
    }
}
pub(crate) fn file_identity_nofollow(p: &Path) -> WtResult<(u64, u64, u64)> {
    let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
    if !m.is_file() || is_symlink_or_junction(&m) {
        return Err(refused(p, "not a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((m.dev(), m.ino(), m.len()))
    }
    #[cfg(windows)]
    {
        windows_identity(p, false)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(refused(p, "file identity unavailable"))
    }
}
pub(super) fn handle_identity(f: &File, p: &Path) -> WtResult<(u64, u64, u64)> {
    let m = f.metadata().map_err(|e| WtError::io(p, e))?;
    if !m.is_file() || is_symlink_or_junction(&m) {
        return Err(refused(p, "not a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((m.dev(), m.ino(), m.len()))
    }
    #[cfg(windows)]
    {
        windows_handle(f, p, Some(false))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(refused(p, "file identity unavailable"))
    }
}
pub(crate) fn read_verified_regular_nofollow(
    p: &Path,
    expected_id: (u64, u64, u64),
) -> WtResult<Vec<u8>> {
    use std::io::Read;
    let mut f = open_regular_nofollow(p, false, None)?;
    if handle_identity(&f, p)? != expected_id {
        return Err(refused(p, "file identity changed"));
    }
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| WtError::io(p, e))?;
    Ok(buf)
}
#[cfg(windows)]
fn windows_identity(p: &Path, dir: bool) -> WtResult<(u64, u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(p)
        .map_err(|e| WtError::io(p, e))?;
    windows_handle(&f, p, Some(dir))
}
#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Windows file identity is read from an open no-follow handle via GetFileInformationByHandle."
)]
pub(super) fn windows_handle(f: &File, p: &Path, dir: Option<bool>) -> WtResult<(u64, u64, u64)> {
    use std::{mem::MaybeUninit, os::windows::io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let m = f.metadata().map_err(|e| WtError::io(p, e))?;
    if match dir {
        Some(d) => m.is_dir() != d || is_symlink_or_junction(&m),
        None => !m.is_symlink(),
    } {
        return Err(refused(p, "changed file type"));
    }
    let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    #[allow(
        unsafe_code,
        reason = "kernel initializes the information buffer on success for this live handle"
    )]
    let i = unsafe {
        if GetFileInformationByHandle(f.as_raw_handle(), info.as_mut_ptr()) == 0 {
            return Err(WtError::io(p, io::Error::last_os_error()));
        }
        info.assume_init()
    };
    Ok((
        i.dwVolumeSerialNumber.into(),
        (u64::from(i.nFileIndexHigh) << 32) | u64::from(i.nFileIndexLow),
        (u64::from(i.nFileSizeHigh) << 32) | u64::from(i.nFileSizeLow),
    ))
}
pub(super) fn record_path(common: &Path, id: &str) -> PathBuf {
    trash_root(common).join("ledger").join(format!("{id}.json"))
}
pub(super) fn id(path: &Path) -> WtResult<&str> {
    path.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .ok_or_else(|| refused(path, "invalid payload identifier"))
}
pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub(super) fn preflight_record_budget(p: &Path, r: &Record) -> WtResult<()> {
    let mut worst = r.clone();
    worst.error = Some("\0".repeat(1024));
    worst.eviction_warning = Some("\0".repeat(256));
    worst.phase = "draining".into();
    worst.logical = u64::MAX;
    worst.evicted_cache_bytes = u64::MAX;
    worst.evicted_cache_dirs_total = usize::MAX;
    worst.evicted_symlinks_total = usize::MAX;
    worst.preserved_outside_git_total = usize::MAX;
    if encode(p, &worst)?.len() >= 32768 {
        return Err(refused(p, "ledger fixed fields too large"));
    }
    Ok(())
}
fn encode(p: &Path, r: &Record) -> WtResult<Vec<u8>> {
    serde_json::to_vec_pretty(r).map_err(|e| refused(p, e.to_string()))
}
pub(super) fn save_bounded_record(p: &Path, r: &mut Record) -> WtResult<()> {
    for (text, max) in [(&mut r.error, 1024), (&mut r.eviction_warning, 256)] {
        if let Some(s) = text {
            s.truncate(s.floor_char_boundary(max))
        }
    }
    loop {
        let data = encode(p, r)?;
        if data.len() < 32768 {
            return journal::save(p, &data);
        }
        if !r.preserved_outside_git.is_empty() {
            r.preserved_outside_git
                .truncate(r.preserved_outside_git.len() / 2)
        } else if !r.evicted_cache_dirs.is_empty() {
            r.evicted_cache_dirs
                .truncate(r.evicted_cache_dirs.len() / 2)
        } else if !r.evicted_symlinks.is_empty() {
            r.evicted_symlinks.truncate(r.evicted_symlinks.len() / 2)
        } else {
            return Err(refused(p, "ledger record too large"));
        }
    }
}
pub(super) fn load(p: &Path) -> WtResult<Record> {
    if file_identity_nofollow(p)?.2 > 65536 {
        return Err(refused(p, "oversized record"));
    }
    let r: Record = journal::load(p)?.ok_or_else(|| refused(p, "missing record"))?;
    if p.file_stem() != Some(r.id.as_ref()) || id(Path::new(&r.id))? != r.id {
        return Err(refused(p, "id mismatch"));
    }
    Ok(r)
}
pub(super) fn records(common: &Path) -> WtResult<Vec<Record>> {
    let dir = trash_root(common).join("ledger");
    for ancestor in [common.join("vwt"), trash_root(common), dir.clone()] {
        match fs::symlink_metadata(&ancestor) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(WtError::io(&ancestor, e)),
            Ok(m) if !m.is_dir() || is_symlink_or_junction(&m) => {
                return Err(refused(&ancestor, "linked or invalid ledger path"));
            }
            _ => {}
        }
    }
    let mut rows = vec![];
    for ent in fs::read_dir(&dir).map_err(|e| WtError::io(&dir, e))? {
        let ent = ent.map_err(|e| WtError::io(&dir, e))?;
        let p = ent.path();
        if p.extension() != Some(std::ffi::OsStr::new("json")) {
            continue;
        }
        let m = fs::symlink_metadata(&p).map_err(|e| WtError::io(&p, e))?;
        if !m.is_file() || m.len() > 65536 || is_symlink_or_junction(&m) {
            return Err(refused(&p, "invalid ledger entry"));
        }
        let r: Record = journal::load(&p)?.ok_or_else(|| refused(&p, "disappearing record"))?;
        if id(Path::new(&r.id))? != r.id || record_path(common, &r.id) != p {
            return Err(refused(&p, "ledger identifier mismatch"));
        }
        rows.push(r);
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(rows)
}
/// Inspect ledger entries without creating directories, locks, or visiting payloads.
/// ```
/// let t=tempfile::tempdir()?;
/// assert_eq!(vibe_wt::ops_trash::trash_status(t.path())?,serde_json::json!([]));
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
pub fn trash_status(common: &Path) -> WtResult<serde_json::Value> {
    let mut rows = records(common)?
        .into_iter()
        .map(|r| serde_json::json!(r))
        .collect();
    super::rollback::append_rollback_status_rows(common, &mut rows)?;
    Ok(serde_json::Value::Array(rows))
}
/// Drain only recorded, ready payloads. A dry run is read-only. Free-space change may be unknown.
/// ```
/// let t=tempfile::tempdir()?;
/// let r=vibe_wt::ops_trash::trash_empty(t.path(),false,true)?;
/// assert_eq!(r["dry_run"],true);
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
pub fn trash_empty(common: &Path, wait: bool, dry_run: bool) -> WtResult<serde_json::Value> {
    if dry_run {
        let mut entries = records(common)?
            .into_iter()
            .filter(eligible)
            .map(|r| serde_json::json!(r))
            .collect();
        super::rollback::append_rollback_status_rows(common, &mut entries)?;
        return Ok(serde_json::json!({"dry_run":true,"entries":entries}));
    }
    let Some(_lock) = acquire_trash_lock(&trash_lock_path(common), wait)? else {
        return Ok(serde_json::json!({"already_running":true}));
    };
    let mut report = drain(common, wait, true)?;
    if report["already_running"] != true {
        super::rollback::drain_into_report(common, &mut report);
    }
    Ok(report)
}
fn eligible(r: &Record) -> bool {
    matches!(r.phase.as_str(), "ready" | "draining" | "blocked")
}
/// Recover interrupted non-deferred staging after a grace period.
/// ```
/// let _recover=vibe_wt::ops_trash::recover_crashed_staged_trash;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn recover_crashed_staged_trash(common: &Path, min_age_ms: u64) -> WtResult<usize> {
    let _lock = acquire_trash_lock(&trash_lock_path(common), true)?;
    recover_crashed_staged_locked(common, min_age_ms)
}
fn recoverable(r: &Record, age: u64) -> bool {
    r.phase == "staged"
        && r.record_schema == 1
        && !r.awaiting_git_detach
        && now_ms().saturating_sub(r.created_at_ms) >= age
}
fn recover_crashed_staged_locked(common: &Path, age: u64) -> WtResult<usize> {
    let mut n = 0;
    for r in records(common)? {
        if recoverable(&r, age) && recover_one(common, &r.id, age)? {
            n += 1
        }
    }
    Ok(n)
}
pub(super) fn recover_one(common: &Path, key: &str, age: u64) -> WtResult<bool> {
    let p = record_path(common, key);
    let lock = p.with_extension("stage.lock");
    let Some(_guard) = stage_lease(&lock, false)? else {
        return Ok(false);
    };
    let mut r = load(&p)?;
    if !recoverable(&r, age) {
        unlink(&lock)?;
        return Ok(false);
    }
    let payload = derived_payload(common, &r)?;
    match fs::symlink_metadata(&payload) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(WtError::io(&payload, e)),
        Ok(_) => validate_staged_payload(common, &r)?,
    };
    let src = &r.source;
    match fs::symlink_metadata(src) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(WtError::io(src, e)),
        Ok(m) if m.is_dir() && !is_symlink_or_junction(&m) => {
            if dir_identity(src)? == r.identity
                || fs::read_dir(src)
                    .map_err(|e| WtError::io(src, e))?
                    .next()
                    .is_some()
            {
                return Ok(false);
            }
        }
        Ok(_) => return Ok(false),
    }
    r.phase = "ready".into();
    save_bounded_record(&p, &mut r)?;
    unlink(&lock)?;
    Ok(true)
}
pub(super) fn drain(common: &Path, wait: bool, explicit: bool) -> WtResult<serde_json::Value> {
    let due = |r: &Record| explicit || r.retain_until_ms.is_none_or(|t| now_ms() >= t);
    let mut vol_paths = std::collections::BTreeMap::new();
    let mut add = |path: PathBuf| -> WtResult<()> {
        let v = vibe_reflink::volume_id(&path).map_err(|e| refused(&path, e.to_string()))?;
        vol_paths.entry(v.raw()).or_insert(path);
        Ok(())
    };
    add(common.into())?;
    let rows = records(common)?;
    for r in &rows {
        if r.sibling_parent_trash && due(r) && (eligible(r) || (!explicit && recoverable(r, 5000)))
        {
            let root = sibling_root(&r.source)?;
            dir_identity(&root)?;
            add(root)?;
        }
    }
    let mut guards = Vec::new();
    for rep in vol_paths.values() {
        let Some(g) = super::volume::acquire(rep, wait)? else {
            return Ok(serde_json::json!({"already_running":true}));
        };
        guards.push(g)
    }
    if !explicit {
        recover_crashed_staged_locked(common, 5000)?;
    }
    let _priority = super::background::Priority::lower();
    let mut delta = Some(0i128);
    let mut logical = 0u64;
    let mut done = 0usize;
    let mut blocked = 0;
    let mut local = false;
    for mut r in records(common)? {
        if !eligible(&r) || !due(&r) || !vol_paths.contains_key(&r.identity.0) {
            continue;
        }
        let p = record_path(common, &r.id);
        let result = (|| {
            let payload = validate_staged_payload(common, &r)?;
            let before = (!r.sibling_parent_trash).then(|| free(common)).flatten();
            r.phase = "draining".into();
            save_bounded_record(&p, &mut r)?;
            let mut bytes = 0;
            let res = dispose_subtree(&payload, r.identity.0, &mut bytes);
            if !r.sibling_parent_trash {
                local = true;
                delta = delta
                    .zip(before.zip(free(common)))
                    .map(|(sum, (a, b))| sum + i128::from(b) - i128::from(a));
            }
            logical = logical.saturating_add(bytes);
            r.logical = r.logical.saturating_add(bytes);
            res?;
            if r.sibling_parent_trash {
                unlink(&payload.with_file_name("owner.json"))?;
                let container = payload
                    .parent()
                    .ok_or_else(|| refused(&payload, "missing container"))?;
                fs::remove_dir(container).map_err(|e| WtError::io(container, e))?;
            }
            Ok::<_, WtError>(())
        })();
        match result {
            Ok(()) => {
                r.phase = "done".into();
                r.error = None;
                done += 1
            }
            Err(e) => {
                r.phase = "blocked".into();
                r.error = Some(e.to_string());
                blocked += 1
            }
        }
        save_bounded_record(&p, &mut r)?;
    }
    let delta = delta.filter(|_| local);
    Ok(
        serde_json::json!({"removed_entries":done,"blocked_entries":blocked,"logical_deleted_bytes":logical,"observed_free_space_delta":delta.and_then(|n|i64::try_from(n).ok())}),
    )
}
pub(super) fn dispose_subtree(p: &Path, volume: u64, bytes: &mut u64) -> WtResult<()> {
    let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
    if is_symlink_or_junction(&m) {
        return nofollow::unlink_symlink_or_junction(p);
    }
    if !m.is_dir() {
        let vol = vibe_reflink::volume_id(p).map_err(|e| refused(p, e.to_string()))?;
        if vol.raw() != volume {
            return Err(refused(p, "mounted file"));
        }
        fs::remove_file(p).map_err(|e| WtError::io(p, e))?;
        *bytes = bytes.saturating_add(m.len());
        return Ok(());
    }
    let expected = dir_identity(p)?;
    if expected.0 != volume {
        return Err(refused(p, "mounted subtree"));
    }
    for ent in fs::read_dir(p).map_err(|e| WtError::io(p, e))? {
        if dir_identity(p)? != expected {
            return Err(refused(p, "directory identity changed"));
        }
        dispose_subtree(&ent.map_err(|e| WtError::io(p, e))?.path(), volume, bytes)?;
        std::thread::yield_now();
    }
    if dir_identity(p)? != expected {
        return Err(refused(p, "directory identity changed"));
    }
    fs::remove_dir(p).map_err(|e| WtError::io(p, e))
}
#[cfg(unix)]
#[allow(unsafe_code, reason = "read-only statvfs on live NUL-terminated path")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "statvfs fills an owned buffer for the observed path; its result is used only for telemetry."
)]
fn free(p: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let p = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    let mut out = std::mem::MaybeUninit::uninit();
    let s = unsafe {
        if libc::statvfs(p.as_ptr(), out.as_mut_ptr()) != 0 {
            return None;
        }
        out.assume_init()
    };
    (s.f_bavail as u64).checked_mul(s.f_frsize as u64)
}
#[cfg(not(unix))]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "statvfs fills an owned buffer for the observed path; its result is used only for telemetry."
)]
fn free(_: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_fields() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("record.json");
        let mut r = Record {
            source: "a".repeat(35000).into(),
            ..Default::default()
        };
        assert!(preflight_record_budget(&p, &r).is_err());
        r.source = "short".into();
        r.phase = "blocked".into();
        r.error = Some("€".repeat(17000));
        r.eviction_warning = r.error.clone();
        r.preserved_outside_git = vec!["\0".repeat(100); 100];
        save_bounded_record(&p, &mut r).unwrap();
        assert!(fs::metadata(p).unwrap().len() < 32768);
        assert!(r.error.unwrap().len() <= 1024);
        assert!(r.eviction_warning.unwrap().len() <= 256);
    }
}

pub(crate) fn inspect_pending_merge_payload_readonly(
    repo: &crate::RepoContext,
    alloc: &crate::SlotAllocator,
    id: &str,
    identity: (u64, u64),
    digest: Option<&str>,
    pre: Option<&str>,
    src: &Path,
    b: Option<&str>,
    expected: &str,
    final_oid: &str,
    slot: Option<u32>,
) -> WtResult<PathBuf> {
    use crate::git::canonicalize_with_parents as canon;
    crate::git::audit::without_preview_writes(|| {
        let c = &repo.git_common_dir;
        restore::parents(src)?;
        let r = load(&restore::ledger_path(c, id)?)?;
        let bad = || refused(src, "cannot prove pending merge payload identity");
        if r.id != id
            || canon(&r.source) != canon(src)
            || r.identity != identity
            || !matches!(r.phase.as_str(), "ready" | "restored")
            || r.branch.as_deref() != b
            || r.head_oid.as_deref() != Some(expected)
            || r.slot != slot
        {
            return Err(bad());
        }
        if verify_staging_payload_absent_nofollow(c, &r)? {
            if !restore::absent(src)
                && dir_identity(src)? == identity
                && crate::ops_remove::gates::verify_ownership_backlink(repo, src).is_ok()
                && repo.git_checked(src, &["rev-parse", "HEAD"])? == final_oid
                && b.is_some_and(|b| {
                    repo.git_checked(src, &["symbolic-ref", "-q", "HEAD"]).ok()
                        == Some(format!("refs/heads/{b}"))
                })
            {
                return Ok(src.into());
            }
            return Err(bad());
        }
        let payload = validate_staged_payload(c, &r)?;
        if r.phase != "ready"
            || restore::snapshot(&payload.join(".git"))?
                .map(|(x, _)| restore::sha256_hex(&x))
                .as_deref()
                != digest
            || !crate::ops_undo::rolled_back(repo, alloc, src, slot, b, pre)?
        {
            return Err(bad());
        }
        if let Some(s) = slot {
            alloc.can_claim_exact_slot_unlocked(repo, src, s)?;
        }
        Ok(payload)
    })
}
