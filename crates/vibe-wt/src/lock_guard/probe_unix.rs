//! Platform process observations; no recursive filesystem enumeration.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
#[cfg(target_os = "linux")]
pub(super) fn identity(pid: u32) -> io::Result<(u64, u32, i64, String)> {
    let raw = fs::read(format!("/proc/{pid}/stat"))?;
    let text = String::from_utf8_lossy(&raw);
    let invalid = || io::Error::other("invalid proc stat");
    let (left, rest) = text.rsplit_once(") ").ok_or_else(invalid)?;
    let (_, comm) = left.split_once('(').ok_or_else(invalid)?;
    let fields: Vec<_> = rest.split_ascii_whitespace().take(20).collect();
    Ok((
        fields
            .get(19)
            .and_then(|s| s.parse().ok())
            .ok_or_else(invalid)?,
        fields
            .get(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(invalid)?,
        fields
            .get(4)
            .and_then(|s| s.parse().ok())
            .ok_or_else(invalid)?,
        comm.to_string(),
    ))
}
#[cfg(target_os = "linux")]
#[allow(unsafe_code, reason = "Read-only scalar UID query")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "geteuid takes no arguments or pointers."
)]
fn effective_uid() -> libc::uid_t {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}
#[cfg(target_os = "linux")]
pub(super) fn scan(
    roots: &[PathBuf],
    files: &[PathBuf],
    end: Instant,
    r: &mut Inspection,
    scope: ScanScope,
) {
    use std::os::unix::fs::MetadataExt;
    let uid = effective_uid();
    let Ok((_, parent, tty, _)) = identity(std::process::id()) else {
        r.problem("cannot read caller identity");
        return;
    };
    let Ok(procs) = fs::read_dir("/proc") else {
        r.coverage = Coverage::Unavailable;
        r.problem("mount procfs and retry");
        return;
    };
    for (count, item) in procs.enumerate() {
        if count > 32768 || Instant::now() >= end {
            r.problem("process scan budget exhausted");
            break;
        }
        let Ok(item) = item else {
            r.problem("error enumerating procfs");
            continue;
        };
        let Some(pid) = item
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == std::process::id() {
            continue;
        }
        let observed = || -> io::Result<Option<Holder>> {
            let base = item.path();
            if scope == ScanScope::CurrentUser && fs::metadata(&base)?.uid() != uid {
                return Ok(None);
            }
            let (start, _, t, comm) = identity(pid)?;
            let matches =
                |p: &Path| roots.iter().any(|rt| p.starts_with(rt)) || files.iter().any(|f| p == f);
            let cwd = fs::read_link(base.join("cwd"));
            let mut found = None;
            match cwd {
                Ok(p) if matches(&p) => found = Some(p),
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            if found.is_none() {
                for (i, fd) in fs::read_dir(base.join("fd"))?.enumerate() {
                    if i >= 2048 || Instant::now() >= end {
                        return Err(io::Error::other("fd inspection budget exhausted"));
                    }
                    match fs::read_link(fd?.path()) {
                        Ok(p) if matches(&p) => {
                            found = Some(p);
                            break;
                        }
                        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                        _ => {}
                    }
                }
            }
            if let Some(evidence) = found {
                if identity(pid)?.0 != start {
                    return Err(io::Error::other("process changed during scan"));
                }
                Ok(Some(Holder {
                    pid,
                    start_time: start,
                    comm,
                    evidence,
                    protected: pid <= 1 || parent == pid || (tty != 0 && tty == t),
                }))
            } else {
                Ok(None)
            }
        };
        match observed() {
            Ok(Some(h)) => r.holders.push(h),
            Err(e) if e.kind() != io::ErrorKind::NotFound => r.problem(format!(
                "PID {pid}: {e}; close other sessions or verify access"
            )),
            _ => {}
        }
    }
}
#[cfg(target_os = "macos")]
pub(super) fn scan(roots: &[PathBuf], files: &[PathBuf], end: Instant, r: &mut Inspection) {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    // Query cwd records globally, then concrete file operands. Do not descend into directory trees.
    for cwd_only in [true, false] {
        let mut cmd = Command::new("/usr/sbin/lsof");
        cmd.args(["-nP", "-Fpcn", "-w"]);
        if cwd_only {
            cmd.args(["-d", "cwd"]);
        } else if files.is_empty() {
            continue;
        } else {
            cmd.arg("--").args(files);
        }
        let Ok(mut child) = cmd
            .current_dir("/")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
        else {
            r.coverage = Coverage::Unavailable;
            r.problem("install lsof and retry");
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            r.problem("cannot read lsof");
            return;
        };
        let reader = std::thread::spawn(move || {
            let mut b = Vec::new();
            stdout
                .take(4 * 1024 * 1024 + 1)
                .read_to_end(&mut b)
                .map(|_| b)
        });
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        let Ok(Ok(bytes)) = reader.join() else {
            r.problem("cannot read lsof observations");
            return;
        };
        if bytes.len() > 4 * 1024 * 1024
            || !status.is_some_and(|s| {
                s.success() || (!cwd_only && s.code() == Some(1) && bytes.is_empty())
            })
        {
            r.problem("lsof timed out or failed; verify access");
            return;
        }
        let mut pid = 0;
        let mut comm = String::new();
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Some(s) = line.strip_prefix('p') {
                pid = s.parse().unwrap_or(0);
                comm.clear();
            } else if let Some(s) = line.strip_prefix('c') {
                comm = s.into();
            } else if let Some(s) = line.strip_prefix('n') {
                let p = PathBuf::from(s);
                if pid > 0
                    && pid != std::process::id()
                    && (roots.iter().any(|rt| p.starts_with(rt)) || files.contains(&p))
                {
                    let (Ok((start, _, tty)), Ok((_, parent, mytty))) =
                        (mac_identity(pid), mac_identity(std::process::id()))
                    else {
                        r.problem("could not verify holder identity");
                        continue;
                    };
                    r.holders.push(Holder {
                        pid,
                        start_time: start,
                        comm: comm.clone(),
                        evidence: p,
                        protected: pid <= 1 || pid == parent || (tty != u32::MAX && tty == mytty),
                    });
                }
            }
        }
    }
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) fn scan(_: &[PathBuf], _: &[PathBuf], _: Instant, r: &mut Inspection) {
    r.coverage = Coverage::Unavailable;
    r.problem("no supported process probe");
}

#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "libproc writes a fixed size BSD process information record"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "libproc fills exactly one BSD information record; short results are rejected."
)]
pub(super) fn mac_identity(pid: u32) -> io::Result<(u64, u32, u32)> {
    let mut b = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let len = size_of::<libc::proc_bsdinfo>() as i32;
    let n = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            b.as_mut_ptr().cast(),
            len,
        )
    };
    if n != len {
        return Err(io::Error::last_os_error());
    }
    let b = unsafe { b.assume_init() };
    Ok((
        b.pbi_start_tvsec * 1000000 + b.pbi_start_tvusec,
        b.pbi_ppid,
        b.e_tdev,
    ))
}
