#![deny(unsafe_code)]
use super::{VibemuxSettings, Views, search, sessions};
use crate::services::launcher::{Edit, Entry, Target};
use crate::{
    compositor::{Compositor, encode_frame},
    input::{InputRouter, LeaderKey},
    output::in_server_host::{Pending, dispatch},
    services::launcher::LauncherService,
    shell::{
        desktop::ribbon,
        host::{Display, ShellHost},
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use vibe_app::SystemScanEnv;
use vibe_mux::{
    model::{MuxState, Pane, Window, WindowLink},
    protocol::{ClientCapabilities, ClientId, PaneId, SessionId, TermSize, WindowId},
    server::Surfaces,
    term::Terminal,
    wm::{
        ArrangementIntention, DesktopIntention,
        split::{Axis, Preset, SplitNode},
    },
};
use vibe_tui_kit::{UiLang, UiTier, widgets::RibbonMode};

const CLIENT: ClientId = ClientId(1);
const DISPLAY: Display = Display {
    width: 120,
    height: 36,
    tier: UiTier::T3,
    lang: UiLang::Ru,
};

fn fixture() -> (MuxState, Surfaces) {
    let mut m = MuxState::default();
    let sid = SessionId(1);
    let wid = WindowId(1);
    m.create_session(sid, "demo".into(), true);
    assert!(m.attach(
        CLIENT,
        sid,
        ClientCapabilities {
            size: TermSize {
                cols: 120,
                rows: 36,
                xpixel: 0,
                ypixel: 0
            },
            tier_t3: true,
            read_only: false,
            ignore_size: false,
            is_ui_client: true,
            label: "tty1".into(),
        }
    ));
    let s = m.sessions.get_mut(&sid).unwrap();
    s.active_window = Some(wid);
    s.links.push(WindowLink {
        index: 0,
        window: wid,
    });
    let layout = ArrangementIntention::new(DesktopIntention::Tiled(
        SplitNode::preset(Preset::Pair(Axis::Horizontal), &[1, 2]).unwrap(),
    ));
    let mut surfaces = Surfaces::new();
    for (id, title, command) in [
        (1, "shell", "$ pwd\r\n~/src/demo\r\n$ "),
        (2, "Dock · tests", "$ cargo test\r\n   Compiling demo"),
    ] {
        let mut pane = Pane::new(wid);
        pane.title = title.into();

        m.panes.insert(PaneId(id), pane);
        let mut term = Terminal::new(44, 13, 0);
        term.feed(command.as_bytes());
        surfaces.insert(PaneId(id), Arc::new(term.grid().clone()));
    }
    m.windows.insert(
        wid,
        Window::new("Код".into(), layout, PaneId(1), &s.options),
    );
    for (id, name) in [(3, "Сборка"), (4, "Документация")] {
        let wid = WindowId(id);
        s.links.push(WindowLink {
            index: s.links.len() as u32,
            window: wid,
        });
        m.panes.insert(PaneId(id), Pane::new(wid));
        m.windows.insert(
            wid,
            Window::new(
                name.into(),
                ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(id))),
                PaneId(id),
                &s.options,
            ),
        );
    }
    (m, surfaces)
}

#[test]
fn live_scopes_and_frames() {
    let (state, surfaces) = fixture();
    let model = state.snapshot();
    let d = DISPLAY;
    let mut views = Views::default();
    views.load_config(d);
    views.preferences = Some(VibemuxSettings::load("", "", "", "").unwrap());
    views.set_test_leader(LeaderKey::CtrlB);
    let mut items = Vec::new();
    views.search_items(&mut items, &model, SessionId(1), d.lang);
    use search::{Intent, Scope};
    for (scope, needle) in [
        (Scope::Desktops, "Сборка"),
        (Scope::Sessions, "demo"),
        (Scope::Grids, ""),
        (Scope::Settings, "Ctrl+B Space"),
        (Scope::Commands, "Ctrl+B G"),
    ] {
        views.search.set(scope, needle, &items, d.lang);
        let intent = views.search.activate().unwrap();
        match scope {
            Scope::Desktops => assert_eq!(intent, Intent::Desktop(WindowId(3))),
            Scope::Sessions => assert_eq!(intent, Intent::Session(SessionId(1))),
            Scope::Grids => assert!(matches!(intent,Intent::Grid(ref g) if g.starts_with("vmx1"))),
            _ => assert!(matches!(intent, Intent::Command(_))),
        }
    }
    let apps = tempfile::tempdir().unwrap();
    fs::write(apps.path().join("w3m.exe"), []).unwrap();
    let mut service = LauncherService::new(
        Default::default(),
        SystemScanEnv {
            path_dirs: vec![apps.path().into()],
            pathext: vec!["exe".into()],
            ..Default::default()
        },
        || {
            ["W3M", "Helix", "Btop", "Lazygit"]
                .into_iter()
                .map(|name| Entry {
                    key: name.into(),
                    name: name.into(),
                    terminal: true,
                    favorite: false,
                    last_started: None,
                    target: Target::InstalledTui,
                })
                .collect()
        },
    );
    service.open_launch_gallery();
    let start = Instant::now();
    while !service.poll_refresh() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
    }
    assert_eq!(service.all().len(), 4);
    service.record_launch("Btop");
    service.record_launch("W3M");
    service.edit("Helix".into(), Edit::Favorite(true)).unwrap();
    let Some(dir) = std::env::var_os("VIBEMUX_C4_FRAMES_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let c = Compositor::new(d.tier);
    let f = dispatch(
        &mut ShellHost::default(),
        &model,
        d,
        CLIENT,
        &surfaces,
        &mut InputRouter::default(),
        &mut views,
        &c,
        b"",
        None,
        &mut Pending::default(),
    );
    let save = |name: &str, layer, expected: &str| {
        let mut layers = f.layers.clone();
        layers.push(layer);
        let b = c.compose(d.width, d.height, &[], &layers);
        let text: String = b.content.iter().map(|cell| cell.symbol()).collect();
        assert!(
            text.contains(expected) && !text.contains("Пока пусто"),
            "{text}"
        );
        fs::write(
            dir.join(format!("{name}-ru-T3.ansi")),
            encode_frame(None, &b, d.tier),
        )
        .unwrap();
    };
    let area = ratatui_core::layout::Rect::new(0, 0, d.width, d.height);
    views.search.launcher.sync(&service);
    for (scope, name, expect) in [
        (Scope::Launch, "01-launch-recents-fav", "добавить"),
        (Scope::Desktops, "07-search-desktops", "Сборка"),
    ] {
        views.search.set(scope, "", &items, d.lang);
        save(
            name,
            views.search.surface(d.width, d.height, d.tier, d.lang),
            expect,
        );
    }
    save(
        "06-ribbon-tooltip",
        ribbon::ribbon_with_tooltip(
            area,
            d.tier,
            d.lang,
            RibbonMode::AutoHide,
            true,
            'D',
            LeaderKey::CtrlB,
            Some("new-desktop"),
        )
        .unwrap()
        .surface,
        "Новый стол · Ctrl+B c",
    );
    save(
        "08-connection-lost",
        sessions::connection_lost(area, d.tier, d.lang, "14:02"),
        "Связь потеряна в 14:02 · переподключение…",
    );
}

impl Views {
    pub(crate) fn set_test_leader(&mut self, leader: LeaderKey) {
        self.settings.as_mut().unwrap().draft.leader = leader;
    }
}
