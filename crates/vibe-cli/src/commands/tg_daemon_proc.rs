//! Serialize registry changes and retain an OS identity handle when force-stopping.
use super::{tg::mock_state_path, tg_daemon::live};
use crate::cli::DaemonMode;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use vibe_registry::spot::daemon::{DaemonStateFile, DaemonTelegramTransport};
fn state_file(root: &Path) -> PathBuf {
    root.join("tg/private/daemon.json")
}
fn state(root: &Path) -> Result<Option<DaemonStateFile>> {
    let p = state_file(root);
    match fs::symlink_metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && m.len() < 16384 => {
            #[cfg(windows)]
            let bytes = vibe_safefs::windows_private_file::read(&p, 16384)?;
            #[cfg(not(windows))]
            let bytes = fs::read(p)?;
            let s: DaemonStateFile =
                serde_json::from_slice(&bytes).context("invalid daemon state")?;
            if s.pid <= 1 || s.pid > i32::MAX as u32 || s.settings_dir != root.canonicalize()? {
                bail!("invalid daemon identity")
            }
            Ok(Some(s))
        }
        _ => bail!("invalid daemon state file"),
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    settings_dir: PathBuf,
    pid: u32,
    port: u16,
    started_unix: i64,
}
fn roots(root: &Path) -> Vec<PathBuf> {
    let mut r = vec![root.to_owned()];
    if mock_state_path().is_none()
        && let Some(home) = vibe_core::settings::settings_dir_from(None, dirs::home_dir())
        && home != root
    {
        r.push(home)
    }
    r
}
fn registry(root: &Path, change: impl FnOnce(&mut Vec<Entry>)) -> Result<Vec<Entry>> {
    let dir = root.join("tg/private");
    fs::create_dir_all(&dir)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("daemon-registry.lock"))?;
    lock.lock()?;
    let path = dir.join("daemon-registry.json");
    let mut entries: Vec<Entry> = match fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e.into()),
    };
    entries.retain(|entry| {
        state(&entry.settings_dir).ok().flatten().is_some_and(|s| {
            s.pid == entry.pid && s.port == entry.port && s.started_unix == entry.started_unix
        })
    });
    change(&mut entries);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&serde_json::to_vec(&entries)?)?;
    tmp.persist(path)?;
    Ok(entries)
}
fn register(root: &Path) -> Result<()> {
    let s = state(root)?.context("missing daemon state")?;
    for r in roots(root) {
        registry(&r, |entries| {
            entries.retain(|e| e.settings_dir != s.settings_dir);
            entries.push(Entry {
                settings_dir: s.settings_dir.clone(),
                pid: s.pid,
                port: s.port,
                started_unix: s.started_unix,
            })
        })?;
    }
    Ok(())
}
pub(super) fn start(root: &Path, mode: DaemonMode) -> Result<DaemonTelegramTransport> {
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    if let Ok(c) = live(&root) {
        register(&root)?;
        return Ok(c);
    }
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(["tg", "daemon", "serve", "--settings-dir"])
        .arg(&root)
        .args(["--confirm-mode", mode.label()])
        .env("VIBE_SETTINGS", &root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut cmd);
    let mut child = cmd.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(c) = live(&root) {
            if let Err(e) = register(&root) {
                if child.id() == c.status()?.pid {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                return Err(e);
            }
            return Ok(c);
        }
        if child.try_wait()?.is_some() {
            bail!("resident Telegram daemon could not start")
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("resident Telegram daemon startup timed out")
        }
        thread::sleep(Duration::from_millis(25))
    }
}
#[cfg(unix)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: pre_exec calls only async-signal-safe setsid with no pointers or retained state (PROP-088#TG-ACCOUNT)"
)]
#[allow(unsafe_code)]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt; // SAFETY: setsid is async-signal-safe and takes no pointers.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
}
#[cfg(windows)]
fn detach(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::*;
    cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW);
}
fn clean_if_unlocked(root: &Path) -> Result<bool> {
    let dir = root.join("tg/private");
    if !state_file(root).exists() {
        return Ok(true);
    }
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("daemon.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(false);
    }
    match fs::remove_file(state_file(root)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(true)
}
pub(super) fn prune(root: &Path) -> Result<()> {
    clean_if_unlocked(root)?;
    for r in roots(root) {
        if r.join("tg/private/daemon-registry.json").exists() {
            registry(&r, |_| {})?;
        }
    }
    Ok(())
}
pub(super) fn stop(root: &Path, force: bool) -> Result<()> {
    if clean_if_unlocked(root)? {
        return prune(root);
    }
    let Some(s) = state(root)? else { return Ok(()) };
    if !force
        && let Ok(c) = live(root)
        && c.shutdown_daemon().is_ok()
    {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if clean_if_unlocked(root)? {
                return prune(root);
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    kill_verified(&s)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    while !clean_if_unlocked(root)? {
        if Instant::now() >= deadline {
            bail!("verified daemon did not exit")
        }
        thread::sleep(Duration::from_millis(20))
    }
    prune(root)
}
pub(super) fn all(root: &Path, force: bool) -> Result<()> {
    let mut targets = vec![root.to_owned()];
    for r in roots(root) {
        if r.join("tg/private/daemon-registry.json").is_file() {
            targets.extend(registry(&r, |_| {})?.into_iter().map(|e| e.settings_dir))
        }
    }
    targets.sort();
    targets.dedup();
    for t in targets {
        stop(&t, force)?
    }
    Ok(())
}
#[cfg(target_os = "linux")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: pidfd_open returns an owned descriptor; signal and poll use that retained descriptor, a null siginfo and one stack-owned pollfd (PROP-088#TG-ACCOUNT)"
)]
#[allow(unsafe_code)]
fn kill_verified(s: &DaemonStateFile) -> Result<()> {
    use std::os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    };
    let pid = i32::try_from(s.pid)?;
    if pid <= 1 {
        bail!("invalid daemon PID")
    } // SAFETY: pidfd pins a process instance; never signal by a reusable number.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 {
        bail!("cannot pin daemon process identity")
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let proc = PathBuf::from(format!("/proc/{pid}"));
    if fs::read_link(proc.join("exe"))? != std::env::current_exe()? {
        bail!("refusing to terminate another executable")
    }
    let bytes = fs::read(proc.join("cmdline"))?;
    let args: Vec<_> = bytes.split(|b| *b == 0).collect();
    if args.get(1..5) != Some(&[&b"tg"[..], b"daemon", b"serve", b"--settings-dir"][..])
        || args.get(5) != Some(&s.settings_dir.as_os_str().as_bytes())
    {
        bail!("refusing to terminate an unrelated process")
    }
    let signal = |sig: libc::c_int| unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd.as_raw_fd(),
            sig,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
    if signal(libc::SIGTERM) < 0 {
        bail!("daemon termination failed")
    }
    let mut poll = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    if unsafe { libc::poll(&mut poll, 1, 1500) } == 0 && signal(libc::SIGKILL) < 0 {
        bail!("daemon termination failed")
    }
    Ok(())
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn kill_verified(_: &DaemonStateFile) -> Result<()> {
    bail!("cannot pin daemon process identity on this platform; use graceful stop")
}

#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: image and command line are read from the same retained process handle used for termination; bounds are checked before decoding (PROP-088#TG-ACCOUNT)"
)]
#[allow(unsafe_code)]
fn kill_verified(s: &DaemonStateFile) -> Result<()> {
    use std::os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::{
        Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation},
        Win32::{Foundation::*, System::Threading::*, UI::Shell::CommandLineToArgvW},
    };
    // SAFETY: one owned handle pins identity for every query and TerminateProcess. Query buffers are length-delimited.
    unsafe {
        let h = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            0,
            s.pid,
        );
        if h.is_null() {
            bail!("cannot pin daemon process")
        }
        let h = OwnedHandle::from_raw_handle(h);
        let raw = h.as_raw_handle();
        let mut image = vec![0u16; 32768];
        let mut n = image.len() as u32;
        if QueryFullProcessImageNameW(raw, 0, image.as_mut_ptr(), &mut n) == 0
            || PathBuf::from(std::ffi::OsString::from_wide(&image[..n as usize])).canonicalize()?
                != std::env::current_exe()?.canonicalize()?
        {
            bail!("daemon image mismatch")
        }
        let mut buf = vec![0usize; 131072 / size_of::<usize>()];
        let mut used = 0;
        if NtQueryInformationProcess(
            raw,
            ProcessCommandLineInformation,
            buf.as_mut_ptr().cast(),
            131072,
            &mut used,
        ) < 0
            || used < size_of::<UNICODE_STRING>() as u32
            || used > 131072
        {
            bail!("cannot identify daemon command line")
        }
        let line = &*buf.as_ptr().cast::<UNICODE_STRING>();
        let base = buf.as_ptr() as usize;
        let start = line.Buffer as usize;
        if start < base
            || start % 2 != 0
            || line.Length % 2 != 0
            || start
                .checked_add(line.Length as usize)
                .is_none_or(|end| end > base + used as usize)
        {
            bail!("invalid process identity")
        }
        let mut text = std::slice::from_raw_parts(line.Buffer, line.Length as usize / 2).to_vec();
        text.push(0);
        let mut argc = 0;
        let argv = CommandLineToArgvW(text.as_ptr(), &mut argc);
        if argv.is_null() {
            bail!("cannot decode process identity")
        }
        let mut args = Vec::new();
        if argc == 8 {
            for &p in std::slice::from_raw_parts(argv, argc as usize) {
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1
                }
                args.push(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
                    p, n,
                )))
            }
        }
        LocalFree(argv.cast());
        if args.len() != 8
            || args[1..5]
                != ["tg", "daemon", "serve", "--settings-dir"].map(std::ffi::OsString::from)
            || args[5] != s.settings_dir.as_os_str()
            || args[6] != "--confirm-mode"
        {
            bail!("refusing to terminate unrelated process")
        }
        if TerminateProcess(raw, 1) == 0 || WaitForSingleObject(raw, 2000) != WAIT_OBJECT_0 {
            bail!("verified daemon did not terminate")
        }
        Ok(())
    }
}
#[cfg(target_os = "macos")]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: retain a Mach task right before checking image and bounded KERN_PROCARGS2; terminate the verified task port, never a recycled PID (PROP-088#TG-ACCOUNT)"
)]
#[allow(unsafe_code, deprecated)]
fn kill_verified(s: &DaemonStateFile) -> Result<()> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn mach_port_deallocate(task: libc::mach_port_t, name: libc::mach_port_t) -> i32;
    }
    let pid = i32::try_from(s.pid)?;
    // SAFETY: the acquired task right outlives all identity queries; owned buffers bound kernel output.
    unsafe {
        let this = libc::mach_task_self();
        let mut task = 0;
        if libc::task_for_pid(this, pid, &mut task) != 0 {
            bail!("cannot pin daemon task; use graceful stop")
        }
        let result = (|| {
            let mut image = vec![0u8; 4096];
            if libc::proc_pidpath(pid, image.as_mut_ptr().cast(), 4096) <= 0 {
                bail!("daemon image unavailable")
            }
            let end = image
                .iter()
                .position(|b| *b == 0)
                .context("invalid daemon image")?;
            if std::env::current_exe()?.as_os_str().as_bytes() != &image[..end] {
                bail!("daemon image mismatch")
            }
            let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
            let mut data = vec![0u8; 1024 * 1024];
            let mut n = data.len();
            if libc::sysctl(
                mib.as_mut_ptr(),
                3,
                data.as_mut_ptr().cast(),
                &mut n,
                std::ptr::null_mut(),
                0,
            ) != 0
                || n < 4
                || n > data.len()
            {
                bail!("daemon command line unavailable")
            }
            let bytes = &data[4..n];
            let skip = bytes
                .iter()
                .position(|b| *b == 0)
                .context("invalid process identity")?;
            let first = bytes[skip..]
                .iter()
                .position(|b| *b != 0)
                .context("missing daemon arguments")?;
            let args: Vec<_> = bytes[skip + first..].split(|b| *b == 0).take(8).collect();
            if args.get(1..5) != Some(&[&b"tg"[..], b"daemon", b"serve", b"--settings-dir"][..])
                || args.get(5) != Some(&s.settings_dir.as_os_str().as_bytes())
            {
                bail!("refusing to terminate unrelated process")
            }
            if libc::task_terminate(task) != 0 {
                bail!("verified daemon did not terminate")
            }
            Ok(())
        })();
        mach_port_deallocate(this, task);
        result
    }
}
