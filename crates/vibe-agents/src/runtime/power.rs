#![deny(unsafe_code)]
use super::lifecycle::Assertion;
use std::io;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use std::{
    process::{Child, Command, Stdio},
    time::Duration,
};
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
struct Inhibitor(Child);
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
impl Assertion for Inhibitor {
    fn held(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
impl Drop for Inhibitor {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        #[cfg(windows)]
        for _ in 0..50 {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// The inhibitor owns the lifetime of a pipe reader. An acknowledgement from
/// that reader means the OS granted the assertion, not just that spawn worked.
#[cfg(target_os = "linux")]
pub fn acquire(display: bool) -> io::Result<Box<dyn Assertion>> {
    let child = Command::new("/usr/bin/systemd-inhibit")
        .args([
            if display {
                "--what=sleep:idle"
            } else {
                "--what=sleep"
            },
            "--mode=block",
            "--who=vibe",
            "--why=Active terminals",
            "/bin/sh",
            "-c",
            "printf x; exec /bin/cat >/dev/null",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    handshake(child, 2)
}
#[cfg(windows)]
pub fn acquire(display: bool) -> io::Result<Box<dyn Assertion>> {
    use std::os::windows::process::CommandExt;
    // Keep acquisition and release on the same thread, even with pipeline dispatch.
    let script = r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SleepGuard {
    [DllImport("kernel32.dll")]
    static extern uint SetThreadExecutionState(uint flags);
    public static void Hold(bool display) {
        if (SetThreadExecutionState(display ? 0x80000003u : 0x80000001u) == 0) return;
        try {
            Console.Out.Write("x");
            Console.Out.Flush();
            Console.In.ReadLine();
        } finally { SetThreadExecutionState(0x80000000u); }
    }
}
'@
[SleepGuard]::Hold($DISPLAY)
"#;
    let child = Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(script.replace("DISPLAY", if display { "true" } else { "false" }))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    handshake(child, 10)
}
#[cfg(any(windows, target_os = "linux"))]
fn handshake(child: Child, seconds: u64) -> io::Result<Box<dyn Assertion>> {
    use std::io::Read;
    let mut hold = Inhibitor(child);
    let mut out = hold.0.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0];
        let _ = tx.send(out.read_exact(&mut b).is_ok() && b == [b'x']);
    });
    if rx.recv_timeout(Duration::from_secs(seconds)) != Ok(true) || !hold.held() {
        return Err(io::Error::other("sleep inhibitor unavailable"));
    }
    Ok(Box::new(hold))
}
#[cfg(target_os = "macos")]
pub fn acquire(display: bool) -> io::Result<Box<dyn Assertion>> {
    let mut hold = Inhibitor(
        Command::new("/usr/bin/caffeinate")
            .arg(if display { "-di" } else { "-i" })
            .args(["-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );
    std::thread::sleep(Duration::from_millis(50));
    if !hold.held() {
        return Err(io::Error::other("sleep inhibitor unavailable"));
    }
    Ok(Box::new(hold))
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn acquire(_: bool) -> io::Result<Box<dyn Assertion>> {
    Err(io::ErrorKind::Unsupported.into())
}
#[test]
fn badge_tracks_lease() {
    use super::lifecycle::*;
    struct Lease;
    impl Assertion for Lease {
        fn held(&mut self) -> bool {
            true
        }
    }
    let mut a = Awake::default();
    let mut p = Power::default();
    a.reconcile(&p, true, |_| panic!()).unwrap();
    assert_eq!(a.badge(true), None);
    p.mode = Mode::WhileWorking;
    assert!(
        a.reconcile(&p, true, |_| Err(io::ErrorKind::PermissionDenied.into()))
            .is_err()
    );
    assert_eq!(a.badge(true), None);
    a.reconcile(&p, true, |_| Ok(Box::new(Lease))).unwrap();
    assert_eq!(a.badge(true), Some("awake"));
    a.reconcile(&p, false, |_| panic!()).unwrap();
    assert_eq!(a.badge(false), None)
}

#[cfg(windows)]
#[test]
fn windows_sleep_guard() {
    let mut guard = acquire(false).unwrap();
    assert!(guard.held());
    drop(guard);
}
#[test]
fn counted_handles() {
    use super::lifecycle::*;
    struct Lease;
    impl Assertion for Lease {
        fn held(&mut self) -> bool {
            true
        }
    }
    let mut awake = Awake::default();
    let mut p = Power {
        mode: Mode::WhileWorking,
        ..Default::default()
    };
    for (ids, count) in [
        (vec!["a"], 1),
        (vec!["a", "b"], 2),
        (vec!["b"], 1),
        (vec![], 0),
    ] {
        awake
            .sync_runs(ids.into_iter().map(String::from).collect(), &p, |_| {
                assert_eq!(count, 1);
                Ok(Box::new(Lease))
            })
            .unwrap();
        assert_eq!(awake.handle_count(), count);
        assert_eq!(awake.badge(true).is_some(), count != 0);
    }
    p.mode = Mode::Always;
    awake
        .sync_runs(Default::default(), &p, |_| Ok(Box::new(Lease)))
        .unwrap();
    p.prevent_display_sleep = true;
    awake
        .sync_runs(Default::default(), &p, |display| {
            assert!(display);
            Ok(Box::new(Lease))
        })
        .unwrap();
    p.team_block = true;
    awake
        .sync_runs(Default::default(), &p, |_| panic!())
        .unwrap();
    assert_eq!(awake.badge(true), None);
}
