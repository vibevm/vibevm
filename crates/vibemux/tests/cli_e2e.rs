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
    fn process(&self) -> std::process::Command {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_vibemux"));
        c.env("XDG_RUNTIME_DIR", self.0.path())
            .env("VIBEMUX_CONFIG_DIR", self.0.path())
            .env("VIBE_SETTINGS", self.0.path().join("settings"))
            .env("XDG_CONFIG_HOME", self.0.path().join("config"));
        c
    }
    fn cmd(&self) -> Command {
        let mut c = Command::from_std(self.process());
        c.env("LC_ALL", "ru_RU.UTF-8")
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
        assert!(text.contains("[отключено от сессии"));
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

#[test]
fn rename_and_scroll_consume_input_before_the_shell() {
    let m = Mux::new();
    m.run(&["new-session", "-d", "-s", "app"]);
    let result = m
        .cmd()
        .arg("attach")
        .env("LC_ALL", "C")
        .write_stdin(
            b"\x02,\x15foo\x27barX\x7f\x1b[D\xd1\x8f\r\x02,\x15discard\x1b\x02[kgjGq\x02d".to_vec(),
        )
        .assert()
        .success();
    let text = String::from_utf8_lossy(&result.get_output().stdout);
    assert!(text.contains("Rename window:"));
    assert!(text.contains("[scroll +0/"));
    assert!(text.contains("[detached (from session app)]"));
    assert!(m.run(&["list-windows"]).contains("foo\x27baяr"));
    let screen = m.run(&["capture-pane", "-p"]);
    for key in ["foo", "discard", "kgjG"] {
        assert!(!screen.contains(key));
    }
}

#[test]
fn readonly_input_is_local_and_does_not_detach() {
    let m = Mux::new();
    m.run(&["new-session", "-d", "-s", "app"]);
    let result = m
        .cmd()
        .args(["attach", "-r"])
        .write_stdin(b"Z\x1b\x02[qu\x02d".to_vec())
        .assert()
        .success();
    let text = String::from_utf8_lossy(&result.get_output().stdout);
    assert!(text.contains("Только просмотр — ввод отключён"));
    assert!(text.contains("[прокрутка +0/"));
    assert!(text.contains("[отключено от сессии app]"));
}

#[test]
fn idle_clients_receive_remote_end_reasons() {
    use std::process::Stdio;
    let m = Mux::new();
    m.run(&["new-session", "-d", "-s", "app"]);
    for (command, expected) in [
        ("detach-client", "[detached (from session app)]"),
        ("kill-session", "[session app closed]"),
    ] {
        let mut child = m
            .process()
            .env("LC_ALL", "C")
            .args(["-L", "test", "attach"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let wait = || {
            if Instant::now() >= deadline {
                panic!("timed out waiting for {command}");
            }
            thread::sleep(Duration::from_millis(20));
        };
        let mut output = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = thread::spawn(move || {
            use std::io::Read;
            output.read_exact(&mut [0]).unwrap();
            tx.send(()).unwrap();
            let mut text = String::new();
            output.read_to_string(&mut text).unwrap();
            text
        });
        rx.recv_timeout(Duration::from_secs(4)).unwrap();
        m.run(&[
            command,
            if command == "detach-client" {
                "-s"
            } else {
                "-t"
            },
            "app",
        ]);
        while child.try_wait().unwrap().is_none() {
            wait();
        }
        assert!(child.wait().unwrap().success());
        assert!(reader.join().unwrap().contains(expected));
    }
}

#[test]
fn marked_target_follows_the_mark_not_focus() {
    let m = Mux::new();
    m.run(&["new-session", "-d", "-s", "app"]);
    let original = m.run(&["display-message", "-p", "#{pane_id}"]);
    m.run(&["split-window"]);
    m.run(&["select-pane", "-m", "-t", original.trim()]);
    assert_ne!(m.run(&["display-message", "-p", "#{pane_id}"]), original);
    let show = ["display-message", "-p", "-t", "{marked}", "#{pane_id}"];
    assert_eq!(m.run(&show), original);
    m.run(&["select-pane", "-M"]);
    m.cmd().args(show).assert().failure();
}

#[test]
fn cli_copy_mode_targets_one_display() {
    use std::{io::Read, process::Stdio, sync::mpsc};
    let m = Mux::new();
    m.run(&["new-session", "-d", "-s", "app"]);
    let attach = || {
        let mut child = m
            .process()
            .env("LC_ALL", "C")
            .args(["-L", "test", "attach", "-t", "app"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        let reader = thread::spawn(move || {
            let mut buf = [0; 4096];
            let mut bytes = Vec::new();
            let mut ready = false;
            while let Ok(n) = output.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if bytes.is_empty() {
                    tx.send(()).unwrap();
                }
                bytes.extend_from_slice(&buf[..n]);
                if !ready && String::from_utf8_lossy(&bytes).contains("[scroll +0/") {
                    ready = true;
                    tx.send(()).unwrap();
                }
            }
            ready
        });
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        (child, reader, rx)
    };
    let (mut a, reader_a, rx) = attach();
    let (mut b, reader_b, _other) = attach();
    m.run(&["copy-mode", "-t", "app"]);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    m.run(&["copy-mode", "-q", "-t", "app"]);
    // Once back in live mode, ordinary keys reach the PTY again.
    use std::io::Write;
    a.stdin
        .as_mut()
        .unwrap()
        .write_all(b"after_scroll")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !m.run(&["capture-pane", "-p"]).contains("after_scroll") {
        assert!(
            Instant::now() < deadline,
            "copy-mode -q did not release input"
        );
        thread::sleep(Duration::from_millis(20));
    }
    m.run(&["detach-client", "-s", "app"]);
    assert!(a.wait().unwrap().success() && b.wait().unwrap().success());
    assert!(reader_a.join().unwrap());
    assert!(!reader_b.join().unwrap());
}
