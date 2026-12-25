//! Deterministic two-session world. Program output takes the same VT path as a PTY.
#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_mux::{
    model::{MuxState, Pane, Window, WindowLink},
    protocol::{ClientCapabilities, ClientId, PaneId, SessionId, TermSize, WindowId},
    term::Terminal,
    wm::{
        self, ArrangementIntention, DesktopIntention, FloatingEntry,
        split::{Preset, SplitNode},
    },
};
use vibe_tui_kit::{UiTier, theme::palette::*};
use vibemux::{
    compositor::blit_grid,
    shell::{host::Display, nav::windows::Info},
};

pub const SID: SessionId = SessionId(1);
pub const INFRA: SessionId = SessionId(2);
pub const APP: &str = "~/src/app";
pub const OPS: &str = "~/ops/infra";

pub fn icon(id: u64) -> &'static str {
    match id {
        1 | 6 => "◆",
        2 | 8 => "▸",
        3 | 7 | 9 | 13 | 14 => "≡",
        4 | 10 => "✎",
        _ => "$",
    }
}

#[rustfmt::skip]
pub fn details(d: Display, id: WindowId) -> Info<'static> {
    let l = d.lang;
    let desktop = match id.0 {
        6..=8 => (2, l.tr("Tests", "Тесты")),
        9 | 13 | 14 => (3, l.tr("Logs", "Логи")),
        10 => (4, l.tr("Notes", "Заметки")),
        11 | 12 => (1, l.tr("Monitor", "Монитор")),
        _ => (1, l.tr("Code", "Код")),
    };
    let mark = match id.0 {
        2 => Some(("× 1", RED)),
        9 => Some(("!", AMBER)),
        4 | 8 | 10 => Some(("●", GREEN)),
        _ => None,
    };
    Info {
        icon: icon(id.0), desktop: Some(desktop), mark, desktop_mark: mark,
        path: if id.0 >= 11 { OPS } else { APP },
        layout: None,
        status: match id.0 {
            2 => l.tr("1 test failed", "1 тест упал"),
            4 => l.tr("minimized", "свёрнуто"),
            8 => l.tr("running 0:41", "идёт 0:41"),
            9 => l.tr("bell", "звонок"),
            _ => l.tr("running", "идёт"),
        },
    }
}

