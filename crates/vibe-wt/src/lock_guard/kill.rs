//! Explicit holder consent. Identity and scope are checked again after the prompt.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::{git::RepoContext, ops_remove::gates::verify_ownership_backlink};
use std::io::{IsTerminal, Write};
/// Apply explicit remove controls to one verified linked worktree. No signals unless `kill_holders` is set.
/// ```
/// use vibe_wt::lock_guard::clear_with_consent;
/// let _guard = clear_with_consent;
/// ```
pub fn clear_with_consent(
    repo: &RepoContext,
    root: &Path,
    wait: Duration,
    kill_holders: bool,
    confirm_kill: bool,
    interactive: bool,
) -> WtResult<()> {
    let admin = verify_ownership_backlink(repo, root)?.wt_admin_dir;
    let ends = [(root, admin.as_path())];
    if !kill_holders {
        return require(&ends, wait, repo.lock_scope);
    }
    let interactive_tty = interactive && io::stdin().is_terminal() && io::stderr().is_terminal();
    if !confirm_kill && !interactive_tty {
        return Err(refused(
            root,
            "--kill-holders requires --confirm-kill in non-interactive mode (--yes never authorizes killing external processes)",
        ));
    }
    let r = inspect_scoped(&ends, wait, repo.lock_scope)?;
    if r.clear() {
        return Ok(());
    }
    if r.coverage != Coverage::CompleteForProbe
        || !r.hard_blockers.is_empty()
        || r.holders.iter().any(|h| h.protected)
    {
        return Err(refused(root, format!("manual release required: {r:?}")));
    }
    for h in &r.holders {
        eprintln!("Terminate PID {} ({})", h.pid, h.comm.escape_default());
    }
    if !confirm_kill {
        eprint!("Terminate these exact worktree holders? [y/N] ");
        io::stderr().flush().map_err(|e| WtError::io(root, e))?;
        let mut s = String::new();
        io::stdin()
            .read_line(&mut s)
            .map_err(|e| WtError::io(root, e))?;
        if !s.trim().eq_ignore_ascii_case("y") {
            return Err(refused(root, "termination declined"));
        }
    }
    for force in [false, true] {
        let current = inspect_scoped(&ends, Duration::ZERO, repo.lock_scope)?;
        if current.clear() {
            break;
        }
        if !current.hard_blockers.is_empty()
            || current.coverage != Coverage::CompleteForProbe
            || current.holders.iter().any(|h| {
                h.protected
                    || !r.holders.iter().any(|old| {
                        old.pid == h.pid && old.start_time == h.start_time && old.comm == h.comm
                    })
            })
        {
            return Err(refused(root, "holder set changed; inspect again"));
        }
        for h in current.holders {
            signal(&h, force).map_err(|e| WtError::io(root, e))?;
        }
        std::thread::sleep(Duration::from_millis(if force { 100 } else { 1000 }));
    }
    require(&ends, Duration::ZERO, repo.lock_scope)
}
#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "pidfd binds both identity verification and delivery to the same process, never a recycled numeric PID"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Target identity and controlling terminal are verified immediately before a single-process signal; Linux uses an owned pidfd."
)]
fn signal(h: &Holder, force: bool) -> io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: no pointer arguments; the kernel returns a newly owned fd or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, h.pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pidfd_open returned a fresh descriptor above.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let (start, _, tty, comm) = super::probe_unix::identity(h.pid)?;
    let (_, ppid, mytty, _) = super::probe_unix::identity(std::process::id())?;
    if start != h.start_time
        || comm != h.comm
        || h.pid <= 1
        || h.pid == ppid
        || h.pid == std::process::id()
        || (tty != 0 && tty == mytty)
    {
        return Err(io::Error::other("protected or changed process"));
    }
    // SAFETY: borrowed live pidfd and null optional siginfo, no process-group addressing.
    if unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd.as_raw_fd(),
            if force { libc::SIGKILL } else { libc::SIGTERM },
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Target identity and controlling terminal are verified immediately before a single-process signal; Linux uses an owned pidfd."
)]
fn signal(h: &Holder, _: bool) -> io::Result<()> {
    super::identity_windows::signal(h)
}
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "positive PID only, start time and controlling terminal rechecked immediately before signal"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Target identity and controlling terminal are verified immediately before a single-process signal; Linux uses an owned pidfd."
)]
fn signal(h: &Holder, force: bool) -> io::Result<()> {
    let (start, _, tty) = super::probe_unix::mac_identity(h.pid)?;
    let (_, parent, mytty) = super::probe_unix::mac_identity(std::process::id())?;
    if h.pid <= 1
        || h.pid == parent
        || h.pid == std::process::id()
        || start != h.start_time
        || (tty != u32::MAX && tty == mytty)
    {
        return Err(io::Error::other("identity or terminal changed"));
    }
    if unsafe {
        libc::kill(
            h.pid as i32,
            if force { libc::SIGKILL } else { libc::SIGTERM },
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Target identity and controlling terminal are verified immediately before a single-process signal; Linux uses an owned pidfd."
)]
fn signal(_: &Holder, _: bool) -> io::Result<()> {
    Err(io::Error::other(
        "close the holder manually; safe termination not available on this platform",
    ))
}
