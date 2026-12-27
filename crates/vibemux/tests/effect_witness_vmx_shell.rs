#![deny(unsafe_code)]
#[path = "../src/prefs_test.rs"]
mod prefs_test;
use vibe_mux::{protocol::*, server::*};
use vibemux::services::settings::VibemuxSettings;
// effect-witness: vibemux.*
#[test]
fn layered_user_edit_never_promotes_repository_commands() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    let home = repo.join("user");
    let path = home.join("settings.toml");
    std::fs::create_dir(repo.join(".git")).unwrap();
    for (layer, cmd) in [("L2", "shared"), ("L3", "local")] {
        prefs_test::set(
            repo,
            &home,
            "vibemux.grids",
            &format!(r#"{{dev={{start_cmd="{cmd}"}}}}"#),
            layer,
        );
        if layer == "L2" {
            assert_eq!(
                VibemuxSettings::load_for_dir("", repo)
                    .unwrap()
                    .start_cmd("dev"),
                None
            );
            prefs_test::set(
                repo,
                &home,
                "vibemux.trusted_repos",
                &serde_json::json!([repo.canonicalize().unwrap()]).to_string(),
                "L1",
            );
        }
        assert_eq!(
            VibemuxSettings::load_for_dir(&std::fs::read_to_string(&path).unwrap(), repo)
                .unwrap()
                .start_cmd("dev"),
            Some(cmd)
        );
    }
    prefs_test::set(repo, &home, "vibemux.grids", "{personal={rows=1}}", "L1");
    let saved = std::fs::read_to_string(path).unwrap();
    let standalone = VibemuxSettings::load_user(&saved).unwrap();
    assert!(standalone.effective().grids.contains_key("personal"));
    assert!(!standalone.effective().grids.contains_key("dev"));
    assert_eq!(
        VibemuxSettings::load_for_dir(&saved, repo)
            .unwrap()
            .start_cmd("dev"),
        Some("local")
    );
}
// effect-witness: window-size
#[test]
fn desktop_geometry_uses_all_four_window_policies() {
    struct Host;
    impl ClientHostFactory for Host {
        fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
            Box::new(Host)
        }
    }
    impl ClientHost for Host {
        fn render(&mut self, _: std::sync::Arc<ModelSnapshot>, _: Surfaces) -> Effects {
            Default::default()
        }
    }
    for (policy, expected) in [
        ("latest", 100),
        ("largest", 120),
        ("smallest", 60),
        ("manual", 80),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let server =
            Server::start_with_config(&tmp.path().join("ipc"), vec![], Box::new(Host), None)
                .unwrap();
        let mut ctl = Client::connect(&server.endpoint).unwrap();
        ctl.execute("new-session -s desk").unwrap();
        let attach = |cols| {
            Client::attach(
                &server.endpoint,
                SessionId(0),
                ClientCapabilities {
                    size: TermSize::cells(cols, 24),
                    read_only: false,
                    ignore_size: false,
                    tier_t3: true,
                    is_ui_client: true,
                    label: String::new(),
                },
            )
            .unwrap()
            .0
        };
        let mut a = attach(80);
        a.execute(&format!("set-option -g window-size {policy}"))
            .unwrap();
        a.resize(TermSize::cells(120, 24)).unwrap();
        let _b = attach(60);
        let mut c = attach(100);
        c.input(b"\x02r").unwrap();
        let width = c.execute("display-message -p '#{window_width}'").unwrap();
        assert_eq!(width.trim(), expected.to_string(), "{policy}");
    }
}

