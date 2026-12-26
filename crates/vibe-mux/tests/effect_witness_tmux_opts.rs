#![deny(unsafe_code)]
#![cfg(unix)]
use std::{
    path::Path,
    sync::{Arc, Mutex},
    thread::sleep,
    time::{Duration, Instant},
};
use vibe_mux::{bus::formats::FormatContext, model::options::*, protocol::*, server::*};
#[derive(Default, Clone)]
struct Probe(Arc<Mutex<(Option<Arc<ModelSnapshot>>, Vec<Vec<u8>>)>>);
impl ClientHostFactory for Probe {
    fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
        Box::new(self.clone())
    }
}
impl ClientHost for Probe {
    fn render(&mut self, m: Arc<ModelSnapshot>, _: Surfaces) -> Effects {
        self.0.lock().unwrap().0 = Some(m);
        Default::default()
    }
    fn event(&mut self, input: &[u8], m: Arc<ModelSnapshot>, s: Surfaces) -> Effects {
        self.0.lock().unwrap().1.push(input.to_owned());
        self.render(m, s)
    }
}
struct Fixture {
    client: Client,
    server: Server,
    probe: Probe,
}
impl Fixture {
    fn new(root: &Path) -> Self {
        let probe = Probe::default();
        let server = Server::start_with_config(
            &root.join("ipc"),
            vec![],
            Box::new(probe.clone()),
            Some(root.join("vibemux.conf")),
        )
        .unwrap();
        let client = Client::connect(&server.endpoint).unwrap();
        Self {
            client,
            server,
            probe,
        }
    }
    fn run(&mut self, script: &str) -> String {
        self.client
            .execute(script)
            .unwrap_or_else(|e| panic!("{script}: {e}"))
    }
    fn attach(&self, x: u16) -> Client {
        Client::attach(
            &self.server.endpoint,
            SessionId(0),
            ClientCapabilities {
                size: TermSize::cells(x, 24),
                tier_t3: false,
                read_only: false,
                ignore_size: false,
                is_ui_client: true,
                label: format!("test{x}"),
            },
        )
        .unwrap()
        .0
    }
    fn start(&mut self) {
        self.run("new-session -d -s demo cat");
    }
    fn opts(&mut self) -> OptionStore {
        self.start();
        let _c = self.attach(80);
        self.probe.0.lock().unwrap().0.as_ref().unwrap().sessions[&SessionId(0)]
            .options
            .clone()
    }
    fn until(&mut self, cmd: &str, needle: &str) {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let out = self.run(cmd);
            if out.contains(needle) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{cmd} expected {needle:?}, got {out:?}"
            );
            sleep(Duration::from_millis(10));
        }
    }
    fn event(&mut self, input: &[u8]) -> bool {
        let mut c = self.attach(80);
        c.input(input).unwrap();
        self.probe.0.lock().unwrap().1.iter().any(|e| e == input)
    }
}
// Change the same key on disk between trials, then construct a fresh actor for each observation.
fn effects<T: PartialEq + std::fmt::Debug>(
    key: &str,
    a: &str,
    b: &str,
    observe: impl Fn(&mut Fixture) -> T,
) -> [T; 2] {
    let dir = tempfile::tempdir().unwrap();
    let observations = [a, b].map(|v| {
        {
            let mut f = Fixture::new(dir.path());
            f.run(&format!("set-option -g {key} '{v}'"));
        }
        let mut f = Fixture::new(dir.path());
        assert_eq!(f.run(&format!("show-options -gv {key}")), format!("{v}\n"));
        observe(&mut f)
    });
    assert_ne!(observations[0], observations[1]);
    observations
}
fn rows(f: &mut Fixture) -> Vec<(u16, String)> {
    let mut ctx = FormatContext::default();
    ctx.set("session_name", "demo");
    f.opts().status_rows(24, &ctx)
}
// effect-witness: mouse
#[test]
fn mouse() {
    assert_eq!(
        effects("mouse", "off", "on", |f| {
            f.start();
            f.event(b"\x1b[<0;2;2M")
        }),
        [false, true]
    );
}
// effect-witness: history-limit
#[test]
fn history() {
    effects("history-limit", "1", "10", |f| {
        f.run("new-session -d 'seq 1 32; cat'");
        f.until("capture-pane -p", "32");
        f.run("capture-pane -p -S -100").lines().count()
    });
}
// effect-witness: status
#[test]
fn status() {
    assert_eq!(effects("status", "off", "3", |f| rows(f).len()), [0, 3]);
}
// effect-witness: status-position
#[test]
fn position() {
    assert_eq!(
        effects("status-position", "top", "bottom", |f| rows(f)[0].0),
        [0, 23]
    );
}
// effect-witness: status-left
#[test]
fn left() {
    assert_eq!(
        effects("status-left", "a#{session_name}", "b#{session_name}", |f| {
            rows(f).remove(0).1
        }),
        ["ademo", "bdemo"]
    );
}
// effect-witness: status-right
#[test]
fn right() {
    assert_eq!(
        effects(
            "status-right",
            "#{session_name}1",
            "#{session_name}2",
            |f| rows(f).remove(0).1
        ),
        ["demo1", "demo2"]
    );
}
// effect-witness: status-format[]
#[test]
fn format() {
    assert_eq!(
        effects(
            "status-format[1]",
            "a#{session_name}",
            "b#{session_name}",
            |f| {
                f.run("set -g status 2");
                rows(f).remove(1).1
            }
        ),
        ["ademo", "bdemo"]
    );
}
// effect-witness: mode-keys
#[test]
fn motion() {
    assert_eq!(
        effects("mode-keys", "vi", "emacs", |f| f.opts().copy_motion("k")),
        [Some((0, -1)), None]
    );
}
// effect-witness: synchronize-panes
#[test]
fn synchronize() {
    assert_eq!(
        effects("synchronize-panes", "off", "on", |f| {
            f.start();
            f.run("split-window -h cat; send-keys -l hello");
            f.until("capture-pane -p", "hello");
            f.run("send-keys -t %0 -l done");
            f.until("capture-pane -p -t %0", "done");
            f.run("capture-pane -p -t %0").contains("hello")
        }),
        [false, true]
    );
}
// effect-witness: escape-time
#[test]
fn escape() {
    assert_eq!(
        effects("escape-time", "0", "500", |f| {
            f.start();
            let mut c = f.attach(80);
            c.input(b"\x1b").unwrap();
            c.input(b"[A").unwrap();
            f.probe.0.lock().unwrap().1.len()
        }),
        [2, 1]
    );
}
// effect-witness: set-clipboard
#[test]
fn clipboard() {
    assert_eq!(
        effects("set-clipboard", "external", "on", |f| {
            f.run(r#"new-session -d 'printf "\033]52;c;YWJj\007ready"; cat'"#);
            f.until("capture-pane -p", "ready");
            f.client.execute("show-buffer").ok()
        }),
        [None, Some("abc".into())]
    );
}
// effect-witness: focus-events
#[test]
fn focus() {
    assert_eq!(
        effects("focus-events", "off", "on", |f| {
            f.run(r#"new-session -d 'printf "\033[?1004hready"; cat'"#);
            f.until("capture-pane -p", "ready");
            f.event(b"\x1b[I")
        }),
        [false, true]
    );
}
// effect-witness: monitor-activity
#[test]
fn activity() {
    assert_eq!(
        effects("monitor-activity", "off", "on", |f| {
            f.start();
            f.run("send-keys -l ready");
            f.until("capture-pane -p", "ready");
            f.run("display-message -p '#{window_activity_flag}'")
        }),
        ["0\n", "1\n"]
    );
}
// effect-witness: monitor-silence
#[test]
fn silence() {
    assert_eq!(
        effects("monitor-silence", "0", "1", |f| {
            f.start();
            sleep(Duration::from_millis(1150));
            f.run("display-message -p '#{window_silence_flag}'")
        }),
        ["0\n", "1\n"]
    );
}
// effect-witness: repeat-time
#[test]
fn repeat() {
    assert_eq!(
        effects("repeat-time", "20", "200", |f| f
            .opts()
            .repeat_allowed(Duration::from_millis(100))),
        [false, true]
    );
}
// effect-witness: focus-follows-mouse
#[test]
fn hover() {
    assert_eq!(
        effects("focus-follows-mouse", "off", "on", |f| {
            f.start();
            f.run("split-window -h cat");
            f.event(b"\x1b[<35;2;2M");
            f.run("display-message -p '#{pane_id}'")
        }),
        ["%1\n", "%0\n"]
    );
}
// effect-witness: default-size
#[test]
fn size() {
    assert_eq!(
        effects("default-size", "63x20", "99x30", |f| {
            f.start();
            f.run("display-message -p '#{window_width}x#{window_height}'")
        }),
        ["63x20\n", "99x30\n"]
    );
}
// effect-witness: aggressive-resize
#[test]
fn aggressive() {
    assert_eq!(
        effects("aggressive-resize", "off", "on", |f| {
            f.start();
            f.run("new-window -d cat; set -gw window-size largest");
            let _a = f.attach(120);
            f.run("display-message -p -t :1 '#{window_width}'")
        }),
        ["120\n", "80\n"]
    );
}
fn encoded(f: &mut Fixture) -> String {
    f.run("new-session -d 'stty raw -echo; printf ready; od -An -tx1 -N 8; printf complete; cat'");
    f.until("capture-pane -p", "ready");
    f.run("send-keys C-a; send-keys -l xxxxxxxx");
    f.until("capture-pane -p", "complete");
    f.run("capture-pane -p")
}
// effect-witness: extended-keys
#[test]
fn extended() {
    let [plain, ext] = effects("extended-keys", "off", "always", encoded);
    assert!(plain.contains("01 78") && ext.contains("1b 5b"));
}
// effect-witness: extended-keys-format
#[test]
fn extended_format() {
    let [xterm, csi] = effects("extended-keys-format", "xterm", "csi-u", |f| {
        f.run("set -s extended-keys always");
        encoded(f)
    });
    assert!(xterm.contains("1b 5b 32 37") && csi.contains("1b 5b 39 37"));
}
// effect-witness: exit-empty
#[test]
fn empty() {
    assert_eq!(
        effects("exit-empty", "off", "on", |f| {
            f.start();
            f.run("kill-session");
            f.client.execute("show -gv status").is_ok()
        }),
        [true, false]
    );
}
// effect-witness: exit-unattached
#[test]
fn unattached() {
    assert_eq!(
        effects("exit-unattached", "off", "on", |f| {
            f.start();
            f.attach(80).detach().unwrap();
            f.client.execute("show -gv status").is_ok()
        }),
        [true, false]
    );
}
// effect-witness: automatic-rename
#[test]
fn rename() {
    assert_eq!(
        effects("automatic-rename", "off", "on", |f| {
            f.run(r#"new-session -d 'printf "\033]2;renamed\007ready"; cat'"#);
            f.until("capture-pane -p", "ready");
            f.run("display-message -p '#{window_name}'").trim() == "renamed"
        }),
        [false, true]
    );
}
// effect-witness: switch-mode-match-style
#[test]
fn highlight() {
    assert_eq!(
        effects("switch-mode-match-style", "bold", "reverse", |f| {
            let o = f.opts();
            let (range, style) = o.switch_match("editor", "dit").unwrap();
            assert_eq!(range, 1..4);
            style.to_owned()
        }),
        ["bold", "reverse"]
    );
}
// effect-witness: main-pane-width
#[test]
fn width() {
    assert_eq!(
        effects("main-pane-width", "20", "40", |f| {
            f.start();
            f.run("split-window -h cat; select-layout main-vertical; display-message -p -t %0 '#{pane_width}'")
        }),
        ["20\n", "40\n"]
    );
}
// effect-witness: main-pane-height
#[test]
fn height() {
    assert_eq!(
        effects("main-pane-height", "6", "12", |f| {
            f.start();
            f.run("split-window cat; select-layout main-horizontal; display-message -p -t %0 '#{pane_height}'")
        }),
        ["6\n", "12\n"]
    );
}
// effect-witness: pane-border-status
#[test]
fn border() {
    assert_eq!(
        effects("pane-border-status", "off", "bottom", |f| f
            .opts()
            .pane_border_status()),
        [PaneBorderStatus::Off, PaneBorderStatus::Bottom]
    );
}

#[test]
fn scoped_restart_unset_and_preservation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vibemux.conf");
    let keep = "# user notes\nset -g @extra keep\n";
    std::fs::write(&path, keep).unwrap();
    {
        let mut f = Fixture::new(dir.path());
        f.start();
        f.run(r#"set -g status-left "O'Neil; #S"; set -g mouse on; set mouse off; set -w pane-border-status bottom; set -p mode-keys vi"#);
        let before = std::fs::read(&path).unwrap();
        assert!(f.client.execute("set -g history-limit -1").is_err());
        assert!(f.client.execute("set -g status-format[5] nope").is_err());
        assert_eq!(before, std::fs::read(&path).unwrap());
    }
    {
        let mut f = Fixture::new(dir.path());
        let o = f.opts();
        assert_eq!(o.value("status-left"), "O'Neil; #S");
        assert_eq!(o.value("mouse"), "off");
        assert_eq!(o.pane_border_status(), PaneBorderStatus::Bottom);
        assert_eq!(o.copy_motion("k"), Some((0, -1)));
        f.run("set -u mouse; set -wu pane-border-status; set -pu mode-keys");
    }
    let mut f = Fixture::new(dir.path());
    let o = f.opts();
    assert_eq!(o.value("mouse"), "on");
    assert_eq!(o.pane_border_status(), PaneBorderStatus::Top);
    assert_eq!(o.copy_motion("k"), None);
    assert!(std::fs::read_to_string(path).unwrap().starts_with(keep));
    assert_eq!(list_all().count(), 27);
}
