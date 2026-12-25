#![deny(unsafe_code)]
use assert_cmd::Command;
use std::{
    thread,
    time::{Duration, Instant},
};
struct Mux(tempfile::TempDir);
impl Mux {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibemux"));
        c.env("XDG_RUNTIME_DIR", self.0.path())
            .env("LC_ALL", "ru_RU.UTF-8")
            .args(["-L", "test"])
            .timeout(Duration::from_secs(10));
        c
    }
    fn run(&self, args: &[&str]) -> String {
        let result = self.cmd().args(args).assert().success();
        String::from_utf8(result.get_output().stdout.clone()).unwrap()
    }
    fn ui(&self, args: &[&str]) -> String {
        let result = self
            .cmd()
            .args(args)
            .write_stdin(vec![2, b'd'])
            .assert()
            .success();
        let text = String::from_utf8(result.get_output().stdout.clone()).unwrap();
        assert!(text.contains("\x1b[?2026h") && text.contains("\x1b[?2026l"));
        assert!(text.contains("Отключено от сессии"));
        text
    }
    fn option(&self, key: &str) -> String {
        self.run(&["show-options", "-v", key]).trim().into()
    }
}
impl Drop for Mux {
    fn drop(&mut self) {
        let _ = self.cmd().arg("kill-server").output();
    }
}
#[test]
fn headless_pty_and_shutdown() {
    let m = Mux::new();
    m.run(&["new-session", "-d"]);
    m.run(&["split-window"]);
    m.run(&["send-keys", "echo VMX_LIVE", "Enter"]);
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let capture = m.run(&["capture-pane", "-p"]);
        if capture.lines().any(|line| line.trim() == "VMX_LIVE") {
            break;
        }
        assert!(Instant::now() < deadline, "{capture:?}");
        thread::sleep(Duration::from_millis(30));
    }
    assert!(m.run(&["list-windows"]).starts_with("0:"));
    assert_eq!(m.option("base-index"), "0");
    assert_eq!(m.option("pane-border-status"), "off");
    m.run(&["kill-server"]);
    assert!(!m.0.path().join("vibemux/test.sock").exists());
    m.cmd().arg("list-sessions").assert().code(1);
}
#[test]
fn smart_routes_and_ui_defaults() {
    let m = Mux::new();
    let first = m.ui(&[]);
    assert!(!first.contains("С возвращением"));
    assert!(m.run(&["list-windows"]).starts_with("1:"));
    assert_eq!(m.option("base-index"), "1");
    assert_eq!(m.option("pane-border-status"), "top");
    assert!(m.ui(&[]).contains("С возвращением"));
    m.run(&["new-session", "-d", "-s", "second"]);
    assert!(m.ui(&[]).contains("Сессии"));
    assert_eq!(m.run(&["list-sessions"]).lines().count(), 2);
}
#[test]
fn attach_preserves_explicit_options() {
    let m = Mux::new();
    m.run(&["new-session", "-d"]);
    m.run(&["set-option", "pane-border-status", "off"]);
    m.run(&["set-option", "base-index", "0"]);
    m.ui(&["attach"]);
    assert_eq!(m.option("pane-border-status"), "off");
    assert_eq!(m.option("base-index"), "0");
    m.run(&["set-option", "-u", "pane-border-status"]);
    m.ui(&["attach"]);
    assert_eq!(m.option("pane-border-status"), "top");
}
