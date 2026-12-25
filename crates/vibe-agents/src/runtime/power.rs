#![deny(unsafe_code)]
use super::lifecycle::Assertion;
use std::io;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::{
    process::{Child, Command, Stdio},
    time::Duration,
};
#[cfg(any(target_os = "linux", target_os = "macos"))]
struct Inhibitor(Child);
#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Assertion for Inhibitor {
    fn held(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for Inhibitor {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// The inhibitor owns the lifetime of a pipe reader. An acknowledgement from
/// that reader means the OS granted the assertion, not just that spawn worked.
#[cfg(target_os = "linux")]
pub fn acquire(display: bool) -> io::Result<Box<dyn Assertion>> {
    use std::io::Read;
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
    let mut hold = Inhibitor(child);
    let mut out = hold.0.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0];
        let _ = tx.send(out.read_exact(&mut b).is_ok() && b == [b'x']);
    });
    if rx.recv_timeout(Duration::from_secs(2)) != Ok(true) || !hold.held() {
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
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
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
