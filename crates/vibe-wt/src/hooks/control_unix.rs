//! Only signal the group of an owned, unreaped child; never a persisted PID.
#![allow(unsafe_code)]
use std::{
    io,
    mem::MaybeUninit,
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus},
    thread,
    time::Duration,
};
pub(super) struct Owned {
    pub child: Child,
    reaped: bool,
}
impl Owned {
    pub(super) fn spawn(cmd: &mut Command) -> io::Result<Self> {
        Ok(Self {
            child: cmd.process_group(0).spawn()?,
            reaped: false,
        })
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "kill addresses the private process group of the unreaped Child created by this supervisor."
    )]
    fn signal(&self, sig: i32) -> io::Result<()> {
        if self.reaped {
            return Ok(());
        }
        let pid = i32::try_from(self.child.id()).map_err(io::Error::other)?; // SAFETY: child is unreaped and its PGID was set before exec.
        if unsafe { libc::kill(-pid, sig) } != 0 {
            let e = io::Error::last_os_error();
            // On macOS (XNU), killing a process group whose leader is already an unreaped zombie
            // can return EPERM instead of ESRCH.
            if e.raw_os_error() == Some(libc::ESRCH)
                || (e.raw_os_error() == Some(libc::EPERM) && self.exited().unwrap_or(false))
            {
                return Ok(());
            }
            return Err(e);
        }
        Ok(())
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "waitid initializes siginfo on success and WNOWAIT preserves the child identity during group cleanup."
    )]
    pub(super) fn exited(&self) -> io::Result<bool> {
        let mut info = MaybeUninit::<libc::siginfo_t>::zeroed(); // SAFETY: writable siginfo, WNOWAIT retains the PID for subsequent group cleanup.
        if unsafe {
            libc::waitid(
                libc::P_PID,
                self.child.id(),
                info.as_mut_ptr(),
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { info.assume_init().si_pid() } != 0)
    }
    pub(super) fn finish(&mut self, cancel: bool) -> io::Result<ExitStatus> {
        if cancel {
            self.signal(libc::SIGTERM)?;
            thread::sleep(Duration::from_millis(300));
        }
        self.signal(libc::SIGKILL)?;
        let status = self.child.wait()?;
        self.reaped = true;
        Ok(status)
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.signal(libc::SIGKILL);
            let _ = self.child.wait();
        }
    }
}
