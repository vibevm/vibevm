//! Capture complete repaints, never deltas. Pane input is repository source replayed through VT.
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::{env, fs, path::PathBuf};
use vibe_mux::{
    model::{MuxState, Pane, Window, WindowLink},
    protocol::{
        ClientCapabilities, ClientId, ModelSnapshot, PaneId, SessionId, TermSize, WindowId,
    },
    term::Terminal,
    wm::{
        self, ArrangementIntention, DesktopIntention, FloatingEntry, ProjectedTile, Size,
        WindowPlacement, project,
        split::{Preset, SplitNode},
    },
};
use vibe_tui_kit::{UiLang, UiTier, widgets::RibbonMode};
use vibemux::{
    compositor::{WindowSurface, blit_grid, encode_frame},
    input::{
        Direction, InputRoute, KeyCode::*, KeyEvent, KeyModifiers as Mods, LeaderKey, ShellAction,
    },
    services::{
        launcher::{Entry, Target},
        sessions::{Exit, Sessions},
        settings::VibemuxSettings,
    },
    shell::{
        desktop::{chrome::Chrome, dock::*, floating::*, resize_ui::*, ribbon::ribbon, slim_bar},
        host::{Display, ShellHost},
        nav::{desktops, launcher::Launcher, search::*, switcher::Switcher, windows::*},
        workflows::{
            grid_editor::Editor, grids_gallery::Gallery, sessions::*, settings::*,
            slot_picker::SlotPicker,
        },
    },
};

const SID: SessionId = SessionId(1);
const FULL: Size = Size {
    cols: 120,
    rows: 36,
};
#[rustfmt::skip]
fn capture(d: Display, name: &str, b: &Buffer) {
    assert_eq!(b.area, Rect::new(0, 0, d.width, d.height), "{name}");
    assert_eq!(b.content.len(), usize::from(d.width) * usize::from(d.height));
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    assert!(!text.trim().is_empty(), "{name}");
    if name == "06-search" {
        let (_, windows) = text.split_once(d.lang.tr("WINDOWS", "ОКНА")).unwrap();
        assert!(windows.contains("git diff") && windows.contains("git log"));
        assert!(!text.contains(d.lang.tr("WINDOW TEXT", "ТЕКСТ В ОКНАХ")));
    }
    let ansi = String::from_utf8(encode_frame(None, b, d.tier)).unwrap();
    assert!(!ansi.is_empty());
    if d.lang == UiLang::En {
        assert!(
            !ansi.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
            "{name}: Cyrillic in English capture"
        );
    }
    if d.tier == UiTier::T0 {
        assert!(!ansi.contains("38;2;") && !ansi.contains("48;2;"), "{name}");
    }
    let hidden: &[&str] = match &name[..2] {
        "15" => &["В новое окно терминала", "Move to new terminal window"],
        "11" => &["Можно восстановить", "Restorable"],
        _ => &[],
    };
    for term in hidden.iter().copied().chain([concat!("or", "ca"), concat!("oc", "kl")]) {
        assert!(!text.to_lowercase().contains(&term.to_lowercase()), "{name}: {term}");
    }
    let dir = env::var_os("VIBEMUX_CAPTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("vibemux-captures"));
    fs::create_dir_all(&dir).unwrap();
    let lang = d.lang.tr("en", "ru");
    let suffix = if d.width == 80 { "-80x24" } else { "" };
    fs::write(dir.join(format!("{name}-{lang}-{:?}{suffix}.ansi", d.tier)), ansi).unwrap();
}

#[rustfmt::skip]
fn fixture(d: Display, scene: u8) -> MuxState {
    let mut m = MuxState::default();
    m.create_session(SID, "app".into(), true);
    for n in 1..=if scene==21 {2}else{1} {
        assert!(m.attach(ClientId(n),SID,ClientCapabilities{
            size:TermSize{cols:d.width,rows:d.height,xpixel:0,ypixel:0},tier_t3:d.tier==UiTier::T3,
            read_only:false,ignore_size:false,is_ui_client:true,label:format!("tty{n}"),
        }));
    }
    let s = m.sessions.get_mut(&SID).unwrap();
    s.active_window = Some(WindowId(1));
    let float = |id, x, y, width, height| FloatingEntry {
        id,
        anchor: wm::floating::FloatingAnchor::nearest(
            wm::Rect::new(x, y, width, height),
            wm::Rect::new(0, 1, 120, 35),
        ),
    };
    let tree = SplitNode::preset(Preset::Main, &[1, 2, 3, 4]).unwrap();
    let mut layout = ArrangementIntention::new(if scene == 14 {
        DesktopIntention::Floating(vec![
            float(2, 3, 3, 58, 20),
            float(3, 24, 17, 50, 12),
            float(1, 72, 8, 46, 15),
            float(4, 4, 4, 40, 12),
        ])
    } else {
        DesktopIntention::Tiled(tree)
    });
    if scene == 16 {
        layout.floating_overlay = Some(float(5, 25, 8, 44, 12));
    }
    if scene != 20 {
        layout.minimize(4);
    }
    for (n, title) in [
        (1, "host.rs"),
        (2, "chrome.rs"),
        (3, "dock.rs"),
        (4, "ribbon.rs"),
        (5, "lib.rs"),
        (6, "git diff"),
        (7, "git log"),
    ] {
        let id = WindowId(if n < 6 { 1 } else { n });
        let mut pane = Pane::new(id);
        pane.title = title.into();
        pane.cwd="~/src/app".into();
        pane.minimized = n == 4 && scene != 20;
        pane.activity = n == 4;
        if n != 5 || scene == 16 {
            m.panes.insert(PaneId(n), pane);
        }
        if n == 1 || n >= 6 {
            s.links.push(WindowLink { index: s.links.len() as u32, window: id });
            let intention = if n == 1 {
                layout.clone()
            } else {
                ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(n)))
            };
            m.windows.insert(
                id,
                Window::new(
                    if n == 1 { d.lang.tr("Code", "Код") } else { title }.into(),
                    intention,
                    PaneId(n),
                    &s.options,
                ),
            );
        }
    }
    m
}

