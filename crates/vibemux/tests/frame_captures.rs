//! Full repaints from the deterministic demo sessions.
#![deny(unsafe_code)]
mod vmx_v1_world;
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::{env, fs, path::PathBuf};
use vibe_mux::{
    protocol::{ClientId, ModelSnapshot, PaneId, WindowId},
    wm::{DesktopIntention, ProjectedTile, Size, WindowPlacement, project, split::SplitNode},
};
use vibe_tui_kit::{UiLang, UiTier, widgets::RibbonMode};
use vibemux::{
    compositor::{Compositor, WindowSurface, encode_frame},
    input::{Direction, KeyCode::*, KeyEvent, KeyModifiers as Mods, LeaderKey},
    services::{
        launcher::{Entry, Target},
        sessions::{Exit, Sessions},
        settings::VibemuxSettings,
    },
    shell::{
        desktop::{
            chrome::Chrome, dock::*, floating::*, green_menu, resize_ui::*, ribbon::ribbon,
            slim_bar, tile_resize,
        },
        host::{Display, ShellHost},
        nav::{desktops, launcher::Launcher, search::*, switcher::Switcher, windows::*},
        workflows::{
            grid_editor::Editor, grids_gallery::Gallery, sessions::*, settings::*,
            slot_picker::SlotPicker,
        },
    },
};
use vmx_v1_world::*;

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
    // ansi-shot reads lines, not cursor motion. Full repaints start each row at column 1.
    let mut ansi = ansi.replace("\x1b[?2026h", "").replace("\x1b[?2026l", "");
    for row in 1..=d.height {
        ansi = ansi.replace(&format!("\x1b[{row};1H"), if row==1 { "" } else { "\n" });
    }
    assert_eq!(ansi.lines().count(),usize::from(d.height));
    let dir = env::var_os("VIBEMUX_CAPTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("vibemux-captures"));
    fs::create_dir_all(&dir).unwrap();
    let lang = d.lang.tr("en", "ru");
    let suffix = if d.width == 80 { "-80x24" } else { "" };
    fs::write(dir.join(format!("{name}-{lang}-{:?}{suffix}.ansi", d.tier)), ansi).unwrap();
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
            icon: icon(id.0),
            title: title(id),
            activity: true,
        })
        .unwrap();
        // Keep the snap preview above the floating dock in the demo.
        shell.zones.bottom = view.surface.rect.height;
        shell.layers.push(view.surface);
    }
    let focus = m.windows[&WindowId(1)].active_pane.0;
    let projection = |layout| project(layout, Size { cols, rows }, shell.zones, focus, Size { cols: 22, rows: 10 });
    let initial = projection(layout);
    let mut resized = layout.clone();
    if scene == 25 {
        for _ in 0..2 {
            let (axis,old,new) = tile_resize::tiled_resize(&resized.desktop,initial.work_area,PaneId(focus),Right).unwrap();
            assert_eq!(axis, 'x');
            let DesktopIntention::Tiled(SplitNode::Split { ratio, .. }) = &mut resized.desktop else { unreachable!() };
            *ratio -= (new-old) as f32 / f32::from(cols);
        }
    }
    let p = projection(&resized);
    let mut panes = vec![];
    let mut slots = vec![];
    let base = if scene == 25 { &initial } else { &p };
    for tile in &base.tiles {
        let rect = tile.rect();
        slots.push(Rect::new(rect.x, rect.y, rect.width, rect.height));
        let ProjectedTile::Window { id, floating, .. } = *tile else { continue };
        let a = Rect::new(0, 0, rect.width, rect.height);
        let mut cells = Buffer::empty(a);
        let active = id == focus;
        let title = title(WindowId(id));
        if floating {
            floating_frame(&mut cells, tier, lang, title, active);
        } else {
            Chrome { active, icon: icon(id), title, path: if active && scene==25 {""} else {APP}, floating, fixed: false }
                .render_with_badge(tier, lang, a, &mut cells, details(d, WindowId(id)).mark);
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
            active: placement.id == focus,
            size_owner: true,
            fixed_size: false,
        })
        .collect();
    let mut b = shell.compose(d, &surfaces);
    match scene {
        25 => tile_resize::draw(&mut b,d,m,PaneId(focus),&p,Some(&initial)),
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
    let mut shell = host.desktop(&m,d,ctx,[]);
    if scene == 15 {
        let selected=(0..32).find(|&n|green_menu::action(n)==Some(green_menu::Action::OwnDesktop)).unwrap();
        shell.layers.extend(green_menu::layers(d,selected,green_menu::Target {
            title:&m.panes[&PaneId(1)].title,desktop:&m.windows[&WindowId(1)].name,number:1,..Default::default()
        }));
    }
    assert_eq!(host.restart_count(), 0);
    let (b, slots) = desktop(d, scene, &m, shell);
    (b, slots, m)
}

