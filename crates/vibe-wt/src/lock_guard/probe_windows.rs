//! Restart Manager resource inspection. No application shutdown or restart requests.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::{os::windows::ffi::OsStrExt, ptr};
use windows_sys::Win32::{Foundation::ERROR_MORE_DATA, System::RestartManager::*};
struct Session(u32);
impl Drop for Session {
    #[allow(unsafe_code, reason = "release the owned Restart Manager session")]
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "Drop ends the owned Restart Manager session once."
    )]
    fn drop(&mut self) {
        unsafe { RmEndSession(self.0) };
    }
}
#[allow(
    unsafe_code,
    reason = "short-lived read-only Restart Manager session; buffers remain live across synchronous calls"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Restart Manager receives bounded filename and process buffers and never shuts down applications."
)]
fn query(files: &[PathBuf]) -> io::Result<Vec<Holder>> {
    let mut handle = 0;
    let mut key = [0u16; 33];
    // SAFETY: handle and documented 33-WCHAR key buffer are writable.
    let code = unsafe { RmStartSession(&mut handle, 0, key.as_mut_ptr()) };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    let session = Session(handle);
    let wide: Vec<Vec<u16>> = files
        .iter()
        .map(|p| p.as_os_str().encode_wide().chain(Some(0)).collect())
        .collect();
    let names: Vec<_> = wide.iter().map(|s| s.as_ptr()).collect();
    if names.is_empty() {
        return Err(io::Error::other("no concrete files for Restart Manager"));
    }
    // SAFETY: names points to initialized, NUL-terminated strings; unused lists are empty.
    let code = unsafe {
        RmRegisterResources(
            session.0,
            names.len() as u32,
            names.as_ptr(),
            0,
            ptr::null(),
            0,
            ptr::null(),
        )
    };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    let mut rows: Vec<RM_PROCESS_INFO> = vec![];
    for _ in 0..4 {
        let mut needed = 0;
        let mut count = rows.len() as u32;
        let mut reasons = 0;
        // SAFETY: count is the actual buffer length, NULL on the sizing query.
        let rc = unsafe {
            RmGetList(
                session.0,
                &mut needed,
                &mut count,
                if rows.is_empty() {
                    ptr::null_mut()
                } else {
                    rows.as_mut_ptr()
                },
                &mut reasons,
            )
        };
        if rc == ERROR_MORE_DATA && needed <= 4096 {
            rows.resize(needed as usize, RM_PROCESS_INFO::default());
            continue;
        }
        if rc != 0 || reasons != 0 {
            return Err(io::Error::other(format!(
                "Restart Manager status {rc}, reboot reasons {reasons}"
            )));
        }
        return Ok(rows
            .into_iter()
            .take(count as usize)
            .filter(|r| r.Process.dwProcessId != std::process::id())
            .map(|r| {
                let time = r.Process.ProcessStartTime;
                Holder {
                    pid: r.Process.dwProcessId,
                    start_time: (u64::from(time.dwHighDateTime) << 32)
                        | u64::from(time.dwLowDateTime),
                    comm: String::from_utf16_lossy(
                        &r.strAppName[..r
                            .strAppName
                            .iter()
                            .position(|v| *v == 0)
                            .unwrap_or(r.strAppName.len())],
                    ),
                    evidence: PathBuf::from("Restart Manager registered file set"),
                    #[allow(non_upper_case_globals)]
                    protected: matches!(r.ApplicationType, RmCritical | RmService | RmExplorer)
                        || super::identity_windows::protected(r.Process.dwProcessId),
                }
            })
            .collect());
    }
    Err(io::Error::other("unstable holder set"))
}
pub(super) fn scan(_: &[PathBuf], files: &[PathBuf], end: Instant, r: &mut Inspection) {
    // Bound caller latency even if the system service is stalled. One in-flight query per process.
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        r.problem("Restart Manager query already in progress");
        return;
    }
    let files = files.to_vec();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let res = query(&files);
        BUSY.store(false, Ordering::Release);
        let _ = tx.send(res);
    });
    match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        Ok(Ok(rows)) => r.holders.extend(rows),
        Ok(Err(e)) => r.problem(e.to_string()),
        Err(_) => r.problem("Restart Manager deadline exceeded"),
    }
}