fn fill(id: u64, b: &mut Buffer, margin: u16) {
    let area = b.area;
    let source = match id {
        1 => include_str!("../src/shell/host.rs"),
        2 => include_str!("../src/shell/desktop/chrome.rs"),
        3 => include_str!("../src/shell/desktop/dock.rs"),
        4 => include_str!("../src/shell/desktop/ribbon.rs"),
        _ => include_str!("../src/lib.rs"),
    };
    let mut t = Terminal::new(area.width as usize, area.height as usize, 0);
    for line in source
        .lines()
        .take(usize::from(area.height.saturating_sub(3)))
    {
        t.feed(line.as_bytes());
        t.feed(b"\r\n");
    }
    blit_grid(t.grid(), margin, id == 1, b);
}
fn terminal(id: u64, area: Rect, margin: u16) -> Buffer {
    let mut b = Buffer::empty(area);
    fill(id, &mut b, margin);
    b
}

#[rustfmt::skip]
fn desktop(
    d: Display,
    scene: u8,
    m: &ModelSnapshot,
    mut shell: vibemux::shell::host::ShellFrame,
) -> (Buffer, Vec<Rect>) {
    let Display { width: cols, height: rows, lang, tier } = d;
    let area = Rect::new(0, 0, cols, rows);
    let layout = &m.windows[&WindowId(1)].intention;
    let title = |id: WindowId| m.panes[&PaneId(id.0)].title.as_str();
    if matches!(scene, 14 | 16) {
        let view = dock(area, tier, lang, layout, DockVisibility::Always, false, |id| DockItem {
            icon: "□",
            title: title(id),
            activity: true,
        })
        .unwrap();
        shell.zones.bottom = view.surface.exclusive_zone.bottom;
        shell.layers.push(view.surface);
    }
    let p = project(layout, Size { cols, rows }, shell.zones, 1, Size { cols: 22, rows: 10 });
    let mut panes = vec![];
    let mut slots = vec![];
    for tile in &p.tiles {
        let rect = tile.rect();
        slots.push(Rect::new(rect.x, rect.y, rect.width, rect.height));
        let ProjectedTile::Window { id, floating, .. } = *tile else { continue };
        let a = Rect::new(0, 0, rect.width, rect.height);
        let mut cells = Buffer::empty(a);
        let active = id == 1;
        let title = title(WindowId(id));
        if floating {
            floating_frame(&mut cells, tier, lang, title, active);
        } else {
            Chrome { active, icon: "□", title, path: "~/src/app", floating, fixed: false }
                .render(tier, lang, a, &mut cells);
        }
        fill(id, &mut cells, 1);
        panes.push((
            WindowPlacement { id, rect, z_order: i32::from(floating), floating, minimized: false },
            cells,
        ));
    }
    let surfaces: Vec<_> = panes
        .iter()
        .map(|(placement, cells)| WindowSurface {
            placement: *placement,
            cells,
            active: placement.id == 1,
            size_owner: true,
            fixed_size: false,
        })
        .collect();
    let mut b = shell.compose(d, &surfaces);
    match scene {
        14 => b.merge(&snap_preview(&b, p.work_area, &slots, Direction::Right, tier, lang).cells),
        16 => b.merge(&drag_handle(&b, Rect::new(slots[1].x, 2, 1, 10), tier).cells),
        20 => {
            assert_eq!(p.summary.stacked_count, 2);
            for tile in &p.tiles {
                if let ProjectedTile::Stack { active, .. } = tile {
                    paint_stack(&mut b, tile, tier, lang, title, &terminal(*active, area, 0));
                }
            }
            b.merge(&resize_hud(area, tier, lang, FULL, &p.summary).cells);
        }
        22 => {
            b = tiny_desktop(
                area,
                tier,
                lang,
                title(WindowId(1)),
                p.summary.tiny_hidden_count,
                &terminal(1, area, 0),
            )
        }
        _ => {}
    }
    (b, slots)
}

