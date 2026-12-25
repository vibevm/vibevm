#![cfg(unix)]
#![deny(unsafe_code)]

use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use vibe_mux::{daemon::spawn::PtyCommandSpec, protocol::*, server::*};

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Option<(Arc<ModelSnapshot>, Surfaces)>>>);
impl ClientHostFactory for Capture {
    fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
        Box::new(self.clone())
    }
}
impl ClientHost for Capture {
    fn render(&mut self, model: Arc<ModelSnapshot>, surfaces: Surfaces) -> Effects {
        *self.0.lock().unwrap() = Some((model, surfaces));
        Default::default()
    }
}
impl Capture {
    fn read(&self, client: &mut Client) -> (Arc<ModelSnapshot>, Surfaces) {
        client.snapshot().unwrap();
        self.0.lock().unwrap().take().unwrap()
    }
}
fn attach(server: &Server, label: &str, cols: u16, rows: u16, read_only: bool) -> (Client, Frame) {
    Client::attach(
        &server.endpoint,
        SessionId(1),
        ClientCapabilities {
            size: TermSize::cells(cols, rows),
            read_only,
            ignore_size: false,
            tier_t3: true,
            is_ui_client: true,
            label: label.into(),
        },
    )
    .unwrap()
}
fn wait_for(client: &mut Client, marker: &str) -> String {
    let start = Instant::now();
    loop {
        let screen = client.snapshot().unwrap().screen;
        if screen.contains(marker) {
            return screen;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "missing {marker}: {screen}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}
fn end(session: &str, closed: bool) -> Option<ClientEnd> {
    Some(ClientEnd {
        session: session.into(),
        closed,
    })
}
fn desktop() -> (tempfile::TempDir, Server, Capture, Client, Frame) {
    let dir = tempfile::tempdir().unwrap();
    let capture = Capture::default();
    let spec = PtyCommandSpec {
        program: "/bin/sh".into(),
        args: vec![],
        env: Default::default(),
        allow: Some(vec!["PATH".into()]),
        cwd: dir.path().into(),
    };
    let server = Server::start(
        &dir.path().join("ipc"),
        vec![spec],
        Box::new(capture.clone()),
    )
    .unwrap();
    let (a, first) = attach(&server, "A", 120, 36, false);
    (dir, server, capture, a, first)
}
#[test]
fn hidden_resize_waits_for_selection() {
    let (_dir, _server, _capture, mut client, _) = desktop();
    client.execute("refresh-client").unwrap();
    assert_eq!(client.snapshot().unwrap().pty, [120, 36, 0, 0]);
    client
        .execute("new-window; resize-window -t @1 -x 91 -y 27")
        .unwrap();
    thread::sleep(Duration::from_millis(300));
    client.execute("send-keys -t %1 'stty size' Enter").unwrap();
    let start = Instant::now();
    loop {
        let text = client.execute("capture-pane -p -t %1").unwrap();
        if text.contains("36 120") {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(3), "{text}");
        thread::sleep(Duration::from_millis(10));
    }
    client
        .execute("resize-window -t @1 -x 95 -y 28; select-window -t @1")
        .unwrap();
    assert_eq!(client.snapshot().unwrap().pty, [95, 28, 0, 0]);
}
#[test]
fn desktop_remembers_each_size_class() {
    let (_dir, _server, capture, mut client, _) = desktop();
    client.execute("split-window -h").unwrap();
    let read = |client: &mut Client| {
        capture.read(client).0.windows[&WindowId(1)]
            .intention
            .clone()
    };
    let regular = read(&mut client);
    client.resize(TermSize::cells(82, 25)).unwrap();
    client.execute("select-layout even-vertical").unwrap();
    let compact = read(&mut client);
    assert_ne!(compact, regular);
    client.resize(TermSize::cells(120, 36)).unwrap();
    assert_eq!(read(&mut client), regular);
    client.resize(TermSize::cells(82, 25)).unwrap();
    assert_eq!(read(&mut client), compact);
}
#[test]
fn overlay_clamps_then_recovers_its_anchor() {
    let (_dir, _server, capture, mut client, _) = desktop();
    client.execute("toggle-floating").unwrap();
    let anchor = capture.read(&mut client).0.windows[&WindowId(1)]
        .intention
        .floating_overlay
        .unwrap()
        .anchor;
    for (cols, rows, expected) in [
        (120, 36, [60, 18, 0, 0]),
        (44, 12, [44, 12, 0, 0]),
        (120, 36, [60, 18, 0, 0]),
    ] {
        client.resize(TermSize::cells(cols, rows)).unwrap();
        client.execute("refresh-client").unwrap();
        assert_eq!(client.snapshot().unwrap().pty, expected);
        assert_eq!(
            capture.read(&mut client).0.windows[&WindowId(1)]
                .intention
                .floating_overlay
                .unwrap()
                .anchor,
            anchor
        );
    }
}
#[test]
fn actor_split_history_restores_geometry() {
    let (_dir, _server, capture, mut client, _) = desktop();
    client.execute("split-window -h").unwrap();
    let before = capture.read(&mut client).0.windows[&WindowId(1)]
        .intention
        .clone();
    client.execute("resize-pane -L 7").unwrap();
    let mut window = capture.read(&mut client).0.windows[&WindowId(1)].clone();
    let resized = window.intention.clone();
    assert_ne!(resized, before);
    assert!(window.undo_split());
    assert_eq!(window.intention, before);
    assert!(window.redo_split());
    assert_eq!(window.intention, resized);
}
#[test]
fn shared_session_and_independent_views() {
    let (_dir, server, capture, mut a, first) = desktop();
    let (mut b, second) = attach(&server, "B", 100, 30, false);
    assert_eq!(second.owner, Some(first.client));
    a.execute("rename-session demo").unwrap();
    let take = b.input(b"\x02rstty size\r").unwrap();
    assert_eq!(take.owner, Some(second.client));
    assert_eq!(take.desktop, [100, 30]);
    assert_eq!(take.pty, [100, 30, 0, 0]);
    wait_for(&mut b, "30 100");
    a.execute("refresh-client").unwrap();
    assert_eq!(b.snapshot().unwrap().pty, [120, 36, 0, 0]);
    b.execute("refresh-client").unwrap();
    let f = a.snapshot().unwrap();
    assert_eq!(
        (f.owner, f.desktop, f.pty),
        (Some(second.client), [100, 30], [100, 30, 0, 0])
    );
    b.input(b"i=0; while [ $i -lt 90 ]; do echo line-$i; i=$((i+1)); done\r")
        .unwrap();
    wait_for(&mut b, "line-89");
    a.execute("copy-mode -t demo").unwrap();
    for enter in [true, false] {
        if !enter {
            a.execute("copy-mode -euq -t demo").unwrap();
        }
        let (model, _) = capture.read(&mut a);
        assert_eq!(
            model.clients[&ClientId(first.client)].copy_mode_req,
            Some((PaneId(1), enter))
        );
        assert_eq!(model.clients[&ClientId(second.client)].copy_mode_req, None);
        assert_eq!(
            capture.read(&mut a).0.clients[&ClientId(first.client)].copy_mode_req,
            None
        );
    }
    let (_, surfaces) = capture.read(&mut a);
    let grid = &surfaces[&PaneId(1)];
    let pinned = grid.viewport(grid.history.len()).screen_copy(true);
    assert!(pinned.contains("line-0"));
    b.input(b"printf 'new%s\\n' output\r").unwrap();
    wait_for(&mut b, "newoutput");
    let (_, newer) = capture.read(&mut a);
    let live = &newer[&PaneId(1)];
    assert!(live.history.len() > grid.history.len());
    assert_eq!(pinned, live.viewport(live.history.len()).screen_copy(true));
    let flag = "display-message -p '#{vibemux_pane_floating}'";
    for client in [&mut a, &mut b] {
        assert_eq!(client.execute(flag).unwrap(), "0\n");
    }
    for (command, floating, minimized) in [
        ("toggle-floating -t %1", true, false),
        ("minimize-window -t demo", true, true),
        ("restore-window -t @1", true, false),
        ("toggle-floating", false, false),
    ] {
        a.execute(command).unwrap();
        for client in [&mut a, &mut b] {
            assert_eq!(
                client.execute(flag).unwrap(),
                if floating { "1\n" } else { "0\n" }
            );
            let (model, _) = capture.read(client);
            let w = &model.windows[&WindowId(1)];
            assert_eq!(w.intention.floating_overlay.is_some(), floating);
            assert_eq!(w.intention.is_minimized(1), minimized);
            assert_eq!(model.panes[&PaneId(1)].minimized, minimized);
            assert_eq!(w.active_pane, PaneId(1));
        }
    }
    let (mut c, _) = attach(&server, "C", 70, 20, true);
    assert!(c.input(b"\x02recho forbidden\r").unwrap().view_only_notice);
    assert!(!c.input(b"").unwrap().view_only_notice);
    c.execute("refresh-client").unwrap();
    assert_eq!(c.snapshot().unwrap().owner, Some(second.client));
    assert_eq!(capture.read(&mut c).0.clients.len(), 3);
    b.input(b"printf 'done%s\\n' ok\r").unwrap();
    assert!(!wait_for(&mut c, "doneok").contains("forbidden"));
    b.execute("detach-client -a -t B").unwrap();
    assert_eq!(capture.read(&mut b).0.clients.len(), 1);
    for client in [&mut a, &mut c] {
        assert_eq!(client.snapshot().unwrap().ended, end("demo", false));
    }
    let (d, _) = attach(&server, "D", 90, 24, false);
    assert_eq!(d.detach_frame().unwrap().ended, end("demo", false));
    let (mut e, _) = attach(&server, "E", 90, 24, false);
    Client::connect(&server.endpoint)
        .unwrap()
        .execute("kill-session -t demo")
        .unwrap();
    for client in [&mut b, &mut e] {
        assert_eq!(client.snapshot().unwrap().ended, end("demo", true));
    }
}

#[test]
fn floating_sibling_frees_tiled_pty_and_fixed_size_is_per_pane() {
    let (_dir, _server, capture, mut client, _) = desktop();
    client
        .execute("split-window -h; toggle-floating; select-pane -t %1; refresh-client")
        .unwrap();
    assert_eq!(client.snapshot().unwrap().pty, [120, 36, 0, 0]);
    let before = client.snapshot().unwrap().desktop;
    for locked in [true, false] {
        client.execute("toggle-fixed-size").unwrap();
        let model = capture.read(&mut client).0;
        assert_eq!(model.panes[&PaneId(1)].fixed_size.is_some(), locked);
        assert_eq!(client.snapshot().unwrap().desktop, before);
    }
}
