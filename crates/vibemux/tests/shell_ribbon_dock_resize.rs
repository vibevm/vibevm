use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use vibe_mux::{
    protocol::{BusCommand, ClientId, WindowId},
    wm::{self, split::SplitNode, *},
};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{RibbonMode, WindowFrame},
};
use vibemux::{
    compositor::*,
    input::*,
    shell::desktop::{dock::*, floating::*, resize_ui::*, ribbon::*},
};

const LARGE: Rect = Rect::new(0, 0, 120, 36);
const SMALL: Rect = Rect::new(0, 0, 66, 20);
const TINY: Rect = Rect::new(0, 0, 40, 11);
fn geometry(r: Rect) -> wm::Rect {
    wm::Rect::new(r.x, r.y, r.width, r.height)
}
fn text(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
fn capture(name: &str, lang: UiLang, tier: UiTier, b: Buffer) {
    let bytes = encode_frame(None, &b, tier);
    assert!(!bytes.is_empty());
    if tier == UiTier::T0 {
        let ansi = String::from_utf8_lossy(&bytes);
        assert!(!ansi.contains(";38;2;") && !ansi.contains(";48;2;"));
    } else if lang == UiLang::Ru
        && let Some(path) = std::env::var_os("VIBEMUX_EARLY_FRAMES_DIR")
    {
        let dir = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}-ru-T3.ansi")), bytes).unwrap();
    }
}
fn desktop(float: bool) -> ArrangementIntention {
    let desktop = if float {
        DesktopIntention::Floating(vec![])
    } else {
        DesktopIntention::Tiled(SplitNode::Leaf(1))
    };
    ArrangementIntention {
        desktop,
        grid_windows: vec![],
        floating_overlay: None,
        zoomed: None,
        minimized: (2..4)
            .map(|id| MinimizedEntry {
                id,
                anchor: RestoreAnchor::Tiled { path: vec![] },
            })
            .collect(),
    }
}
fn item(id: WindowId) -> DockItem<'static> {
    if id == WindowId(2) {
        DockItem {
            icon: "◆",
            title: "git",
            activity: true,
        }
    } else {
        DockItem {
            icon: "▣",
            title: "logs",
            activity: false,
        }
    }
}
#[test]
fn reservations_and_routes() {
    use DockVisibility::{Always, Off};
    use RibbonMode::*;
    let (t, l) = (UiTier::T3, UiLang::En);
    assert!(ribbon(LARGE, t, l, AutoHide, false, 'w').is_none());
    for (mode, rows) in [(AutoHide, 0), (TabsOnly, 1), (Expanded, 3)] {
        let r = ribbon(LARGE, t, l, mode, mode == AutoHide, 'w').unwrap();
        assert_eq!(r.surface.exclusive_zone.top, rows);
        assert_eq!(r.surface.rect.height, if rows == 0 { 3 } else { rows });
        assert_eq!(
            r.surface.layer,
            if rows == 0 {
                CompositorLayer::Overlay
            } else {
                CompositorLayer::Top
            }
        );
        assert!(
            r.hits
                .iter()
                .any(|(_, a)| *a == ShellAction::SearchEverywhere)
        );
    }
    let mut router = InputRouter::new(LeaderKey::CtrlB).with_tips(key_tips());
    let mut press = |key| {
        router.key(
            key,
            std::time::Instant::now(),
            ClientId(1),
            WindowId(1),
            &[],
        )
    };
    press(LeaderKey::CtrlB.key());
    let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    assert!(matches!(
        press(key('w')),
        InputRoute::Shell(ShellAction::RibbonTab('w'))
    ));
    assert!(matches!(
        press(key('n')),
        InputRoute::Shell(ShellAction::RibbonAction("new-window"))
    ));
    let mut d = desktop(false);
    for (setting, reveal, visible) in [
        (Always, false, true),
        (DockVisibility::AutoHide, false, false),
        (DockVisibility::AutoHide, true, true),
        (Off, true, false),
    ] {
        assert_eq!(
            dock(LARGE, t, l, &d, setting, reveal, item).is_some(),
            visible
        );
    }
    let view = dock(SMALL, t, l, &d, Always, false, item).unwrap();
    assert!(!text(&view.surface.cells).contains("git"));
    let map = HitMap {
        area: geometry(SMALL),
        layers: &view.hits,
        windows: &[],
    };
    let pos = view.hits[0].0;
    assert!(matches!(
        MouseRouter::default()
            .down(&map, pos.x, pos.y, &[])
            .as_slice(),
        [InputRoute::Shell(ShellAction::DockItem(WindowId(2)))]
    ));
    d.minimized.clear();
    assert!(dock(LARGE, t, l, &d, Always, true, item).is_none());
    assert!(matches!(
        fit_terminal(ClientId(7), WindowId(1)),
        BusCommand::RefreshClient {
            client: ClientId(7),
            window: WindowId(1)
        }
    ));
}

