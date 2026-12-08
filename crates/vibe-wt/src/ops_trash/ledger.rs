//! Verified deferred disposal ledger. Only direct children named by validated records are eligible.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::{lock_guard::refused, ops_promote::journal};
#[derive(Serialize, Deserialize)]
struct Record {
    id: String,
    source: PathBuf,
    identity: (u64, u64),
    phase: String,
    logical: u64,
    error: Option<String>,
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Windows directory identity is read from the same open no-follow handle."
)]
fn identity(p: &Path) -> WtResult<(u64, u64)> {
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
        use std::{
            mem::MaybeUninit,
            os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        };
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            GetFileInformationByHandle,
        };
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(p)
            .map_err(|e| WtError::io(p, e))?;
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
        ))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(refused(p, "file identity unavailable"))
    }
}
fn record_path(common: &Path, id: &str) -> PathBuf {
    trash_root(common).join("ledger").join(format!("{id}.json"))
}
fn id(path: &Path) -> WtResult<&str> {
    path.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .ok_or_else(|| refused(path, "invalid payload identifier"))
}
pub(super) fn intent(common: &Path, source: &Path, payload: &Path) -> WtResult<()> {
    let root = trash_root(common);
    journal::dir(&common.join("vwt"))?;
    journal::dir(&root)?;
    journal::dir(&root.join("ledger"))?;
    let id = id(payload)?;
    let p = record_path(common, id);
    if p.try_exists().map_err(|e| WtError::io(&p, e))? {
        return Err(refused(&p, "trash identifier collision"));
    }
    journal::json(
        &p,
        &Record {
            id: id.into(),
            source: source.into(),
            identity: identity(source)?,
            phase: "staged".into(),
            logical: 0,
            error: None,
        },
    )
}
pub(crate) fn ready(common: &Path, payload: &Path) -> WtResult<()> {
    let p = record_path(common, id(payload)?);
    let mut r: Record = journal::load(&p)?.ok_or_else(|| refused(&p, "missing stage evidence"))?;
    if identity(payload)? != r.identity {
        return Err(refused(payload, "trash identity changed"));
    }
    r.phase = "ready".into();
    journal::json(&p, &r)
}
fn records(common: &Path) -> WtResult<Vec<Record>> {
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
    serde_json::to_value(records(common)?).map_err(|e| refused(common, e.to_string()))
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
        return Ok(serde_json::json!({"dry_run":true,"entries":trash_status(common)?}));
    }
    let Some(_lock) = acquire_trash_lock(&trash_lock_path(common), wait)? else {
        return Ok(serde_json::json!({"already_running":true}));
    };
    drain(common, wait)
}
pub(super) fn drain(common: &Path, wait: bool) -> WtResult<serde_json::Value> {
    let Some(_volume) = super::volume::acquire(common, wait)? else {
        return Ok(serde_json::json!({"already_running":true}));
    };
    let _priority = super::background::Priority::lower();
    let before = free(common);
    let mut logical = 0u64;
    let mut done = 0usize;
    let mut blocked = 0;
    for mut r in records(common)? {
        if !matches!(r.phase.as_str(), "ready" | "draining" | "blocked") {
            continue;
        }
        let payload = trash_root(common).join(&r.id);
        let p = record_path(common, &r.id);
        let result = (|| {
            if identity(&payload)? != r.identity {
                return Err(refused(&payload, "replaced trash entry; not removed"));
            }
            r.phase = "draining".into();
            journal::json(&p, &r)?;
            let mut bytes = 0;
            let res = dispose(&payload, r.identity.0, &mut bytes);
            logical = logical.saturating_add(bytes);
            r.logical = r.logical.saturating_add(bytes);
            res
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
        journal::json(&p, &r)?;
    }
    let delta = before
        .zip(free(common))
        .map(|(a, b)| i128::from(b) - i128::from(a));
    Ok(
        serde_json::json!({"removed_entries":done,"blocked_entries":blocked,"logical_deleted_bytes":logical,"observed_free_space_delta":delta.and_then(|n|i64::try_from(n).ok())}),
    )
}
fn dispose(p: &Path, volume: u64, bytes: &mut u64) -> WtResult<()> {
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
    let expected = identity(p)?;
    if expected.0 != volume {
        return Err(refused(p, "mounted subtree"));
    }
    for ent in fs::read_dir(p).map_err(|e| WtError::io(p, e))? {
        if identity(p)? != expected {
            return Err(refused(p, "directory identity changed"));
        }
        dispose(&ent.map_err(|e| WtError::io(p, e))?.path(), volume, bytes)?;
        std::thread::yield_now();
    }
    if identity(p)? != expected {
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