#[rustfmt::skip]
fn render(d: Display, scene: u8) -> (Buffer, Vec<Rect>, std::sync::Arc<ModelSnapshot>) {
    let m = fixture(d, scene).snapshot();
    let mut host = ShellHost::default();
    let ctx = slim_bar::Context { session: SID, client: ClientId(1), time: "12:45" };
    let menu = (scene == 15).then_some(InputRoute::Shell(ShellAction::GreenMenu(WindowId(1))));
    let shell = host.desktop(&m, d, ctx, menu);
    assert_eq!(host.restart_count(), 0);
    let (b, slots) = desktop(d, scene, &m, shell);
    (b, slots, m)
}

#[rustfmt::skip]
fn navigation(d: Display, b: &Buffer, m: &ModelSnapshot) {
    let Display { width, height, lang, tier } = d;
    let v = desktops::View { width, height, lang, tier };
    let cards: Vec<_> = m
        .windows
        .iter()
        .map(|(&id, w)| WindowCard { id, title: &w.name, minimized: false, snapshot: b })
        .collect();
    let work=desktops::work_snapshot(b);
    let panes:Vec<_>=m.panes.iter().filter(|(_,p)|!p.minimized)
        .map(|(id,p)|(id,p,terminal(id.0,work.area,0))).collect();
    let groups:Vec<Vec<_>>=cards.iter().map(|c|panes.iter().filter(|(_,p,_)|p.window==c.id)
        .map(|(id,p,snapshot)|WindowCard{id:WindowId(id.0),title:&p.title,minimized:false,snapshot}).collect()).collect();
    let desks: Vec<_> = cards.iter().zip(&groups).map(|(c,windows)| desktops::Desktop {
            title: c.title,
            snapshot: if c.id==WindowId(1){&work}else{windows[0].snapshot},
            windows,
        }).collect();
    let sessions = [desktops::Session { id: SID, name: &m.sessions[&SID].name, desktops: &desks }];
    capture(d, "03-all-desktops", &desktops::AllDesktops::default().render(v, &sessions).cells);
    capture(d, "04-all-windows", &AllWindows::default().render(v, &cards).cells);
    let mut switch = b.clone();
    switch.merge(&Switcher::new(&cards, false).render(v, b).cells);
    capture(d, "05-switcher", &switch);
}

