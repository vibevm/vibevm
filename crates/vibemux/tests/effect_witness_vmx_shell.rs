#![deny(unsafe_code)]
use vibe_mux::{
    model::{OptionStore, Window, options::WindowSize::*},
    panes::Action,
    protocol::{ClientCapabilities, ClientId, PaneId, Size, TermSize},
    wm::{ArrangementIntention, DesktopIntention, split::SplitNode},
};
use vibemux::services::settings::VibemuxSettings;
// effect-witness: vibemux.*
#[test]
fn layered_user_edit_never_promotes_repository_commands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let shared = "[vibemux.grids.dev]\nstart_cmd='shared'";
    let local = "[vibemux.grids.dev]\nstart_cmd='local'";
    let user = "vibemux.trusted_repos=['repo']";
    let mut prefs = VibemuxSettings::load(user, shared, local, "repo").unwrap();
    assert_eq!(prefs.start_cmd("dev"), Some("local"));
    prefs.edit(|p| p.reduced_motion = true).unwrap();
    prefs.save(&path).unwrap();
    let saved = std::fs::read_to_string(path).unwrap();
    for (l2, l3, expected) in [
        ("", "", None),
        (shared, "", Some("shared")),
        (shared, local, Some("local")),
    ] {
        let p = VibemuxSettings::load(&saved, l2, l3, "repo").unwrap();
        assert!(p.effective().reduced_motion);
        assert_eq!(p.start_cmd("dev"), expected);
    }
}
// effect-witness: window-size
#[test]
fn desktop_geometry_uses_all_four_window_policies() {
    for (policy, expected) in [(Latest, 100), (Largest, 120), (Smallest, 60), (Manual, 80)] {
        let mut opts = OptionStore::default();
        opts.window_size = policy;
        opts.default_size = Size { cols: 80, rows: 24 };
        let mut w = Window::new(
            "desk".into(),
            ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(1))),
            PaneId(1),
            &opts,
        );
        for (i, cols) in [120, 60, 100].into_iter().enumerate() {
            let caps = ClientCapabilities {
                size: TermSize {
                    cols,
                    rows: 24,
                    xpixel: 0,
                    ypixel: 0,
                },
                read_only: false,
                ignore_size: false,
                tier_t3: true,
                is_ui_client: true,
                label: String::new(),
            };
            w.update_size(
                ClientId(i as u64 + 1),
                &caps,
                Action::Take,
                std::time::Instant::now(),
            );
        }
        assert_eq!(w.sizing().size().cols, expected, "{policy:?}");
    }
}