// Exercise the real relay and decode its incremental ANSI deltas, not snapshots
// of the option map. Each server owns a private config and socket directory.
#[cfg(unix)]
mod live {
    mod interactive;
    use super::VibemuxSettings;
    use serde_json::{Value, json};
    use std::{
        os::unix::net::UnixStream,
        process::{Child, Command},
        time::{Duration, Instant},
    };
    use vibe_mux::{ipc::Framing, term::Terminal};
    #[test]
    fn real_child_exit_101_renders_surface_and_overlay() {
        let tmp = tempfile::tempdir().unwrap();
        let mut d = Display::start(tmp.path());
        d.set("remain-on-exit", "on");
        d.tick(b"exit 101\r");
        let start = Instant::now();
        loop {
            d.tick(b"");
            let text = d.text();
            if text.contains("× 101")
                && text.contains("Exit code 101 · R — restart · Enter — close")
            {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "{text}");
            std::thread::sleep(Duration::from_millis(15));
        }
        for (key, label) in [
            (b"\x1b[B".as_slice(), "All windows"),
            (b"\x1b[A", "All desktops"),
            (b"\t", "Tab — next"),
        ] {
            d.prefix(key);
            d.tick(b"");
            let overlay = (3..33).map(|row| d.row(row)).collect::<Vec<_>>().join("\n");
            assert!(
                d.text().contains(label)
                    && (overlay.contains("× 101") || overlay.contains("code 101")),
                "{label}: {}",
                d.text()
            );
            d.tick(b"\x1b");
        }
    }
    #[test]
    fn live_keys_and_option_sources() {
        let tmp = tempfile::tempdir().unwrap();

        let mut d = Display::start(tmp.path());
        d.set("repeat-time", "800");
        d.prefix(b"T");
        for k in [b"a".as_slice(), b"\x1b[A", b"\r", b""] {
            d.tick(k);
        }
        for k in b"/direct_keys\r\x7f\x7f\x7f\x7f\x7ftrue\r" {
            d.tick(&[*k]);
        }
        d.tick(b"\x1b");
        d.tick(b"\x1b");
        d.tick(b"\x1b");
        d.prefix(b"T");
        d.tick(b"a");
        d.tick(b"\x1b[B");
        d.tick(b"");
        let keys = d.text();
        assert!(keys.contains("0.8 s") && keys.contains("enabled"), "{keys}");
        d.tick(b"\x1b[A");
        d.tick(b"\r");
        d.tick(b"");
        for k in b"/repeat-time" {
            d.tick(&[*k]);
        }
        let text = d.text();
        assert!(
            text.contains("-g repeat-time")
                && text
                    .split_once("vibemux.conf:")
                    .is_some_and(|(_, line)| { line.starts_with(|c: char| c.is_ascii_digit()) })
                && text.contains("/ filter"),
            "{text}"
        );
        for k in b"\r\x7f\x7f\x7f650\r" {
            d.tick(&[*k]);
        }
        assert_eq!(d.run("show-options -gv repeat-time").trim(), "650");
        d.tick(b"");
        assert!(d.text().contains("650"));
    }
    // effect-witness: vibemux.trusted_repos vibemux.grids vibemux.*
    #[test]
    fn grid_trust_requires_explicit_gallery_action() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join(".git")).unwrap();
        let home = root.join("user");
        for (layer, command) in [("L2", "shared"), ("L3", "local")] {
            super::prefs_test::set(
                root,
                &home,
                "vibemux.grids",
                &format!(
                    r#"{{dev={{cols=1,rows=1,start_cmd="{command}",slots=[{{col=0,row=0,col_span=1,row_span=1,start_cmd="touch {command} ; cat"}}]}}}}"#
                ),
                layer,
            );
        }
        let read = || {
            VibemuxSettings::load_for_dir(
                &std::fs::read_to_string(root.join("user/settings.toml")).unwrap_or_default(),
                root,
            )
            .unwrap()
        };
        for (toggle, trusted) in [(false, false), (true, true), (true, false)] {
            let mut d = Display::start(root);
            d.open_grids();
            if toggle {
                d.tick(b"T");
                d.tick(b"");
            }
            let prompt = if trusted {
                "Revoke trust"
            } else {
                "Trust grid commands"
            };
            assert!(d.text().contains(prompt), "{}", d.text());
            let prefs = read();
            assert_eq!(prefs.start_cmd("dev"), trusted.then_some("local"));
            assert_eq!(
                prefs.effective().grids["dev"].layout["slots"]
                    .as_array()
                    .unwrap()[0]
                    .get("start_cmd")
                    .is_some(),
                trusted
            );
            d.apply_grid(&root.join("local"), trusted);
            assert!(!root.join("shared").exists());
            if trusted {
                std::fs::remove_file(root.join("local")).unwrap();
            }
        }
    }
    #[test]
    fn settings_mouse_toggle_overrides_shared_layer() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join(".git")).unwrap();
        super::prefs_test::set(root, &root.join("user"), "vibemux.mouse", "false", "L2");
        let shared = root.join(".vibe/settings.toml");
        let before = std::fs::read(&shared).unwrap();
        let mut d = Display::start(root);
        assert_eq!(d.run("show-options -gv mouse").trim(), "off");
        d.prefix(b"T");
        d.tick(b"a");
        for _ in 0..5 {
            d.tick(b"\x1b[B");
        }
        d.tick(b"\r");
        d.tick(b"");
        assert_eq!(d.run("show-options -gv mouse").trim(), "on");
        let reset = |d: &mut Display, file: &str, expected: &str| {
            for k in [b"\x1b[3~".as_slice(), b"\t", b"\r", b""] {
                d.tick(k);
            }
            assert_eq!(d.run("show-options -gv mouse").trim(), expected);
            assert!(
                vibe_settings::loader::load_layer(&root.join(file))
                    .unwrap()
                    .get("vibemux")
                    .and_then(|v| v.get("mouse"))
                    .is_none()
            );
        };
        reset(&mut d, ".vibe/settings.local.toml", "off");
        assert_eq!(std::fs::read(&shared).unwrap(), before);
        assert!(!root.join("user/settings.toml").exists());
        std::fs::remove_file(shared).unwrap();
        d.run("set-option -g mouse off");
        d.tick(b"");
        assert!(root.join("user/settings.toml").exists());
        reset(&mut d, "user/settings.toml", "on");
    }
    #[test]
    fn personal_grid_starts_without_repository() {
        for slot in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let cmd = r#"start_cmd="touch personal ; cat","#;
            let (top, nested) = if slot { ("", cmd) } else { (cmd, "") };
            super::prefs_test::set(
                root,
                &root.join("user"),
                "vibemux.grids",
                &format!(
                    "{{dev={{{top}cols=1,rows=1,slots=[{{{nested}col=0,row=0,col_span=1,row_span=1}}]}}}}"
                ),
                "L1",
            );
            let mut d = Display::start(root);
            d.open_grids();
            d.apply_grid(&root.join("personal"), true);
        }
    }
    impl Display {
        fn open_grids(&mut self) {
            self.prefix(b"T");
            self.tick(b"a");
            for _ in 0..8 {
                self.tick(b"\x1b[B");
            }
            self.tick(b"\r");
            self.tick(b"");
            assert!(self.text().contains("dev"), "{}", self.text());
        }
        fn apply_grid(&mut self, marker: &std::path::Path, expected: bool) {
            self.tick(b"\r");
            let start = Instant::now();
            loop {
                self.tick(b"");
                if expected && marker.exists() {
                    break;
                }
                if !expected {
                    assert!(!marker.exists());
                    if start.elapsed() >= Duration::from_millis(300) {
                        break;
                    }
                }
                assert!(start.elapsed() < Duration::from_secs(3), "{}", self.text());
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!self.text().contains("Trust grid commands"));
        }
    }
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
            Self::localized(root, false)
        }
        fn localized(root: &std::path::Path, russian: bool) -> Self {
            let path = root.join("run/live.sock");
            let mut process = Command::new(env!("CARGO_BIN_EXE_vibemux"))
                .env_clear()
                .env("HOME", root)
                .env("VIBE_SETTINGS", root.join("user"))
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
            let frame=d.ask(json!({"Display":{"opening":"desktop","size":[120,36,0,0],"color":true,"russian":russian,"fresh":true}}));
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
        d.set("status-left", "WEST");
        d.set("status-right", "EAST");
        assert!(d.row(35).contains("WEST EAST"));
        d.set("status-left", "LEFT");
        assert!(d.row(35).contains("LEFT EAST"));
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