#[rustfmt::skip]
fn search(d: Display, b: &Buffer, m: &ModelSnapshot) {
    let mut s = Search::default();
    let mut entries:Vec<_> = [("gitui","GitUI",true),("git","git",false),("gitk","gitk",false)].into_iter().map(|(key,name,tui)| Entry {
        key: key.into(),name:name.into(),terminal:key!="gitk",favorite:tui,
        last_started:(key=="git").then(||"2026-12-01T12:40:00Z".into()),
        target:if tui {Target::InstalledTui}else{Target::Installed},
    }).collect();
    let dir=tempfile::tempdir().unwrap();
    for tool in ["tig","vim","less","htop","sort","grep","find"] {
        fs::write(dir.path().join(format!("{tool}.exe")),[]).unwrap();
    }
    let cache=vibe_app::SystemCatalogCache::default();
    cache.refresh_in_background(vibe_app::SystemScanEnv{
        path_dirs:vec![dir.path().to_owned()],pathext:vec!["exe".into()],..Default::default()
    }).join().unwrap();
    let catalog=cache.snapshot_immediate();
    assert_eq!(catalog.entries.iter().filter(|e|e.terminal).count(),4);
    entries.extend(catalog.entries.iter().map(|e|Entry{
        key:e.key.clone(),name:e.name.clone(),terminal:e.terminal,favorite:false,last_started:None,target:Target::System(e.clone()),
    }));
    s.launcher = Launcher::from_snapshot(entries.into());
    s.launcher.path_commands=Some(catalog.entries.iter().filter(|e|!e.terminal).count().to_string());
    s.launcher.recent_labels.insert("git".into(),d.lang.tr("desktop 1 · 5 min ago","стол 1 · 5 мин назад").into());
    let items:Vec<_>=m.windows.iter().map(|(&id,w)|{
        let pane=&m.panes[&w.active_pane];
        let mut term=Terminal::new(72,12,0);
        term.feed(format!("$ {}\r\n",pane.title).as_bytes());
        if id==WindowId(6){term.feed(b"diff --git a/host.rs b/host.rs\r\n--- a/host.rs\r\n+++ b/host.rs\r\n@@ -1 +1 @@\r\n-use super::*;\r\n+use super::desktop;\r\n");}
        Item::window(id,&pane.title,&pane.cwd.to_string_lossy(),Some(term.grid()))
    }).collect();
    for (name, scope, q) in [
        ("06-search", Scope::All, "git"),
        ("17-launcher-home", Scope::Launch, ""),
        ("18-launcher-search", Scope::Launch, "git"),
    ] {
        s.set(scope, q, &items, d.lang);
        capture(d, name, &s.compose(b.clone(), d.tier, d.lang));
    }
    s.tab();
    capture(d, "19-launcher-actions", &s.compose(b.clone(), d.tier, d.lang));
}

fn grids(d: Display, mut b: Buffer, title: &str) {
    let config = format!(
        r#"[vibemux.grids.code]
name='{title}'
cols=12
rows=6
slots=[{{col=0,row=0,col_span=7,row_span=4}},{{col=7,row=0,col_span=5,row_span=3}},{{col=7,row=3,col_span=5,row_span=2}}]"#
    );
    let mut gallery =
        Gallery::load_in(&VibemuxSettings::load(&config, "", "", "").unwrap(), d.lang);
    gallery.render(&mut b, d.tier, 1, title);
    capture(d, "07a-grid-gallery", &b);
    let layout = gallery.grids.remove(0);
    let mut draw = Editor::new_in(layout.clone(), d.lang).unwrap();
    draw.down(b.area, 4, 24, false);
    draw.drag(b.area, 22, 32);
    draw.render(&mut b, d.tier);
    capture(d, "07b-grid-editor-draw", &b);
    let mut keys = Editor::new_in(layout, d.lang).unwrap();
    for (n, key, mods) in [
        (8, Right, Mods::NONE),
        (5, Down, Mods::NONE),
        (3, Right, Mods::SHIFT),
    ] {
        for _ in 0..n {
            keys.key(KeyEvent::new(key, mods));
        }
    }
    keys.render(&mut b, d.tier);
    capture(d, "07c-grid-editor-keys", &b);
}