fn pane(rect: Rect, tier: UiTier, title: &str, badge: Option<UiLang>) -> Buffer {
    let mut cells = Buffer::empty(Rect::new(0, 0, rect.width, rect.height));
    let t = UiTokens::for_tier(tier);
    cells.set_style(cells.area, t.window_active);
    if let Some(lang) = badge {
        floating_frame(&mut cells, tier, lang, title, true);
    } else {
        WindowFrame {
            tier,
            active: true,
            title,
            lock_badge: None,
        }
        .render(cells.area, &mut cells);
    }
    for (i, s) in [
        "~/src  $ cargo test",
        "   Compiling app",
        "   Running tests",
        "test layout ... ok",
        "test input ... ok",
        "test result: ok",
        "~/src  $ ▏",
    ]
    .iter()
    .enumerate()
    {
        Line::styled(*s, t.ribbon)
            .render(Rect::new(3, 3 + i as u16, rect.width - 6, 1), &mut cells);
    }
    cells
}
fn scene(area: Rect, t: UiTier, panes: &[(Rect, Buffer, bool)], layers: &[LayerSurface]) -> Buffer {
    let windows: Vec<_> = panes
        .iter()
        .enumerate()
        .map(|(i, (r, cells, floating))| WindowSurface {
            placement: WindowPlacement {
                id: i as u64,
                rect: geometry(*r),
                z_order: i as i32,
                floating: *floating,
                minimized: false,
            },
            cells,
            active: i + 1 == panes.len(),
            size_owner: true,
            fixed_size: false,
        })
        .collect();
    Compositor::new(t).compose(area.width, area.height, &windows, layers)
}
fn large_frames(l: UiLang, t: UiTier) {
    let entry = |r, title, float, badge| (r, pane(r, t, title, badge), float);
    let panes = [
        entry(Rect::new(4, 4, 70, 23), "◆ build", true, None),
        entry(Rect::new(48, 10, 57, 20), "▣ tests", true, None),
    ];
    let ribbon = ribbon(LARGE, t, l, RibbonMode::AutoHide, true, 'w').unwrap();
    let b = scene(LARGE, t, &panes, &[ribbon.surface]);
    assert!(text(&b).contains(l.tr("[w]Windows", "[w]Окна")));
    capture("02-ribbon", l, t, b);
    let dock_view = |float| {
        dock(
            LARGE,
            t,
            l,
            &desktop(float),
            DockVisibility::Always,
            false,
            item,
        )
        .unwrap()
        .surface
    };
    let pill = dock_view(true);
    assert_eq!(pill.exclusive_zone.bottom, 0);
    let chips = text(&pill.cells);
    assert!(chips.starts_with('▐') && chips.ends_with('▌') && chips.contains("git •"));
    assert!(chips.contains(l.tr("Minimized", "Свёрнутые")) && !chips.contains(['+', '(', ')']));
    let under = scene(LARGE, t, &panes, &[]);
    let preview = snap_preview(
        &under,
        wm::Rect::new(0, 1, 120, 33),
        &[panes[0].0, panes[1].0],
        Direction::Right,
        t,
        l,
    );
    assert_eq!(preview.cells[(60, 13)].symbol(), under[(60, 13)].symbol());
    assert!(text(&preview.cells).contains(l.tr("Right half", "Правая половина")));
    capture(
        "14-floating-snap-dock",
        l,
        t,
        scene(LARGE, t, &panes, &[preview, pill]),
    );
    let row = dock_view(false);
    assert_eq!((row.rect.width, row.exclusive_zone.bottom), (120, 1));
    let tiles = [
        entry(Rect::new(0, 1, 60, 34), "◆ build", false, None),
        entry(Rect::new(60, 1, 60, 34), "▣ logs", false, None),
        entry(Rect::new(68, 7, 48, 18), "◆ tests", true, Some(l)),
    ];
    let b = scene(
        LARGE,
        t,
        &tiles,
        &[row, drag_handle(Rect::new(59, 1, 1, 34), t)],
    );
    assert!(text(&b).contains(l.tr("floating", "плавает")));
    capture("16-tiled-float-dock", l, t, b);
    let owner = owner_banner(
        LARGE,
        t,
        l,
        l.tr("laptop", "ноутбук"),
        Size {
            cols: 100,
            rows: 30,
        },
    );
    assert!(text(&owner.cells).contains("100×30 · Ctrl+B r"));
    capture(
        "21-resize-second-client",
        l,
        t,
        scene(
            LARGE,
            t,
            &[entry(Rect::new(10, 3, 100, 30), "◆ build", false, None)],
            &[owner],
        ),
    );
}
fn small_frames(l: UiLang, t: UiTier) {
    let r = ribbon(SMALL, t, l, RibbonMode::Expanded, false, 'w').unwrap();
    assert_eq!(r.surface.exclusive_zone.top, 1);
    assert!(text(&r.surface.cells).contains("[n]"));
    let stack = ProjectedTile::Stack {
        rect: geometry(SMALL),
        tabs: vec![1, 2, 3],
        active: 1,
    };
    let bar = stack_strip(&stack, t, l, |id| {
        ["build", "git", "logs"][id.0 as usize - 1]
    })
    .unwrap();
    assert!(text(&bar.cells).contains(l.tr("Stack", "Стопка")));
    let summary = ProjectionSummary {
        size_class: SizeClass::Compact,
        stacked_count: 2,
        clamped_floating: true,
        tiny_hidden_count: 0,
    };
    let hud = resize_hud(
        SMALL,
        t,
        l,
        Size {
            cols: 212,
            rows: 58,
        },
        &summary,
    );
    assert_eq!(hud.layer, CompositorLayer::Overlay);
    assert!(text(&hud.cells).contains(l.tr("2 windows stacked", "2 окна в стопке")));
    assert!(text(&hud.cells).contains("212×58 → 66×20"));
    let b = scene(
        SMALL,
        t,
        &[(SMALL, pane(SMALL, t, "◆ build", None), false)],
        &[bar, hud],
    );
    capture("20-resize-compact-stack", l, t, b);
    let tiny = tiny_strip(TINY, t, l, 2);
    assert!(
        text(&tiny.cells).contains(l.tr("40×11 · 2 more · Ctrl+B ↓", "40×11 · ещё 2 · Ctrl+B ↓"))
    );
    let rect = Rect { height: 10, ..TINY };
    capture(
        "22-resize-tiny",
        l,
        t,
        scene(
            TINY,
            t,
            &[(rect, pane(rect, t, "◆ build", None), false)],
            &[tiny],
        ),
    );
}
#[test]
fn localized_frames() {
    for l in [UiLang::Ru, UiLang::En] {
        for t in [UiTier::T3, UiTier::T0] {
            large_frames(l, t);
            small_frames(l, t);
        }
    }
}