// Exercise the real relay and decode its incremental ANSI deltas, not snapshots
// of the option map. Each server owns a private config and socket directory.
#[cfg(unix)]
mod live {
    use serde_json::{Value, json};
    use std::{
        os::unix::net::UnixStream,
        process::{Child, Command},
        time::{Duration, Instant},
    };
    use vibe_mux::{ipc::Framing, term::Terminal};
    struct Display {
        process: Child,
        stream: UnixStream,
        term: Terminal,
    }
    impl Drop for Display {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }
    impl Display {
        fn start(root: &std::path::Path) -> Self {
            let path = root.join("run/live.sock");
            let mut process = Command::new(env!("CARGO_BIN_EXE_vibemux"))
                .env_clear()
                .env("HOME", root)
                .env("SHELL", "/bin/sh")
                .env("PATH", "/usr/bin:/bin")
                .current_dir(root)
                .arg("--serve")
                .arg(&path)
                .spawn()
                .unwrap();
            let start = Instant::now();
            let stream = loop {
                if let Ok(stream) = UnixStream::connect(&path) {
                    break stream;
                }
                assert!(
                    process.try_wait().unwrap().is_none()
                        && start.elapsed() < Duration::from_secs(5)
                );
                std::thread::sleep(Duration::from_millis(10));
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut d = Self {
                process,
                stream,
                term: Terminal::new(120, 36, 0),
            };
            d.run("new-session -s demo -n Zenith");
            let frame=d.ask(json!({"Display":{"opening":"desktop","size":[120,36,0,0],"color":true,"russian":false,"fresh":true}}));
            d.term.feed(frame.as_bytes());
            d.tick(b"");
            d
        }
        fn ask(&mut self, req: Value) -> String {
            Framing::Length.send(&mut self.stream, &req).unwrap();
            let val = Framing::Length
                .receive(std::io::BufReader::new(&mut self.stream))
                .unwrap();
            val["Ok"]["text"]
                .as_str()
                .unwrap_or_else(|| panic!("{req}: {val}"))
                .into()
        }
        fn run(&mut self, script: &str) -> String {
            self.ask(json!({"Run":script}))
        }
        fn tick(&mut self, key: &[u8]) {
            let delta = self.ask(json!({"Tick":{"key":key,"resize":null}}));
            self.term.feed(delta.as_bytes());
        }
        fn set(&mut self, key: &str, value: &str) {
            self.run(&format!("set-option -g {key} {value}"));
            self.tick(b"");
        }
        fn text(&self) -> String {
            self.term.grid().screen_copy(false)
        }
        fn row(&self, n: usize) -> String {
            self.term.grid().rows[n]
                .cells
                .iter()
                .map(|c| c.text.as_str())
                .collect()
        }
        fn prefix(&mut self, k: &[u8]) {
            self.tick(&[2]);
            self.tick(k);
        }
        fn stop(&mut self) {
            let start = Instant::now();
            while self.process.try_wait().unwrap().is_none() {
                assert!(
                    start.elapsed() < Duration::from_secs(4),
                    "relay outlived actor"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(self.process.wait().unwrap().success());
        }
    }
    // effect-witness: status
    // effect-witness: status-position
    // effect-witness: status-left
    // effect-witness: status-right
    // effect-witness: status-format[0]
    // effect-witness: status-format[1]
    // effect-witness: pane-border-status
    #[test]
    fn visible_status_and_pane_cells() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::start(root.path());
        d.set("status-left", "LEFT");
        d.set("status-right", "RIGHT");
        assert!(d.row(35).contains("LEFT RIGHT"), "{}", d.text());
        d.set("status", "off");
        assert!(!d.text().contains("LEFT"));
        d.set("status", "on");
        assert!(d.row(35).contains("LEFT"));
        d.set("status-position", "top");
        assert!(d.row(0).contains("LEFT RIGHT"));
        d.set("status-format[0]", "FIRST");
        d.set("status-format[1]", "SECOND");
        assert!(d.row(0).contains("FIRST") && !d.text().contains("SECOND"));
        d.set("status", "2");
        assert!(d.row(1).contains("SECOND"));
        d.set("status-position", "bottom");
        assert!(d.row(34).contains("FIRST") && d.row(35).contains("SECOND"));
        d.set("pane-border-status", "off");
        assert!(!d.text().contains("%0"));
        d.set("pane-border-status", "top");
        assert!(d.row(0).contains("%0"), "{}", d.text());
        d.set("pane-border-status", "bottom");
        assert!(d.row(33).contains("%0"));
    }
    // effect-witness: mode-keys
    #[test]
    fn copy_cursor_uses_active_table() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::start(root.path());
        d.set("mode-keys", "vi");
        d.prefix(b"[");
        let cursor = |d: &Display| {
            d.term
                .grid()
                .rows
                .iter()
                .enumerate()
                .find_map(|(y, row)| {
                    row.cells
                        .iter()
                        .position(|c| c.style.reverse)
                        .map(|x| (x, y))
                })
                .unwrap()
        };
        let (x, y) = cursor(&d);
        d.tick(b"l");
        d.tick(b"j");
        d.tick(&[2]);
        assert_eq!(cursor(&d), (x + 1, y + 1));
        d.set("mode-keys", "emacs");
        d.tick(b"h");
        assert_eq!(cursor(&d), (x + 1, y + 1));
        d.tick(&[2]);
        d.tick(&[16]);
        assert_eq!(cursor(&d), (x, y));
    }
    // effect-witness: repeat-time
    #[test]
    fn repeat_router_switches_desktops() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::start(root.path());
        d.run("new-window -n Second");
        for (ms, repeat) in [("0", false), ("10000", true)] {
            d.set("repeat-time", ms);
            let before = d.run("display-message -p #{window_id}");
            d.prefix(b"\x1b[C");
            assert_ne!(d.run("display-message -p #{window_id}"), before);
            d.tick(b"\x1b[C");
            assert_eq!(d.run("display-message -p #{window_id}") == before, repeat);
        }
    }
    // effect-witness: focus-follows-mouse
    #[test]
    fn hover_selects_only_when_enabled() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::start(root.path());
        d.run("split-window -h");
        d.set("focus-follows-mouse", "off");
        let before = d.run("display-message -p #{pane_id}");
        d.tick(b"\x1b[<35;10;12M");
        assert_eq!(d.run("display-message -p #{pane_id}"), before);
        d.set("focus-follows-mouse", "on");
        d.tick(b"\x1b[<35;11;12M");
        assert_ne!(d.run("display-message -p #{pane_id}"), before);
    }
    // effect-witness: switch-mode-match-style
    #[test]
    fn switcher_emphasis_changes_cells() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::start(root.path());
        d.set("switch-mode-match-style", "reverse");
        d.prefix(b"\t");
        d.tick(b"Z");
        let highlighted = |d: &Display| {
            d.term.grid().rows[17]
                .cells
                .iter()
                .find(|c| c.text == "Z")
                .unwrap_or_else(|| panic!("{}", d.text()))
                .style
                .reverse
        };
        assert!(highlighted(&d));
        d.set("switch-mode-match-style", "bold");
        assert!(!highlighted(&d));
    }
    // effect-witness: VMX-SET-001 mouse exit-unattached
    #[test]
    fn editor_survives_actor_and_relay_restart() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Display::start(root.path());
        d.prefix(b"T");
        for k in [b"a".as_slice(), b"\x1b[A", b"\r", b""] {
            d.tick(k);
        }
        assert!(d.text().contains("All tmux options"), "{}", d.text());
        for k in b"\r\x7f\x7foff\r" {
            d.tick(&[*k]);
        }
        assert_eq!(d.run("show-options -gv mouse").trim(), "off");
        d.run("set-option -g exit-unattached on");
        d.ask(json!("Detach"));
        d.stream.shutdown(std::net::Shutdown::Both).unwrap();
        d.stop();
        assert!(!root.path().join("run/live.sock").exists());
        let mut next = Display::start(root.path());
        assert_eq!(next.run("show-options -gv mouse").trim(), "off");
    }
}