#[rustfmt::skip]
fn navigation(d: Display, b: &Buffer, m: &ModelSnapshot) {
    let Display { width, height, lang, tier } = d;
    let v = desktops::View { width, height, lang, tier };
    let buffers:Vec<_> = m.panes.iter().map(|(id,p)| (id,p,terminal(id.0,b.area,0))).collect();
    let cards:Vec<_> = buffers.iter().map(|(id,p,snapshot)| WindowCard {
        id:WindowId(id.0), title:&p.title, minimized:p.minimized, snapshot,
    }).collect();
    let info = |id| details(d,id);
    let groups:Vec<Vec<_>> = m.windows.keys().map(|id| cards.iter().copied()
        .filter(|c| m.panes[&PaneId(c.id.0)].window == *id && !c.minimized).collect()).collect();
    let work = desktops::work_snapshot(b);
    let thumbs:Vec<_> = m.windows.values().map(|w| terminal(w.active_pane.0,Rect::new(0,0,45,10),0)).collect();
    let desks:Vec<_> = m.windows.iter().zip(&groups).map(|((&id,w),windows)| desktops::Desktop {
        title:&w.name, windows,
        snapshot:if id == WindowId(1) { &work } else {
            &thumbs[id.0 as usize - 1]
        },
    }).collect();
    let sessions = [
        desktops::Session { id:SID, name:"app", desktops:&desks[..4] },
        desktops::Session { id:INFRA, name:"infra", desktops:&desks[4..] },
    ];
    let status = |id:WindowId| {
        let mut i = info(id);
        if id.0 == 2 { i.path=""; i.status = lang.tr("exit 101 · Restart · Dismiss", "код 101 · Перезапустить · Убрать"); }
        if id.0 == 1 { i.status = lang.tr("running 0:41", "идёт 0:41"); }
        i
    };
    capture(d,"03-all-desktops",&desktops::AllDesktops::default().render_with(v,&sessions,&status).cells);
    capture(d,"04-all-windows",&AllWindows::default().render_with(v,&cards[..4],&info).cells);
    let mru = [1,2,3,12,4].map(|n| *cards.iter().find(|c| c.id.0 == n).unwrap());
    let layer = Switcher::new(&mru,false).render_with(v,b,&info);
    let switch = Compositor::new(tier).compose(width,height,&[],&[backdrop(b.clone(),tier,0.0),layer]);
    capture(d,"05-switcher",&switch);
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
    let items:Vec<_> = m.panes.iter().filter(|(_,p)| p.window.0 <= 4).map(|(id,p)| {
        Item::window(WindowId(id.0), &p.title, APP, Some(program(id.0,72,12).grid()))
    }).collect();
    for key in ["nvim","lazygit","k9s","mc","psql","python3","bat","rg","fzf","yazi"] {
        entries.push(Entry { key:key.into(),name:key.into(),terminal:true,
            favorite:matches!(key,"nvim"|"lazygit"|"k9s"|"mc"|"psql"|"python3"),
            last_started:matches!(key,"lazygit"|"k9s").then(||"2026-12-01T12:35:00Z".into()),
            target:Target::InstalledTui });
    }
    let path_count = catalog.entries.iter().filter(|e| !e.terminal).count().to_string();
    let mut fresh: Vec<_> = entries
        .iter()
        .filter(|e| e.key == "gitui" || matches!(e.target, Target::System(_)))
        .cloned()
        .collect();
    for entry in &mut fresh { entry.favorite=false; entry.last_started=None; }
    s.launcher = Launcher::from_snapshot(fresh.into());
    s.launcher.path_commands = Some(path_count.clone());
    s.set(Scope::Launch,"",&items,d.lang);
    capture(d,"24-launcher-first-run",&s.compose(b.clone(),d.tier,d.lang));
    s.launcher = Launcher::from_snapshot(entries.into());
    s.launcher.details.insert("gitui".into(),vibemux::shell::nav::launcher::Details {
        version:Some("0.26.3".into()), tui:true,
        description:d.lang.tr("Terminal interface for Git","Терминальный интерфейс для Git").into(),
    });
    s.launcher.path_commands = Some(path_count);
    s.launcher.recent_labels.insert("git".into(),d.lang.tr("desktop 1 · 5 min ago","стол 1 · 5 мин назад").into());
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

#[rustfmt::skip]
fn grids(d:Display, mut b:Buffer, title:&str) -> Vec<Rect> {
    let l=d.lang;
    let labels=[l.tr("Editor","Редактор"),l.tr("Tests","Тесты"),l.tr("Logs","Логи"),l.tr("Notes","Заметки"),"nginx"];
    let commands=["nvim","cargo test","tail -f app.log","nvim notes.md","journalctl"];
    let mut config=String::new();
    for (n,(name,rects)) in [
        (l.tr("Code and tests","Код и тесты"), &[(0,0,7,4),(7,0,5,3),(7,3,5,2),(4,2,4,3)][..]),
        (l.tr("Three columns","Три колонки"), &[(0,0,4,6),(4,0,4,6),(8,0,4,6)]),
        (l.tr("Focus and strip","Фокус и лента"), &[(2,0,8,5),(2,5,8,1)]),
        (l.tr("Server + 4 logs","Сервер + 4 лога"), &[(0,0,6,6),(6,0,3,3),(9,0,3,3),(6,3,3,3),(9,3,3,3)]),
        (l.tr("Review","Ревью"), &[(0,0,6,6),(6,0,6,6)]),
    ].into_iter().enumerate() {
        config+=&format!("[vibemux.grids.grid{n}]\nname='{name}'\ncols=12\nrows=6\nslots=[\n");
        for (i,(x,y,w,h)) in rects.iter().enumerate() {
            config+=&format!("{{name='{}',col={x},row={y},col_span={w},row_span={h},cwd='{APP}',start_cmd='{}'}},\n",labels[i],commands[i]);
        }
        config+="]\n";
    }
    let mut gallery =
        Gallery::load_in(&VibemuxSettings::load(&config, "", "", "").unwrap(), d.lang);
    gallery.render(&mut b, d.tier, 2, title);
    capture(d, "07a-grid-gallery", &b);
    assert_eq!(gallery.grids.len(),8);
    let layout = gallery.grids.remove(0);
    let editor=Editor::new_in(layout.clone(),l).unwrap();
    editor.render(&mut b,d.tier);
    capture(d,"07-grid-editor",&b);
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
    let grid = vibe_mux::wm::ArrangementIntention::grid(editor.layout().spec.clone(), &[1,2,3,4]).unwrap();
    project(&grid,FULL,vibe_mux::wm::ExclusiveZones{top:1,..Default::default()},1,Size{cols:1,rows:1})
        .tiles.iter().map(|t| { let r=t.rect(); Rect::new(r.x,r.y,r.width,r.height) }).collect()

}

#[rustfmt::skip]
fn workflows(d: Display, b: &Buffer, m: &ModelSnapshot, _slots: &[Rect]) {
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
    let layouts:Vec<Vec<_>>=m.windows.values().map(|w| project(&w.intention,FULL,Default::default(),w.active_pane.0,Size{cols:22,rows:10}).tiles.iter().map(|t|{
        let r=t.rect(); Rect::new(r.x,r.y,r.width,r.height)
    }).collect()).collect();
    let desks:Vec<_>=m.windows.values().zip(&layouts).map(|(w,windows)| Desktop{name:&w.name,size:FULL,windows}).collect();
    let rows = [Running {id:SID,name,path:APP,desktops:&desks[..4],clients:&[],
        detached_since:lang.tr(" · detached 2 h 14 min ago"," · отключились 2 ч 14 мин назад"),
        activity:lang.tr("since then: output in 3 windows · 1 bell · 1 failed","с тех пор: вывод в 3 окнах · 1 звонок · 1 упал")},
        Running{id:INFRA,name:"infra",path:OPS,desktops:&desks[4..],clients:&["212×58 · ssh"],detached_since:"",
            activity:lang.tr("active now · terraform plan running 4:12", "активен сейчас · terraform plan идёт 4:12")}];
    let mut picker=SessionPicker::default();
    picker.host_status=lang.tr("host · up 3 days","хост · работает 3 дня").into();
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
        away: lang.tr("away 2 h 14 min · connection lost at 12:18","вас не было 2 ч 14 мин · связь прервалась в 12:18"),
        events: &[(&m.panes[&PaneId(1)].title,Event::Output(lang.tr("output: 12 lines","вывод: 12 строк"))),("cargo test",Event::Exit(0)),("tail -f app.log",Event::Bell("HTTP 500")),("git diff",Event::Finished("0"))],
        lang,
        tier,
    }
    .render(a, &mut page);
    capture(d, "12-welcome-back", &page);
    page = Buffer::empty(a);
    Detached { lang, name, desktops: 4, windows: m.panes.values().filter(|p| p.window.0<=4).count(), ssh_host: Some("box") }
        .render(tier, a, &mut page);
    page.set_string(0,3,"dev@box:~/src/app $ ▌",ratatui_core::style::Style::default());
    capture(d, "13-detached", &page);
}

