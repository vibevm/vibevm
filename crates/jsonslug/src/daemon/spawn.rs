//! Start an independent leader, with no inherited terminal or standard streams.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::Options;
use crate::{Error, Result};
use std::{
    path::Path,
    process::{Child, Command, Stdio},
};
#[cfg(unix)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: pre_exec invokes only async-signal-safe setsid with no pointers before exec"
)]
#[allow(unsafe_code)]
fn detach(c: &mut Command) {
    use std::os::unix::process::CommandExt; // SAFETY: setsid has no pointer or allocation requirements.
    unsafe {
        c.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
}
#[cfg(windows)]
fn detach(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::*;
    c.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW);
}
pub(super) fn launch(exe: &Path, o: &Options) -> Result<Child> {
    let mut c = Command::new(exe);
    c.arg("--runtime-dir")
        .arg(&o.runtime_dir)
        .args(["daemon", "serve"]);
    if let Some(d) = o.idle_exit {
        c.arg("--idle-exit-secs").arg(d.as_secs().to_string());
    }
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut c);
    c.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            Error::Unavailable
        } else {
            Error::Io(e)
        }
    })
}
