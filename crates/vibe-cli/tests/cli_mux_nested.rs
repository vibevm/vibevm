#![deny(unsafe_code)]
#![cfg(unix)]
use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};
use vibe_agents::{
    daemon::{Session, admission::Limit, service::Daemon, spawn::PaneContext, unix::Pty},
    term::{Event, Terminal},
};
#[test]
fn mux_in_mux() {
    let home = tempfile::tempdir().unwrap();
    let daemon = Daemon::new(Instant::now(), Limit::resolve(None).unwrap());
    let parent = PaneContext {
        service: &daemon.service_identity,
        pane: "nested",
    };
    let env = parent.environment();
    assert_eq!(
        daemon.check_attach("nested", &env["VIBE_MUX_PARENT_ID"], &env["VIBE_MUX_PANE"]),
        Err("cyclic_attach")
    );
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
    cmd.env_clear()
        .envs(env)
        .env("HOME", home.path())
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--offline", "--path", "../.."]);
    let mut p = Pty::spawn(cmd, 120, 36, 200).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let t = p.terminal.lock().unwrap();
        let screen = t.grid().clean_copy();
        if t.alternate() && screen.trim().len() > 40 {
            break;
        }
        drop(t);
        assert!(
            !p.exited().unwrap() && Instant::now() < deadline,
            "{screen}"
        );
        thread::sleep(Duration::from_millis(25));
    }
    p.resize(118, 35).unwrap();
    p.resize(118, 35).unwrap();
    assert_eq!(p.screen().lock().unwrap().grid().cols, 118);
    thread::sleep(Duration::from_millis(200));
    p.write(b"q").unwrap();
    let end = Instant::now() + Duration::from_secs(6);
    while !p.exited().unwrap() {
        assert!(
            Instant::now() < end,
            "inner terminal did not quit: {}",
            p.screen().lock().unwrap().grid().clean_copy()
        );
        thread::sleep(Duration::from_millis(20));
    }
    assert!(p.wait().unwrap().success());
    let mut inner = Terminal::new(118, 35, 0);
    let mut outer = Terminal::new(118, 35, 0);
    let reply = outer.feed_host(b"\x1b[?u\x1b]10;?\x07\x1b]11;?\x07\x1b[?2026$p");
    let response = String::from_utf8(reply).unwrap();
    for tag in ["?0u", "10;rgb:", "11;rgb:", "2026;"] {
        assert!(response.contains(tag), "{response:?}");
    }
    assert!(inner.feed(response.as_bytes()).is_empty());
    inner.feed(b"\x1b[?1003h\x1b[?1006h");
    assert_eq!(
        inner.mouse(35 + 4 + 8 + 16, 3, 5, false).as_deref(),
        Some("\x1b[<63;4;6M")
    );
    inner.feed_host(b"\x1b]52;c;bmVzdGVk\x07");
    let (_, _, Event::Osc52(first)) = inner.host_events().next().unwrap() else {
        panic!()
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    outer.feed_host(format!("\x1b]52;c;{}\x07", STANDARD.encode(first.text)).as_bytes());
    let (_, _, Event::Osc52(second)) = outer.host_events().next().unwrap() else {
        panic!()
    };
    assert_eq!(second.text, "nested");
}
