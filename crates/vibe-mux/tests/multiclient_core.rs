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
#[test]
fn shared_session_and_independent_views() {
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
    let (mut a, first) = attach(&server, "A", 120, 36, false);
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
