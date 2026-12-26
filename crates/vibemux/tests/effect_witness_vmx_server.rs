#![deny(unsafe_code)]
#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::net::UnixStream,
    path::Path,
    process::{Child, Command},
    time::{Duration, Instant},
};
use vibe_mux::ipc::Framing;
const BIN: &str = env!("CARGO_BIN_EXE_vibemux");
struct Live(Child, UnixStream);
impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn wait(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn cli(root: &Path) -> Command {
    let mut cmd = Command::new(BIN);
    cmd.env_clear()
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/sh")
        .current_dir(root);
    cmd
}
impl Live {
    fn start(root: &Path) -> Self {
        let socket = root.join("run/custom,server.sock");
        let child = cli(root).arg("--serve").arg(&socket).spawn().unwrap();
        let mut stream = None;
        wait(|| {
            stream = UnixStream::connect(&socket).ok();
            stream.is_some()
        });
        let stream = stream.unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Self(child, stream)
    }
    fn ask(&mut self, req: Value) -> String {
        Framing::Length.send(&mut self.1, &req).unwrap();
        let val = Framing::Length
            .receive(std::io::BufReader::new(&mut self.1))
            .unwrap();
        val["Ok"]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{req}: {val}"))
            .into()
    }
    fn run(&mut self, cmd: &str) -> String {
        self.ask(json!({"Run":cmd}))
    }
    fn display(&mut self, w: u16, h: u16) -> String {
        self.ask(json!({"Display":{"opening":"desktop","size":[w,h,0,0],"color":false,"russian":false,"fresh":false}}))
    }
    fn tick(&mut self, key: &[u8]) -> String {
        self.ask(json!({"Tick":{"key":key,"resize":null}}))
    }
}
#[test]
fn nested_socket_and_restore_writer() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut s = Live::start(root);
    s.run(&format!(
        "new-session -d -s unique '{} list-sessions -F \"#{{session_name}}\" > nested; cat'",
        BIN
    ));
    wait(|| fs::read_to_string(root.join("nested")).is_ok_and(|s| s.trim() == "unique"));
    assert!(
        cli(root)
            .args(["set", "restore.program", "htop"])
            .status()
            .unwrap()
            .success()
    );
    let settings = vibe_settings::vibemux::parse(
        &fs::read_to_string(root.join(".vibe/settings.toml")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        settings["vibemux"]["restore"]["program"].as_str(),
        Some("htop")
    );
}
#[test]
fn scoped_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    {
        let mut s = Live::start(root);
        s.run("new-session -d cat; set base-index 7; set -w window-size smallest; set -p allow-passthrough all; set -p remain-on-exit on");
    }
    let mut s = Live::start(root);
    s.run("new-session -d cat");
    let rows = s.run("show-options -H");
    for (i, scope, option) in [
        (1, "-g", "base-index 7"),
        (2, "-w", "window-size smallest"),
        (3, "-p", "allow-passthrough all"),
        (4, "-p", "remain-on-exit on"),
    ] {
        assert!(
            rows.contains(&format!(
                "{scope}\t{}:{i}\t{option}",
                root.join(".config/vibemux/vibemux.conf").display()
            )),
            "{rows}"
        );
    }
    assert!(rows.contains("-s\tdefault\tfocus-events off"));
    assert_eq!(s.run("list-windows -F '#{window_index}'").trim(), "7");
}
#[test]
fn live_mouse_and_focus() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".vibe")).unwrap();
    let prefs = root.join(".vibe/settings.toml");
    fs::write(&prefs, "vibemux.mouse=false").unwrap();
    let mut s = Live::start(root);
    s.run(r#"new-session 'stty raw -echo; printf "\033[?1004h\033[?1000h\033[?1006hREADY"; cat > received'"#);
    s.display(100, 30);
    wait(|| s.run("capture-pane -p").contains("READY"));
    s.tick(b"\x1b[I");
    s.tick(b"\x1b[<0;4;4M");
    fs::write(&prefs, "vibemux.mouse=true").unwrap();
    s.tick(b"\x1b[<0;5;5M");
    s.run("set mouse off; set -s focus-events on");
    s.tick(b"\x1b[<0;6;6M");
    s.tick(b"\x1b[O");
    s.run("set mouse on");
    s.tick(b"\x1b[<0;7;7M");
    s.tick(b"\x1b[I");
    let file = root.join("received");
    wait(|| fs::read(&file).is_ok_and(|b| b.ends_with(b"\x1b[I")));
    assert_eq!(
        fs::read(file).unwrap(),
        b"\x1b[<0;6;6M\x1b[O\x1b[<0;8;8M\x1b[I"
    );
}
#[test]
fn clipboard_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".vibe")).unwrap();
    let prefs = root.join(".vibe/settings.toml");
    let mut s = Live::start(root);
    s.run("new-session cat");
    s.display(100, 30);
    let seq = "\x1b]52;c;YWJj\x07";
    s.run("set-buffer -w abc");
    let prompt = s.tick(b"");
    assert!(
        prompt.contains("write to clipboard?") && !prompt.contains(seq),
        "{prompt:?}"
    );
    assert!(s.tick(b"y").contains(seq));
    assert!(!s.tick(b"").contains(seq));
    for (policy, mode, emit) in [
        ("deny", "external", false),
        ("allow", "off", false),
        ("allow", "external", true),
        ("allow", "on", true),
    ] {
        fs::write(&prefs, format!("agents.osc52_policy='{policy}'")).unwrap();
        s.run(&format!("set -s set-clipboard {mode}; set-buffer -w abc"));
        let frame = s.tick(b"");
        assert_eq!(frame.contains(seq), emit, "{policy} {mode}: {frame:?}");
        assert!(!frame.contains("write to clipboard?"));
    }
}
#[test]
fn tiny_window_name() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Live::start(tmp.path());
    s.run("new-session -n Zenith cat; split-window -h cat; split-window -h cat");
    let frame = s.display(42, 7);
    let mut term = vibe_mux::term::Terminal::new(42, 7, 0);
    term.feed(frame.as_bytes());
    let row: String = term.grid().rows[6]
        .cells
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert!(
        row.contains("Zenith") && row.contains("more"),
        "{row:?}: {}",
        term.grid().screen_copy(false)
    );
}
#[test]
fn child_clipboard_requires_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Live::start(tmp.path());
    s.run(r#"new-session 'read line; printf "\033]52;c;?\007\033]52;c;YWJj\007"; cat'"#);
    s.display(100, 30);
    s.run("send-keys Enter");
    wait(|| {
        let frame = s.tick(b"");
        assert!(!frame.contains("\x1b]52;"));
        frame.contains("write to clipboard?")
    });
    assert!(s.tick(b"y").contains("\x1b]52;c;YWJj\x07"));
}