#[test]
#[rustfmt::skip]
fn frame_captures() {
    for lang in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            let display = |width, height| Display { width, height, tier, lang };
            let d = display(120, 36);
            let (b, _, m) = render(d, 1);
            capture(d, "01-desktop", &b);
            let mut overlay = b.clone();
            ribbon(b.area, tier, lang, RibbonMode::AutoHide, true, 'D')
                .unwrap()
                .paint(&mut overlay, tier);
            capture(d, "02-ribbon", &overlay);
            navigation(d, &b, &m);
            let small = display(80, 24);
            let (compact, _, model) = render(small,1);
            capture(small, "01-desktop", &compact);
            navigation(small, &compact, &model);
            search(small, &compact, &model);
            search(d, &b, &m);
            let slots=grids(d, b.clone(), &m.windows[&WindowId(2)].name);
            assert_eq!(slots.len(),4);
            overlay = b.clone();
            SlotPicker { slots: &slots, russian: lang == UiLang::Ru }.overlay(&mut overlay, tier);
            capture(d, "08-grid-slots", &overlay);
            workflows(d, &b, &m, &slots);
            for (scene, name, size) in [
                (25, "25-tile-resize-keyboard", d),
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

#[test]
fn resize_preview_preserves_the_rendered_title() {
    let d = Display {
        width: 120,
        height: 36,
        tier: UiTier::T3,
        lang: UiLang::Ru,
    };
    let (b, _, _) = render(d, 25);
    let header: String = (0..d.width).map(|x| b[(x, 1)].symbol()).collect();
    assert!(header.contains("cargo test  размер "), "{header}");
}
