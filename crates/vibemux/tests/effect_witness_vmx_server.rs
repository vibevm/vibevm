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
        Self::with_cli(root, cli(root))
    }
    fn with_cli(root: &Path, mut command: Command) -> Self {
        let socket = root.join("run/custom,server.sock");
        let child = command.arg("--serve").arg(&socket).spawn().unwrap();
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
#[path = "../src/prefs_test.rs"]
mod prefs_test;
fn set(root: &Path, key: &str, value: &str) {
    if key == "agents.osc52_policy" {
        use vibe_settings::{
            agents::{Writer, save_setting},
            loader::Layer,
        };
        let home = root.join(".vibe");
        fs::create_dir_all(&home).unwrap();
        save_setting(
            &home.join("settings.toml"),
            Layer::L1,
            Writer::LocalCli,
            key,
            value.into(),
        )
        .unwrap();
        return;
    }
    let out = cli(root).args(["set", key, value]).output().unwrap();
    assert!(
        out.status.success(),
        "{key}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn prefs(root: &Path) -> String {
    fs::read_to_string(root.join(".vibe/settings.toml")).unwrap()
}
#[test]
fn nested_socket_and_restore_writer() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let _server = Live::start(root);
    let socket = root.join("run/custom,server.sock");
    for (name, args) in [
        ("session", &["new-session", "-d", "-s", "unique"][..]),
        ("window", &["new-window"]),
        ("split", &["split-window"]),
    ] {
        let cmd = format!(
            r##"command -v tmux > {name}; printenv TMUX >> {name}; tmux list-sessions -F "#{{session_name}}" >> {name}; cat"##
        );
        assert!(
            cli(root)
                .arg("-S")
                .arg(&socket)
                .args(args)
                .arg(cmd)
                .status()
                .unwrap()
                .success()
        );
        let file = root.join(name);
        wait(|| fs::read_to_string(&file).is_ok_and(|s| s.ends_with("unique\n")));
        let body = fs::read_to_string(file).unwrap();
        assert!(
            body.starts_with(&format!(
                "{}/.vibe/vibemux-shim/tmux\n{},",
                root.display(),
                socket.display()
            )),
            "{body}"
        );
    }
    set(root, "vibemux.tmux_shim", "false");
    assert!(
        cli(root)
            .arg("-S")
            .arg(socket)
            .args(["new-window", "printenv PATH > disabled; cat"])
            .status()
            .unwrap()
            .success()
    );
    wait(|| fs::read_to_string(root.join("disabled")).is_ok_and(|s| s.trim() == "/usr/bin:/bin"));
}
#[test]
fn validate_cli_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for (key, value, words) in [
        (
            "restore.program",
            "definitely-no-such-bin-xyz",
            &["PATH"][..],
        ),
        ("restore.program", "/bin/sh", &["PATH"]),
        (
            "vibemux.theme",
            "purple",
            &["purple", "dark", "light", "system"],
        ),
    ] {
        let out = cli(root).args(["set", key, value]).output().unwrap();
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(words.iter().all(|w| err.contains(w)), "{err}");
    }
    set(root, "restore.program", "sh");
    for theme in ["light", "dark", "system"] {
        set(root, "vibemux.theme", theme);
        let user = vibe_settings::vibemux::parse(&prefs(root)).unwrap();
        assert_eq!(user["vibemux"]["theme"].as_str(), Some(theme));
        assert_eq!(user["vibemux"]["restore"]["program"].as_str(), Some("sh"));
    }
    set(root, "restore.program", "");
}
#[test]
fn production_snapshots() {
    use std::{io::Write, os::unix::fs::PermissionsExt, process::Stdio};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let file = root.join(".vibe/vibemux/session.json");
    let saved = |name: &str| {
        fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            == Some(json!({"program":name}))
    };
    {
        let mut s = Live::start(root);
        s.run("new-session cat");
        s.display(100, 30);
        assert!(!file.exists());
        s.run("detach-client");
        wait(|| saved("cat"));
    }
    for (list, expected) in [(r#"["sh"]"#, ""), (r#"["cat"]"#, "cat")] {
        set(root, "restore.allow_list", list);
        let mut s = Live::start(root);
        let mut child = cli(root)
            .arg("-S")
            .arg(root.join("run/custom,server.sock"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"\x02d").unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(
            s.run("display-message -p '#{pane_start_command}'").trim(),
            expected
        );
    }
    let mut s = Live::start(root);
    s.run("new-session -d cat; new-window true");
    wait(|| saved("true"));
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
}
#[test]
fn pane_exit_policy() {
    for (mode, code, keep, key) in [
        ("off", 1, false, false),
        ("on", 0, true, false),
        ("on", 1, true, false),
        ("failed", 0, false, false),
        ("failed", 1, true, false),
        ("key", 0, true, true),
        ("key", 1, true, true),
        ("failed-key", 0, false, false),
        ("failed-key", 1, true, true),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = Live::start(tmp.path());
        s.run(&format!(
            "new-session -d cat; split-window 'exit {code}'; set-option -p remain-on-exit {mode}"
        ));
        let rows = "list-panes -F '#{pane_dead}:#{pane_dead_status}'";
        if keep {
            wait(|| s.run(rows).contains(&format!("1:{code}")));
            s.run("send-keys x");
        }
        wait(|| s.run(rows).lines().count() == if keep && !key { 2 } else { 1 });
    }
}
#[test]
fn base_index() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Live::start(tmp.path());
    s.run("new-session -d cat");
    for index in [0, 1, 7] {
        if index != 0 {
            s.run(&format!("set-option -g base-index {index}; new-window cat"));
        }
        assert_eq!(
            s.run("display-message -p '#{window_index}'").trim(),
            index.to_string()
        );
    }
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
fn repository_mouse_survives_ipc_and_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let home = root.join("user");
    fs::create_dir(root.join(".git")).unwrap();
    prefs_test::set(root, &home, "vibemux.mouse", "false", "L2");
    let shared = prefs(root);
    let start = || {
        let mut cmd = cli(root);
        cmd.env("VIBE_SETTINGS", &home);
        Live::with_cli(root, cmd)
    };
    let mut s = start();
    s.run("new-session cat");
    assert_eq!(s.run("show-options -gv mouse").trim(), "off");
    s.run("set-option -g mouse on");
    assert_eq!(s.run("show-options -gv mouse").trim(), "on");
    drop(s);
    let mut fresh = start();
    fresh.run("new-session cat");
    assert_eq!(fresh.run("show-options -gv mouse").trim(), "on");
    let local = root.join(".vibe/settings.local.toml");
    assert_eq!(
        vibe_settings::loader::load_layer(&local).unwrap()["vibemux"]["mouse"].as_bool(),
        Some(true)
    );
    fresh.run("set-option -g mouse off");
    assert_eq!(fresh.run("show-options -gv mouse").trim(), "off");
    assert_eq!(
        vibe_settings::loader::load_layer(&local).unwrap()["vibemux"]["mouse"].as_bool(),
        Some(false)
    );
    for (value, expected) in [("true", "on"), ("false", "off")] {
        let result = cli(root)
            .env("VIBE_SETTINGS", &home)
            .args(["set", "vibemux.mouse", value])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            vibe_settings::loader::load_layer(&local).unwrap()["vibemux"]["mouse"].as_bool(),
            Some(value == "true")
        );
        assert!(!home.join("settings.toml").exists());
        assert_eq!(fresh.run("show-options -gv mouse").trim(), expected);
    }
    assert_eq!(prefs(root), shared);
    assert!(!home.join("settings.toml").exists());
}
#[test]
fn settings_after_external_repository_mouse_change() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let home = root.join("user");
    fs::create_dir(root.join(".git")).unwrap();
    prefs_test::set(root, &home, "vibemux.mouse", "false", "L2");
    let shared = prefs(root);
    let mut cmd = cli(root);
    cmd.env("VIBE_SETTINGS", &home);
    let mut s = Live::with_cli(root, cmd);
    s.run("new-session cat");
    s.display(120, 36);
    assert_eq!(s.run("show-options -gv mouse").trim(), "off");
    s.run("set-option -g mouse on");
    s.tick(b"\x02");
    s.tick(b"T");
    s.tick(b"a"); // Open full Settings from the quick ribbon.
    for _ in 0..5 {
        s.tick(b"\x1b[B");
    }
    s.tick(b"\r");
    s.tick(b"");
    assert_eq!(s.run("show-options -gv mouse").trim(), "off");
    let local = root.join(".vibe/settings.local.toml");
    let read = |file: &Path, key: &str| {
        vibe_settings::loader::load_layer(file).unwrap()["vibemux"][key].as_bool()
    };
    assert_eq!(read(&local, "mouse"), Some(false));
    assert!(!home.join("settings.toml").exists());
    // A transient repository read failure must not block the next user edit.
    s.tick(b"");
    let saved = fs::read(&local).unwrap();
    fs::write(&local, "invalid = [").unwrap();
    s.tick(b"\r");
    assert_eq!(fs::read_to_string(&local).unwrap(), "invalid = [");
    assert_eq!(s.run("show-options -gv mouse").trim(), "off");
    fs::write(&local, saved).unwrap();
    s.tick(b"\x1b[B");
    s.tick(b"\r");
    assert_eq!(read(&home.join("settings.toml"), "slim"), Some(false));
    assert_eq!(prefs(root), shared);
}
#[test]
fn startup_cleans_scoped_mouse_mirrors() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let conf = root.join(".config/vibemux/vibemux.conf");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/scoped-mouse.conf"
        ),
        &conf,
    )
    .unwrap();
    let mut s = Live::start(root);
    s.run("new-session cat");
    assert_eq!(s.run("show-options -gv mouse").trim(), "on");
    let text = fs::read_to_string(conf).unwrap();
    assert_eq!(
        text.lines()
            .filter(|l| l.contains("mouse"))
            .collect::<Vec<_>>(),
        ["set-option -g mouse 'on'"]
    );
    assert!(text.contains("set -s focus-events on"));
}
#[test]
fn missing_mouse_resets_stale_mirror() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut s = Live::start(root);
    s.run("new-session cat");
    s.run("set-option -g mouse on");
    s.run("set-option -g mouse off");
    drop(s);
    let conf = root.join(".config/vibemux/vibemux.conf");
    let stale = fs::read_to_string(&conf).unwrap();
    assert!(stale.contains("off"), "{stale:?}");
    fs::remove_file(root.join(".vibe/settings.toml")).unwrap();
    let mut fresh = Live::start(root);
    fresh.run("new-session cat");
    assert_eq!(fresh.run("show-options -gv mouse").trim(), "on");
    assert!(!fs::read_to_string(conf).unwrap().contains("off"));
}
#[test]
fn live_mouse_and_focus() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".vibe")).unwrap();
    let prefs = root.join(".vibe/settings.toml");

    let mut s = Live::start(root);
    s.run(r#"new-session 'stty raw -echo; printf "\033[?1004h\033[?1000h\033[?1006hREADY"; cat > received'"#);
    s.run("set-option -g mouse off");
    let stored = || {
        vibe_settings::vibemux::parse(&fs::read_to_string(&prefs).unwrap()).unwrap()["vibemux"]["mouse"].as_bool().unwrap()
    };
    assert!(!stored());
    s.display(100, 30);
    wait(|| s.run("capture-pane -p").contains("READY"));
    s.tick(b"\x1b[I");
    s.tick(b"\x1b[<0;4;4M");
    s.run("set-option -s mouse on");
    assert!(stored());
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
    drop(s);
    set(root, "vibemux.mouse", "false");
    let mut fresh = Live::start(root);
    fresh.run("new-session -d cat");
    assert_eq!(fresh.run("show-options -gv mouse").trim(), "off");
}
#[test]
fn clipboard_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let seq = "\x1b]52;c;YWJj\x07";
    for (ru, text, keys) in [
        (
            false,
            "write to clipboard? [y] Allow · [a] Always allow · [n] Deny",
            ["y", "n", "a"],
        ),
        (
            true,
            "записать в буфер обмена? [д] Разрешить · [в] Всегда разрешать · [н] Запретить",
            ["Д", "н", "в"],
        ),
    ] {
        set(root, "agents.osc52_policy", "ask");
        let mut s = Live::start(root);
        s.run("new-session cat");
        s.ask(json!({"Display":{"opening":"desktop","size":[120,30,0,0],"color":false,"russian":ru,"fresh":false}}));
        for (i, key) in keys.iter().enumerate() {
            s.run("set-buffer -w abc");
            let prompt = s.tick(b"");
            assert!(prompt.contains(text) && !prompt.contains(seq), "{prompt:?}");
            assert_eq!(s.tick(key.as_bytes()).contains(seq), i != 1);
            assert!(!s.tick(b"").contains(seq));
        }
        s.run("set-buffer -w abc");
        assert!(s.tick(b"").contains(seq));
    }
    let mut s = Live::start(root);
    s.run("new-session cat");
    s.display(100, 30);
    for (policy, mode, emit) in [
        ("deny", "external", false),
        ("allow", "off", false),
        ("allow", "external", true),
        ("allow", "on", true),
    ] {
        set(root, "agents.osc52_policy", policy);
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
