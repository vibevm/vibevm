//! One request per helper. Big-endian u32 lengths precede filter, snapshot and reply.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{quotas, run};
use crate::{Error, Result};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
fn receive(r: &mut impl Read, max: usize) -> Result<Vec<u8>> {
    let mut n = [0; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_be_bytes(n) as usize;
    if n > max {
        return Err(Error::Limit("frame"));
    }
    let mut buf = vec![0; n];
    r.read_exact(&mut buf)?;
    Ok(buf)
}
fn send(w: &mut impl Write, bytes: &[u8]) -> Result<()> {
    let n = u32::try_from(bytes.len()).map_err(|_| Error::Limit("frame"))?;
    w.write_all(&n.to_be_bytes())?;
    w.write_all(bytes)?;
    Ok(())
}
#[cfg(unix)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: setrlimit reads a fully initialized rlimit; only the dedicated worker lowers its resource ceilings"
)]
#[allow(unsafe_code)]
fn bound_memory() -> Result<()> {
    let n = quotas::MEMORY as libc::rlim_t;
    let lim = libc::rlimit {
        rlim_cur: n,
        rlim_max: n,
    };
    for resource in [libc::RLIMIT_DATA, libc::RLIMIT_AS] {
        if unsafe { libc::setrlimit(resource, &lim) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}
#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: owned job handle released by RAII; initialized limits and live child handle used before sending any input"
)]
#[allow(unsafe_code)]
fn bind_job(child: &Child) -> Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let job = OwnedHandle::from_raw_handle(h);
        let mut lim: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        lim.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        lim.ProcessMemoryLimit = quotas::MEMORY;
        if SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            (&lim as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&lim) as u32,
        ) == 0
            || AssignProcessToJobObject(h, child.as_raw_handle()) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(job)
    }
}
/// Run one framed request **only from the dedicated worker process**. On Unix this permanently lowers its memory limits.
/// ```no_run
/// jsonslug::run_eval_worker_stdio()?;
/// # Ok::<(),jsonslug::JsonslugError>(())
/// ```
pub fn run_eval_worker_stdio() -> Result<()> {
    #[cfg(unix)]
    bound_memory()?;
    let mut r = std::io::stdin().lock();
    let code = receive(&mut r, quotas::FILTER)?;
    let input = receive(&mut r, quotas::INPUT)?;
    // The parent keeps the request pipe open until it has read the complete reply.
    // Losing the supervisor must stop even a filter which never yields a value.
    drop(r);
    std::thread::Builder::new()
        .name("eval-disconnect".into())
        .spawn(|| {
            let mut byte = [0];
            let _ = std::io::stdin().lock().read(&mut byte);
            std::process::exit(1);
        })?;
    let result = run::evaluate(
        std::str::from_utf8(&code).map_err(|_| Error::Invalid("filter encoding"))?,
        &input,
    );
    let mut w = std::io::stdout().lock();
    let (status, bytes) = match result {
        Ok(b) => (0, b),
        Err(Error::Limit(_)) => (1, vec![]),
        Err(_) => (2, vec![]),
    };
    w.write_all(&[status])?;
    send(&mut w, &bytes)?;
    w.flush()?;
    Ok(())
}
struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub(super) fn request(
    path: &Path,
    filter: &str,
    input: &[u8],
    deadline: Duration,
) -> Result<Vec<u8>> {
    let start = Instant::now();
    let mut child = Reap(
        Command::new(path)
            .arg("__eval-worker")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Error::BoundedEvalUnavailable)?,
    );
    #[cfg(windows)]
    let _job = bind_job(&child.0)?;
    let mut stdin = child.0.stdin.take().ok_or(Error::BoundedEvalUnavailable)?;
    let mut stdout = child.0.stdout.take().ok_or(Error::BoundedEvalUnavailable)?;
    std::thread::scope(|s| {
        let io = s.spawn(|| -> Result<Vec<u8>> {
            send(&mut stdin, filter.as_bytes())?;
            send(&mut stdin, input)?;
            let mut status = [0];
            stdout.read_exact(&mut status)?;
            let bytes = receive(&mut stdout, quotas::OUTPUT)?;
            match status[0] {
                0 => Ok(bytes),
                1 => Err(Error::Limit("worker quota")),
                _ => Err(Error::Invalid("worker rejected expression")),
            }
        });
        let result = loop {
            if start.elapsed() >= deadline {
                break Err(Error::Limit("deadline"));
            }
            if io.is_finished() {
                if let Some(status) = child.0.try_wait()? {
                    break if status.success() {
                        Ok(())
                    } else {
                        Err(Error::Invalid("worker terminated"))
                    };
                }
            }
            std::thread::sleep(Duration::from_millis(2))
        };
        if result.is_err() {
            let _ = child.0.kill();
            let _ = child.0.wait();
        }
        result?;
        io.join()
            .map_err(|_| Error::Invalid("worker transport failed"))?
    })
}