#[rustfmt::skip]
pub fn fixture(d: Display, scene: u8) -> MuxState {
    let mut m = MuxState::default();
    m.create_session(SID, "app".into(), true);
    m.create_session(INFRA, "infra".into(), true);
    for n in 1..=2 {
        assert!(m.attach(ClientId(n), SID, ClientCapabilities {
            size: TermSize { cols:d.width, rows:d.height, xpixel:0, ypixel:0 },
            tier_t3:d.tier==UiTier::T3, read_only:false, ignore_size:false,
            is_ui_client:true, label:format!("tty{n}"),
        }));
    }
    let float = |id, x, y, width, height| FloatingEntry {
        id, anchor: wm::floating::FloatingAnchor::nearest(
            wm::Rect::new(x, y, width, height), wm::Rect::new(0, 1, 120, 35)),
    };
    let l = d.lang;
    for (sid, number, name, ids) in [
        (SID, 1, l.tr("Code", "Код"), if scene == 14 { &[1,2,3,4,15,5][..] } else { &[1,2,3,4][..] }),
        (SID, 2, l.tr("Tests", "Тесты"), &[8,6,7]),
        (SID, 3, l.tr("Logs", "Логи"), &[9]),
        (SID, 4, l.tr("Notes", "Заметки"), &[10]),
        (INFRA, 5, l.tr("Monitor", "Монитор"), &[11,12]),
        (INFRA, 6, l.tr("Logs", "Логи"), &[13,14]),
    ] {
        let id = WindowId(number);
        let s = m.sessions.get_mut(&sid).unwrap();
        s.active_window.get_or_insert(id);
        s.links.push(WindowLink { index: s.links.len() as u32, window: id });
        let mut layout = ArrangementIntention::new(if number == 1 && scene == 14 {
            DesktopIntention::Floating(vec![float(1,3,3,58,20), float(3,24,17,50,12),
                float(2,72,8,46,15), float(4,4,4,40,12), float(15,6,6,40,12), float(5,8,8,40,12)])
        } else {
            use wm::split::Axis::*;
            let tree = match ids {
                [single] => SplitNode::Leaf(*single),
                [_,_] => SplitNode::preset(Preset::Pair(if number==6 {Vertical} else {Horizontal}),ids).unwrap(),
                [a,b,c] => SplitNode::Split {axis:Horizontal,ratio:0.6,first:Box::new(SplitNode::Leaf(*a)),
                    second:Box::new(SplitNode::preset(Preset::Pair(Vertical),&[*b,*c]).unwrap())},
                _ => SplitNode::preset(Preset::Main,ids).unwrap(),
            };
            DesktopIntention::Tiled(tree)
        });
        let overlay = number == 1 && scene == 16;
        if overlay { layout.floating_overlay = Some(float(5,25,8,54,14)); }
        if number == 1 && scene != 20 {
            for &pane in &ids[3..] { layout.minimize(pane); }
        }
        let active = match (number,scene) { (1,14|25) => 2, (1,16) => 5, _ => ids[0] };
        m.windows.insert(id, Window::new(name.into(), layout, PaneId(active), &s.options));
        for n in ids.iter().copied().chain(overlay.then_some(5)) {
            let mut p = Pane::new(id);
            p.title = match n {
                1 => "nvim src/main.rs", 2 | 8 => "cargo test", 3 | 9 => "tail -f app.log",
                4 if scene == 14 => "npm run dev", 15 => "psql prod",
                4 | 10 => "notes.md", 5 | 11 => "htop", 6 => "git diff", 7 => "git log",
                12 => "zsh", 13 => "journalctl", _ => "nginx",
            }.into();
            p.cwd = if sid == SID { APP } else { OPS }.into();
            p.minimized = number == 1 && scene != 20 && ids[3..].contains(&n);
            p.activity = matches!(n,4|8|10);
            p.bell = n == 9;
            p.exit_code = (n == 2).then_some(101);
            m.panes.insert(PaneId(n), p);
        }
    }
    m
}

// Compact SGR tokens keep the transcript readable; reset after every line.
const CODE: &str = r#"@puse @wstd::net::@tTcpListener@w;

@ppub fn @bmain@w() -> @tResult@w<()> {
    @plet @wcfg = @tConfig@w::load(@g"app.toml"@w)?;
    @plet @wlistener = @tTcpListener@w::bind(cfg.addr)?;
    @d// accept loop, one task per client
    @pfor @wstream @pin @wlistener.incoming() {
        @bspawn@w(handle(stream?));
    }
    @tOk@w(())
}

@pfn @bhandle@w(mut stream: @tTcpStream@w) -> @tResult@w<()> {
    @plet @wrequest = @tRequest@w::read(&mut stream)?;
    @plet @wresponse = @broute@w(request);
    response.write(&mut stream)?;
    @tOk@w(())
}

@pfn @broute@w(req: @tRequest@w) -> @tResponse@w {
    @pmatch @wreq.path() {
        @g"/health" @w=> @tResponse@w::ok(@g"ready"@w),
        @g"/users" @w=> @busers@w(req),
        _ => @tResponse@w::not_found(),
    }
}"#;
const TESTS: &str = "@d$ @wcargo test
   @gCompiling @wapp v0.4.0
    @gFinished @wtest profile in 6.12s
running 124 tests
test api::login ... @gok
test api::logout ... @gok
test db::pool ... @gok
test db::retry ... @rFAILED
test router::match ... @gok

@rfailures: db::retry
test result: @rFAILED@w. 123 passed; 1 failed";
const LOGS: &str = "@d14:32:01 @bGET  @w/health      @g200
@d14:32:02 @bGET  @w/users       @g200
@d14:32:04 @aPOST @w/login       @r500
@d14:32:05 @aPOST @w/login       @g200
@d14:32:07 @bGET  @w/orders?p=2  @g200
@d14:32:09 @bGET  @w/orders/31   @a404
@d14:32:11 @aPUT  @w/orders/77   @g204
@d14:32:15 @bGET  @w/health      @g200";
const HTOP: &str = "@bCPU @w[@g||||||||||||@a||||@r||@d          @w 63%]
@bMem @w[@g|||||||@b||||@a|||||@d            @w 4.2G]
@bSwp @w[@r||@d                          @w 128M]

