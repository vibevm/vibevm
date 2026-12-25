#![deny(unsafe_code)]
use std::{path::PathBuf, sync::Arc};
use vibe_mux::{
    protocol::{ClientId, ModelSnapshot},
    server::{Client, ClientHost, ClientHostFactory, Effects, Server, Surfaces},
};
struct Headless;
impl ClientHostFactory for Headless {
    fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
        Box::new(Headless)
    }
}
impl ClientHost for Headless {
    fn render(&mut self, _: Arc<ModelSnapshot>, _: Surfaces) -> Effects {
        Default::default()
    }
}
struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
struct Fixture {
    client: Client,
    _server: Server,
    _root: Root,
}
impl Fixture {
    fn new() -> Self {
        #[cfg(unix)]
        let tmp = PathBuf::from("/tmp").canonicalize().unwrap();
        #[cfg(windows)]
        let tmp = std::env::temp_dir();
        let path = tmp.join(format!("vmx-{}", &vibe_mux::nonce().unwrap()[..16]));
        vibe_mux::private(&path).unwrap();
        let root = Root(path);
        let server = Server::start(&root.0, vec![], Box::new(Headless)).unwrap();
        let client = Client::connect(&server.endpoint).unwrap();
        Self {
            client,
            _server: server,
            _root: root,
        }
    }
    fn run(&mut self, s: &str) -> String {
        self.client
            .execute(s)
            .unwrap_or_else(|e| panic!("{s}: {e}"))
    }
}
const PANES: &str = "list-panes -a -F '#{window_index}:#{pane_index}:#{pane_id}:#{pane_width}x#{pane_height}:#{pane_active}'";
#[test]
fn command_surface() {
    let mut f = Fixture::new();
    assert_eq!(f.run("start-server; new-session -d -s lab -n one -x 80 -y 24 -P -F '#{session_id}:#{window_id}:#{pane_id}'"),"$0:@0:%0\n");
    assert_eq!(
        f.run("has-session -t lab; list-sessions -F '#{session_name}:#{session_windows}'"),
        "lab:1\n"
    );
    assert_eq!(
        f.run("show-options -gv base-index; show-options -wv pane-border-status"),
        "0\noff\n"
    );
    f.run("rename-session demo; attach-session -t demo; refresh-client -C 100x32");
    assert_eq!(f.run("show-options -wv pane-border-status; list-clients -F '#{client_width}x#{client_height}'"),"top\n100x32\n");
    assert_eq!(&f.client.snapshot().unwrap().pty[..2], &[100, 32]);
    f.run("new-session -d -s second; switch-client -t second; switch-client -t demo; kill-session -t second; detach-client");
    assert!(f.client.execute("has-session -t second").is_err());
    f.run("new-window -n two; previous-window; next-window; last-window; select-window -t :1; rename-window other; move-window -s :1 -t :3; swap-window -s :0 -t :3");
    assert_eq!(
        f.run("list-windows -F '#{window_index}:#{window_name}'"),
        "0:other\n3:one\n"
    );
    f.run("kill-window -t :0; resize-window -x 90 -y 30; split-window -h -p 30");
    assert_eq!(
        f.run(
            "resize-pane -x 28; list-panes -F '#{pane_width}'; display-message -p '#{pane_height}'"
        ),
        "61\n28\n30\n"
    );
    assert_eq!(f.run("select-pane -L; select-pane -T left; last-pane; select-pane -L; display-message -p '#{pane_title}'"),"left\n");
    assert_eq!(
        f.run("resize-pane -Z; display-message -p '#{pane_width}'; resize-pane -Z"),
        "90\n"
    );
    f.run("swap-pane -s %0 -t %3; rotate-window -U; break-pane -d -s %3; join-pane -v -s %3 -t %0; select-layout even-vertical");
    assert_eq!(f.run(PANES), "3:0:%0:90x15:0\n3:1:%3:90x14:1\n");
    assert_eq!(f.run("display-panes").lines().count(), 2);
    f.run("set-option -g @demo yes; set-option -go @demo ignored; set-option -p @demo local");
    assert_eq!(
        f.run("show-options -pv @demo; set-option -pu @demo; show-options -gv @demo"),
        "local\nyes\n"
    );
    assert_eq!(
        f.run("set-environment HELLO world; show-environment HELLO"),
        "HELLO=world\n"
    );
    assert_eq!(f.run("set-buffer -b msg sample; list-buffers -F '#{buffer_name}:#{buffer_size}'; show-buffer -b msg"),"msg:6\nsample");
    f.run("paste-buffer -b msg; delete-buffer -b msg; send-keys -l text; send-keys C-c; send-prefix; respawn-pane -k");
    assert!(f.run("list-keys").contains("send-prefix"));
    assert_eq!(f.run("capture-pane -p -S 0 -E 1").lines().count(), 2);
    f.run("kill-pane -t %3; kill-server");
}
#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        process::Command,
        time::{Duration, Instant},
    };
    fn tmux_bin() -> Option<PathBuf> {
        for candidate in ["tmux", "/opt/homebrew/bin/tmux", "/usr/local/bin/tmux"] {
            if Command::new(candidate)
                .arg("-V")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return Some(PathBuf::from(candidate));
            }
        }
        None
    }
    struct Reference<'a>(&'a Root, String, PathBuf);
    impl Reference<'_> {
        fn cmd(&self) -> Command {
            let mut cmd = Command::new(&self.2);
            cmd.env_remove("TMUX")
                .env_remove("TMUX_PANE")
                .env("TMUX_TMPDIR", &self.0.0)
                .args(["-L", &self.1, "-f", "/dev/null"]);
            cmd
        }
        fn run(&self, args: &[&str]) -> String {
            let output = self
                .cmd()
                .args(args)
                .output()
                .expect("tmux is required on Unix");
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        }
    }
    impl Drop for Reference<'_> {
        fn drop(&mut self) {
            let _ = self.cmd().arg("kill-server").output();
        }
    }
    fn wait(mut capture: impl FnMut() -> String, needle: &str) -> String {
        let start = Instant::now();
        loop {
            let s = capture();
            if s.contains(needle) {
                return s;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "waiting for {needle:?}: {s:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn live_tmux() {
        let Some(tmux) = tmux_bin() else {
            #[cfg(target_os = "linux")]
            panic!("tmux is required on Linux");
            #[cfg(not(target_os = "linux"))]
            return;
        };
        let mut f = Fixture::new();
        let reference = Reference(&f._root, format!("diff-{}", std::process::id()), tmux);
        let run = |client: &mut Client, args: &[&str]| {
            let script = args
                .iter()
                .map(|s| format!("'{s}'"))
                .collect::<Vec<_>>()
                .join(" ");
            let actual = client
                .execute(&format!("-L {} -f /dev/null {script}", reference.1))
                .unwrap_or_else(|e| panic!("{args:?}: {e}"));
            assert_eq!(actual, reference.run(args), "{args:?}");
        };
        let client = &mut f.client;
        run(
            client,
            &[
                "new-session",
                "-d",
                "-s",
                "lab",
                "-n",
                "first",
                "-x",
                "80",
                "-y",
                "24",
                "-P",
                "-F",
                "#{session_id} #{window_id} #{pane_id}",
                "stty -echo; echo READY; exec cat",
            ],
        );
        let capture = ["capture-pane", "-p"];
        assert_eq!(
            wait(|| client.execute("capture-pane -p").unwrap(), "READY"),
            wait(|| reference.run(&capture), "READY")
        );
        for args in [
            &[
                "list-sessions",
                "-F",
                "#{session_name}:#{session_windows}:#{session_attached}",
            ][..],
            &[
                "list-windows",
                "-F",
                "#{window_index}:#{window_name}:#{window_active}",
            ],
            &[
                "display-message",
                "-p",
                "#{session_name}:#{window_index}.#{pane_index}",
            ],
            &["show-options", "-gv", "base-index"],
            &["set-option", "-g", "@sample", "green"],
            &["show-options", "-gv", "@sample"],
            &["set-buffer", "-b", "buf", "hello"],
            &["show-buffer", "-b", "buf"],
            &["paste-buffer", "-b", "buf"],
            &["send-keys", "-l", " world"],
            &["send-keys", "Enter"],
        ] {
            run(client, args)
        }
        assert_eq!(
            wait(|| client.execute("capture-pane -p").unwrap(), "hello world"),
            wait(|| reference.run(&capture), "hello world")
        );
        let panes = [
            "list-panes",
            "-a",
            "-F",
            "#{window_index}:#{pane_index}:#{pane_id}:#{pane_width}x#{pane_height}:#{pane_active}",
        ];
        for args in [
            &[
                "split-window",
                "-h",
                "-l",
                "30",
                "-P",
                "-F",
                "#{pane_id}",
                "cat",
            ][..],
            &["resize-pane", "-t", "%1", "-x", "20"],
            &["swap-pane", "-s", "%0", "-t", "%1"],
            &["break-pane", "-d", "-s", "%1"],
            &["join-pane", "-h", "-s", "%1", "-t", "%0"],
        ] {
            run(client, args);
            run(client, &panes)
        }
        for layout in [
            "even-horizontal",
            "even-vertical",
            "main-horizontal",
            "main-vertical",
            "tiled",
        ] {
            run(client, &["select-layout", layout]);
            run(client, &panes)
        }
        for mode in ["on", "off"] {
            run(client, &["set-option", "-g", "allow-passthrough", mode]);
            run(client, &["show-options", "-gv", "allow-passthrough"])
        }
    }
    #[test]
    fn live_passthrough() {
        let mut f = Fixture::new();
        f.run(r#"new-session -d -s dcs 'stty -echo; echo READY; while read line; do printf "\033Ptmux;%s\033\\done%s\n" "$line" "$line"; done'"#);
        wait(|| f.run("capture-pane -p"), "READY");
        f.run("set-option -g allow-passthrough off; send-keys OFF Enter");
        let off = wait(|| f.run("capture-pane -p"), "doneOFF");
        assert!(!off.contains("OFFdone"));
        f.run("set-option -g allow-passthrough on; send-keys ON Enter");
        let on = wait(|| f.run("capture-pane -p"), "doneON");
        assert!(on.contains("ONdoneON"), "{on:?}");
        assert!(on.contains("doneOFF"));
    }
}

#[test]
fn command_resolution() {
    let mut f = Fixture::new();
    f.run("new -d -s lab; a -t lab");
    assert_eq!(f.run("display -p '#{session_name}'"), "lab\n");
    for (input, candidates) in [
        ("n", "new-session, new-window, next-window"),
        ("p", "paste-buffer, previous-window"),
        (
            "l",
            "last-pane, last-window, list-buffers, list-clients, list-keys, list-panes, list-sessions, list-windows",
        ),
    ] {
        assert_eq!(
            f.client.execute(input).unwrap_err().to_string(),
            format!("ambiguous command: {input}, could be: {candidates}")
        );
    }
}

#[cfg(unix)]
#[test]
fn command_remains_and_respawns_while_tui_closes() {
    let mut f = Fixture::new();
    f.run("new-session -d -s lab 'exit 37'; set-option -p remain-on-exit on; split-window 'exit 23'; set-option -p remain-on-exit off");
    let status = "list-panes -a -F '#{pane_dead}:#{pane_dead_status}'";
    let start = std::time::Instant::now();
    while f.run(status).trim() != "1:37" {
        assert!(start.elapsed().as_secs() < 5, "{}", f.run(status));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    f.run("respawn-pane -k -t %0 'sleep 10'");
    assert_eq!(f.run(status).trim(), "0:");
}

#[cfg(unix)]
#[test]
fn default_exit_removes_last_window_of_session() {
    let mut f = Fixture::new();
    f.run("new-session -d -s survivor; new-session -d -s transient 'exit 0'");
    let start = std::time::Instant::now();
    while f.run("list-sessions -F '#{session_name}'").trim() != "survivor" {
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(f.run("list-panes -a -F '#{pane_id}'").trim(), "%0");
}