#[rustfmt::skip]
fn workflows(d: Display, b: &Buffer, m: &ModelSnapshot, slots: &[Rect]) {
    let Display { lang, tier, .. } = d;
    let a = b.area;
    let settings = Settings::new(
        Preview {
            ribbon: RibbonMode::AutoHide,
            dock: DockMode::Always,
            leader: LeaderKey::CtrlB,
            reduce_motion: false,
            theme: Appearance::Dark,
            mouse: true,
            slim: true,
            broadcast: false,
            tier,
        },
        Default::default(),
    );
    let mut page = b.clone();
    settings.page(lang, "", &[], a, &mut page);
    capture(d, "09-settings-page", &page);
    page = b.clone();
    settings.ribbon(lang, a, &mut page);
    capture(d, "10-ribbon-settings", &page);
    let name = &m.sessions[&SID].name;
    let desks: Vec<_> =
        m.windows.values().map(|w| Desktop { name: &w.name, size: FULL, windows: slots }).collect();
    let rows = [Running {
        id: SID,
        name,
        path: "~/src/app",
        desktops: &desks,
        clients: &[SELF_CLIENT],
        detached_since: "",
        activity: "",
    }];
    let mut picker=SessionPicker::default();
    picker.prefill(rows[0].path,Some(name),lang);
    picker.render(&rows, lang, tier, a, &mut page);
    capture(d, "11-sessions", &page);
    let mut h = Sessions::default();
    h.detach(SID, FULL);
    h.exited(SID,Exit{pane:PaneId(8),code:Some(101)});
    page = b.clone();
    ReturnCard {
        history: &h.attach(SID, FULL).unwrap(),
        size: FULL,
        session: name,
        away: "",
        events: &[(&m.panes[&PaneId(1)].title,Event::Output(lang.tr("output: 12 lines","вывод: 12 строк"))),("cargo test",Event::Exit(0))],
        lang,
        tier,
    }
    .render(a, &mut page);
    capture(d, "12-welcome-back", &page);
    page = Buffer::empty(a);
    Detached { lang, name, desktops: desks.len(), windows: m.panes.len(), ssh_host: None }
        .render(tier, a, &mut page);
    capture(d, "13-detached", &page);
}

#[test]
#[rustfmt::skip]
fn frame_captures() {
    for lang in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            let display = |width, height| Display { width, height, tier, lang };
            let d = display(120, 36);
            let (b, slots, m) = render(d, 1);
            capture(d, "01-desktop", &b);
            let mut overlay = b.clone();
            ribbon(b.area, tier, lang, RibbonMode::AutoHide, true, 'D')
                .unwrap()
                .paint(&mut overlay, tier);
            capture(d, "02-ribbon", &overlay);
            navigation(d, &b, &m);
            let small = display(80, 24);
            navigation(small, &render(small, 1).0, &m);
            search(d, &b, &m);
            grids(d, b.clone(), &m.windows[&WindowId(1)].name);
            overlay = b.clone();
            SlotPicker { slots: &slots, russian: lang == UiLang::Ru }.overlay(&mut overlay, tier);
            capture(d, "08-grid-slots", &overlay);
            workflows(d, &b, &m, &slots);
            for (scene, name, size) in [
                (14, "14-floating-snap-dock", d),
                (15, "15-green-button-menu", d),
                (16, "16-tiled-float-dock", d),
                (20, "20-resize-compact-stack", display(66, 20)),
                (22, "22-resize-tiny", display(40, 11)),
            ] {
                capture(size, name, &render(size, scene).0);
            }
            let laptop = render(display(100, 30), 21).0;
            let mut second = Buffer::empty(b.area);
            second_client(
                &mut second,
                tier,
                lang,
                lang.tr("laptop", "ноутбук"),
                lang.tr("laptop", "ноутбука"),
                Size { cols: 100, rows: 30 },
                &laptop,
            );
            capture(d, "21-resize-second-client", &second);
        }
    }
}