@tTasks: @w92, 181 threads; @g2 running
@tLoad average: @w0.84 0.63 0.51

@h  PID USER    CPU%  MEM% Command
 4121 dev    @g31.0   @w5.1 @tcargo test
 3990 dev     @g6.2   @w2.4 @tnvim main.rs
 3902 dev     @g1.7   @w1.8 @tapp";
const DIFF: &str = "@ddiff --git a/src/main.rs b/src/main.rs
@r--- a/src/main.rs
@g+++ b/src/main.rs
@t@@ -12,3 +12,4 @@ fn handle() {
@r-    stream.flush();
@g+    response.write(&mut stream)?;
@g+    stream.flush()?;
@w }";
const HISTORY: &str = "@a92ba171 @g(HEAD -> main) @wRetry failed requests
@a3a22c45 @g(origin/main) @wExpose health endpoint
@ae09a541 @wLog request time
@ab3d8812 @wAdd connection pool";
const NOTES: &str = "@b# Release notes

@t## Before launch
@g- [x] @wAdd health check
@g- [x] @wUpdate routes
@a- [ ] @wFix retry timeout

@p## Follow up
@t• @wReview deployment logs
@t• @wPin database version";

pub fn program(id: u64, w: u16, h: u16) -> Terminal {
    let mut t = Terminal::new(w.into(), h.into(), 0);
    t.feed(b"\x1b[?7l\x1b[?25l");
    let text = match id {
        1 => CODE,
        2 | 8 => TESTS,
        3 | 9 | 14 => LOGS,
        4 | 10 => NOTES,
        5 | 11 => HTOP,
        6 => DIFF,
        7 => HISTORY,
        12 => "@gdev@w@box @b~/ops/infra @w$ uptime\n@t14:32:01 @wup 3 days, 2 users",
        _ => "@d14:32:00 @gStarted @wnginx.service\n@d14:32:02 @bapp @wlistening on :8080",
    };
    for y in 0..h {
        let line = text.lines().nth(y.into()).unwrap_or_default();
        let mut row = match id {
            1 if y + 1 == h => format!("@h NORMAL @s src/main.rs  [+]  rust  {}:1 ", y),
            1 if usize::from(y) >= CODE.lines().count() => "@d~".into(),
            1 => format!("@d{:3}  @w{line}", y + 1),
            8 if y >= 7 => "".into(),
            _ => line.to_string(),
        };
        for (tag, sgr) in [
            ("@p", "38;2;232;142;189"),
            ("@t", "38;2;101;202;192"),
            ("@b", "38;2;119;169;255"),
            ("@a", "38;2;245;187;99"),
            ("@r", "38;2;255;111;128"),
            ("@g", "38;2;126;211;145"),
            ("@d", "38;2;131;146;172"),
            ("@w", "0"),
            ("@s", "0;38;2;229;231;243;48;2;36;35;50"),
            ("@h", "1;38;2;20;25;40;48;2;126;211;145"),
        ] {
            row = row.replace(tag, &format!("\x1b[{sgr}m"));
        }
        t.feed(format!("\x1b[{};1H{row}\x1b[0m", y + 1).as_bytes());
    }
    t
}

pub fn fill(id: u64, b: &mut Buffer, margin: u16) {
    let a = b.area;
    let (w, h) = (
        a.width.saturating_sub(2 * margin),
        a.height.saturating_sub(2 * margin),
    );
    if w > 0 && h > 0 {
        blit_grid(program(id, w, h).grid(), margin, false, b);
    }
}
pub fn terminal(id: u64, area: Rect, margin: u16) -> Buffer {
    let mut b = Buffer::empty(area);
    fill(id, &mut b, margin);
    b
}
