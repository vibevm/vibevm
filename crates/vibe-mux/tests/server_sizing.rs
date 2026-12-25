use std::{
    io::{self, BufRead},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use vibe_mux::{daemon::spawn::PtyCommandSpec, protocol::*, server::*};

#[test]
fn child_probe() {
    if std::env::var_os("MUX_TEST_CHILD").is_none() {
        return;
    }
    for key in ["VIBEMUX", "TMUX", "VIBEMUX_PANE", "TMUX_PANE"] {
        println!("{key}={}", std::env::var(key).unwrap());
    }
    for line in io::stdin().lock().lines() {
        println!("reply:{}", line.unwrap());
    }
}
struct Factory(Arc<AtomicBool>);
struct Host(Arc<AtomicBool>);
impl ClientHostFactory for Factory {
    fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
        Box::new(Host(self.0.clone()))
    }
}
impl ClientHost for Host {
    fn render(&mut self, _: Arc<ModelSnapshot>, _: Surfaces) -> Effects {
        Default::default()
    }
    fn event(&mut self, input: &[u8], model: Arc<ModelSnapshot>, surfaces: Surfaces) -> Effects {
        if input == b"panic\r"
            && model.panes.contains_key(&PaneId(1))
            && surfaces.contains_key(&PaneId(1))
        {
            self.0.store(true, Ordering::SeqCst);
            panic!("injected host failure");
        }
        if input == b"reserve\r" {
            return (
                vec![BusCommand::ResizeWindow {
                    window: WindowId(1),
                    size: Size { cols: 93, rows: 30 },
                }],
                Default::default(),
            );
        }
        self.render(model, surfaces)
    }
}
fn start(dir: &tempfile::TempDir, flag: Arc<AtomicBool>) -> Server {
    let spec = PtyCommandSpec {
        program: std::env::current_exe().unwrap().to_str().unwrap().into(),
        args: vec!["--exact".into(), "child_probe".into(), "--nocapture".into()],
        env: [("MUX_TEST_CHILD".into(), "1".into())].into(),
        allow: Some(vec!["SystemRoot".into(), "PATH".into()]),
        cwd: dir.path().to_owned(),
    };
    Server::start(&dir.path().join("ipc"), vec![spec], Box::new(Factory(flag))).unwrap()
}
fn attach(server: &Server, cols: u16, view: bool) -> (Client, Frame) {
    Client::attach(
        &server.endpoint,
        SessionId(1),
        ClientCapabilities {
            size: TermSize::cells(cols, 32),
            tier_t3: true,
            read_only: view,
            ignore_size: view,
            is_ui_client: true,
            label: String::new(),
        },
    )
    .unwrap()
}
fn until(c: &mut Client, check: impl Fn(&Frame) -> bool) -> Frame {
    let start = Instant::now();
    loop {
        let f = c.snapshot().unwrap();
        if check(&f) {
            return f;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "{f:?}");
        thread::sleep(Duration::from_millis(20));
    }
}
#[test]
fn detach_eof_and_environment() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(&dir, Default::default());
    let (mut a, first) = attach(&server, 200, false);
    assert!(first.pid.is_some());
    let f = until(&mut a, |f| f.screen.contains("TMUX_PANE=%1"));
    for key in ["VIBEMUX", "TMUX"] {
        let value = format!(
            "{key}={},{},1",
            server.endpoint.display(),
            std::process::id()
        );
        assert!(f.screen.replace('\n', "").contains(&value), "{f:?}");
        assert!(f.screen.contains(&format!("{key}_PANE=%1")));
    }
    a.input(b"before\r").unwrap();
    until(&mut a, |f| f.screen.contains("reply:before"));
    a.detach().unwrap();
    let (b, second) = attach(&server, 200, false);
    assert_eq!(first.pid, second.pid);
    assert!(second.screen.contains("reply:before"));
    drop(b);
    let (mut c, third) = attach(&server, 200, false);
    assert_eq!(first.pid, third.pid);
    assert!(third.screen.contains("reply:before"));
    c.input(b"after\r").unwrap();
    until(&mut c, |f| f.screen.contains("reply:after"));
}
#[test]
fn sizing_and_take() {
    let dir = tempfile::tempdir().unwrap();
    let server = start(&dir, Default::default());
    let (mut a, one) = attach(&server, 120, false);
    let (mut b, two) = attach(&server, 88, false);
    assert_eq!(two.owner, Some(one.client));
    assert_eq!(b.input(b"x").unwrap().desktop, [120, 32]);
    let (mut view, _) = attach(&server, 66, true);
    assert!(view.input(b"\x02r").unwrap().view_only_notice);
    assert_eq!(
        view.resize(TermSize::cells(210, 40)).unwrap().desktop,
        [120, 32]
    );
    thread::sleep(Duration::from_millis(2050));
    assert_eq!(b.input(b"y").unwrap().desktop, [88, 32]);
    a.input(&[2]).unwrap();
    assert_eq!(a.input(b"r").unwrap().desktop, [120, 32]);
    until(&mut a, |f| f.pty == [120, 32, 0, 0]);
    a.resize(TermSize {
        cols: 120,
        rows: 32,
        xpixel: 960,
        ypixel: 512,
    })
    .unwrap();
    until(&mut b, |f| {
        f.pty == [120, 32, 960, 512] && f.viewport == [88, 32, 0, 0]
    });
    assert_eq!(a.input(b"reserve\r").unwrap().desktop, [93, 30]);
}
#[test]
fn host_failure_preserves_pty() {
    let dir = tempfile::tempdir().unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let server = start(&dir, flag.clone());
    let (mut a, first) = attach(&server, 100, false);
    until(&mut a, |f| f.screen.contains("TMUX_PANE=%1"));
    a.input(b"panic\r").unwrap();
    assert!(flag.load(Ordering::SeqCst));
    a.resize(TermSize::cells(110, 40)).unwrap();
    a.input(b"healthy\r").unwrap();
    let f = until(&mut a, |f| {
        f.pty == [110, 40, 0, 0] && f.screen.contains("reply:healthy")
    });
    assert_eq!(f.pid, first.pid);
    assert!(f.pid.is_some());
}
