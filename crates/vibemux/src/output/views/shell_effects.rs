#![deny(unsafe_code)]
use super::*;
use crate::input::{KeyCode as K, KeyEvent};
use ratatui_core::{buffer::Buffer, layout::Rect as Area};
use settings::Setting::*;
fn fresh(p: &std::path::Path) -> Views {
    let mut v = Views::default();
    v.load_path(DISPLAY, Some(p.into()));
    assert!(!v.config.error);
    v
}
fn option(v: &mut Views, key: &str, value: &str) {
    let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
    v.page = "options";
    for key in format!("/{key}")
        .chars()
        .map(K::Char)
        .chain([K::Enter])
        .chain(std::iter::repeat_n(K::Backspace, 32))
        .chain(value.chars().map(K::Char))
        .chain([K::Enter, K::Esc])
    {
        v.option_page(DISPLAY, Some(key), &mut b, &mut Pending::default());
    }
}
fn edit(v: &mut Views, field: settings::Setting, keys: &[K]) -> String {
    v.page = "settings";
    v.settings.as_mut().unwrap().selected = field;
    let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
    for k in keys {
        v.settings_page(DISPLAY, Some(KeyEvent::from(*k)), &mut b);
        assert!(!v.config.error);
    }
    v.close();
    b.content.iter().map(|c| c.symbol()).collect()
}
// effect-witness: vibemux.theme
// effect-witness: vibemux.mouse
// effect-witness: vibemux.slim
// effect-witness: vibemux.broadcast
// effect-witness: vibemux.dock_visibility
// effect-witness: vibemux.leader
#[test]
fn appearance_and_input_survive_restart_and_reset() {
    for field in [Theme, Mouse, Slim, Broadcast, Dock, Leader] {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("settings.toml");
        let mut v = fresh(&p);
        let original = v.draft();
        edit(&mut v, field, &[K::Enter]);
        let changed = v.draft();
        assert_ne!(original, changed);
        let observe = |v: Views| {
            let mut live = Live::new(matches!(field, Mouse | Dock));
            let mut b = Buffer::empty(Area::new(0, 0, 1, 1));
            v.appearance(&mut b, DISPLAY);
            live.router = InputRouter::new(v.draft().leader);
            live.views = v;
            live.tick(b"");
            let cmd = match field {
                Mouse => live.tick(b"\x1b[<0;16;35M").script,
                Broadcast => live.tick(b"x").script,
                Leader => {
                    live.tick(b"\x1b[24~");
                    Some(format!("{:?}", live.router.table()))
                }
                _ => None,
            };
            (
                b,
                cmd,
                if matches!(field, Slim | Dock) {
                    live.rows.join("\n")
                } else {
                    String::new()
                },
            )
        };
        let mut reloaded = fresh(&p);
        assert_eq!(reloaded.draft(), changed);
        assert!(
            observe(fresh(&p)) != observe(fresh(&tmp.path().join("empty"))),
            "{field:?}"
        );
        edit(
            &mut reloaded,
            field,
            &[
                crate::output::terminal::decode(b"\x1b[3~").code,
                K::Tab,
                K::Enter,
            ],
        );
        assert_eq!(fresh(&p).draft(), original, "{field:?}");
    }
}
// effect-witness: pane-border-status
#[test]
fn border_and_exit_101() {
    use vibe_mux::model::options::PaneBorderStatus::*;
    let mut live = Live::new(false);
    live.state.panes.get_mut(&PaneId(1)).unwrap().exit_code = Some(101);
    for mode in [Off, Top, Bottom] {
        live.state
            .sessions
            .get_mut(&SessionId(1))
            .unwrap()
            .options
            .set_pane_border_status(mode);
        live.tick(b"");
        let rows = &live.rows;
        let row = rows.iter().position(|r| r.contains("%1"));
        assert!(rows.join("\n").contains("× 101"), "{}", rows.join("\n"));
        assert!(
            rows.join("\n")
                .contains("Код выхода 101 · R — перезапустить · Enter — закрыть")
        );
        match mode {
            Off => assert_eq!(row, None),
            Top => assert!(row.unwrap() < 10),
            Bottom => assert!(row.unwrap() > 25),
        }
    }
}
#[test]
fn tiny_strip_has_own_row_and_pane_title() {
    let mut live = Live::new(false);
    live.state
        .sessions
        .get_mut(&SessionId(1))
        .unwrap()
        .options
        .set_pane_border_status(vibe_mux::model::options::PaneBorderStatus::Bottom);
    let d = Display {
        width: 55,
        height: 14,
        ..DISPLAY
    };
    let c = Compositor::new(d.tier);
    let frame = dispatch(
        &mut live.host,
        &live.state.snapshot(),
        d,
        CLIENT,
        &live.surfaces,
        &mut live.router,
        &mut live.views,
        &c,
        b"",
        None,
        &mut Pending::default(),
    );
    assert_eq!(frame.zones.bottom, 1);
    let scene = c.compose(d.width, d.height, &[], &frame.layers);
    let row = |y| (0..55).map(|x| scene[(x, y)].symbol()).collect::<String>();
    assert!(row(13).contains("shell"), "{}", row(13));
    assert!(row(12).contains("%1"), "{}", row(12));
}
#[test]
fn option_page_reads_and_emits_commands() {
    let mut live = Live::new(false);
    live.views.page = "settings";
    live.views.settings.as_mut().unwrap().selected = All;
    assert_eq!(live.tick(b"\r").script.as_deref(), Some("show-options -H"));
    live.views.config.options.load("mouse on\n");
    live.tick(b"\r");
    assert!(live.rows[1].contains("on"));
    for b in [127, 127, b'o', b'f', b'f'] {
        live.tick(&[b]);
    }
    assert_eq!(
        live.tick(b"\r").script.as_deref(),
        Some("set-option -g mouse 'off'")
    );
}
// effect-witness: vibemux.direct_keys
// effect-witness: vibemux.tmux_shim
#[test]
fn optional_shortcut_and_child_path() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("settings.toml");
    let mut v = fresh(&p);
    let chord = b"\x1b[1;10D";
    assert!(v.direct(chord).is_none());
    let mut out = Pending {
        script: Some("split-window -h".into()),
        ..Default::default()
    };
    v.child_path(&mut out);
    assert!(out.script.unwrap().contains("vibemux-shim"));
    option(&mut v, "direct_keys", "true");
    option(&mut v, "tmux_shim", "false");
    let mut v = fresh(&p);
    assert_eq!(v.direct(chord).as_deref(), Some("previous-window"));
    out.script = Some("split-window -h".into());
    v.child_path(&mut out);
    assert_eq!(out.script.unwrap(), "split-window -h");
}
// effect-witness: vibemux.restore.allow_list
#[test]
fn restore_only_explicit_local_target() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("settings.toml");
    let mut v = fresh(&p);
    option(&mut v, "tmux_shim", "false");
    assert_eq!(fresh(&p).restore_session(Some("nvim")), "new-session");
    option(&mut v, "restore.allow_list", r#"["nvim"]"#);
    assert_eq!(fresh(&p).restore_session(Some("nvim")), "new-session nvim");
    assert_eq!(fresh(&p).restore_session(Some("other")), "new-session");
    v.page = "settings";
    v.settings.as_mut().unwrap().selected = Restore;
    let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
    v.settings_page(DISPLAY, Some(KeyEvent::from(K::Enter)), &mut b);
    for k in [K::Enter, K::Char('v'), K::Char('i'), K::Enter] {
        v.option_page(DISPLAY, Some(k), &mut b, &mut Pending::default());
    }
    assert_eq!(fresh(&p).fresh_session(), "new-session vi");
}
// effect-witness: vibemux.reduced_motion
#[test]
fn reduce_motion_skips_hud_slide() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("settings.toml");
    let observe = |mut v: Views| {
        let c = Compositor::new(DISPLAY.tier);
        let (state, _) = fixture(false, false);
        let proj = wm::project(
            &state.windows[&WindowId(1)].intention,
            wm::Size {
                cols: 120,
                rows: 36,
            },
            Default::default(),
            1,
            wm::DEFAULT_MIN_TILE,
        );
        let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
        for width in [100, 120] {
            v.pointer.decorate(
                Display { width, ..DISPLAY },
                &proj,
                &mut b,
                &c,
                v.draft().reduce_motion,
            );
        }
        b.content
            .chunks(120)
            .position(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .contains("100×36")
            })
            .unwrap()
    };
    let before = observe(fresh(&p));
    edit(&mut fresh(&p), Motion, &[K::Enter]);
    assert!(observe(fresh(&p)) > before);
}
#[test]
fn localized_leader_receipt_and_dock_reset() {
    let tmp = tempfile::tempdir().unwrap();
    let mut v = fresh(&tmp.path().join("settings.toml"));
    let text = edit(&mut v, Leader, &[K::Enter]);
    assert!(text.contains("Нажмите F12 для проверки"));
    let text = edit(&mut v, Leader, &[K::F(12)]);
    for msg in [
        "Терминал доставляет его (проверено нажатием)",
        "Конфликтов в каталоге нет",
        "Проверка не включает запасной вход.",
    ] {
        assert!(text.contains(msg), "{msg}");
    }
    let text = edit(&mut v, Dock, &[K::Delete]);
    assert!(text.contains("Dock") && !text.contains("Док"));
}

#[test]
fn stack_uses_window_when_title_is_empty() {
    let mut live = Live::new(false);
    live.state.panes.get_mut(&PaneId(1)).unwrap().title.clear();
    let m = live.state.snapshot();
    let w = &m.windows[&WindowId(1)];
    let mut p = wm::project(
        &w.intention,
        wm::Size {
            cols: 120,
            rows: 36,
        },
        Default::default(),
        1,
        wm::Size { cols: 80, rows: 10 },
    );
    p.tiles = vec![ProjectedTile::Stack {
        rect: p.work_area,
        tabs: vec![1, 2],
        active: 1,
    }];
    let scene = live.views.live_panes(
        DISPLAY,
        &m,
        w,
        &live.surfaces,
        &p,
        &Compositor::new(DISPLAY.tier),
        &[],
        None,
        live.views
            .local
            .viewport(PaneId(1), &m.sessions[&SessionId(1)].options),
    );
    let text: String = scene.content.iter().map(|c| c.symbol()).collect();
    assert!(text.contains("Код") && text.contains("Dock · tests"));
}
#[test]
fn light_and_dark_settings_chrome() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let frame = |theme: &str| {
        option(&mut fresh(&path), "vibemux.theme", theme);
        let mut v = fresh(&path);
        v.page = "settings";
        let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
        v.settings_page(DISPLAY, None, &mut b);
        v.appearance(&mut b, DISPLAY);
        b
    };
    let dark = frame("dark");
    let light = frame("light");
    for cell in &light.content {
        if let ratatui_core::style::Color::Rgb(r, g, b) = cell.bg {
            assert!(
                u16::from(r) + 2 * u16::from(g) + u16::from(b) >= 512
                    || cell.bg == vibe_tui_kit::theme::light_palette::ACC,
                "{cell:?}"
            );
        }
    }
    assert!(
        light
            .content
            .iter()
            .any(|c| c.fg == ratatui_core::style::Color::Rgb(20, 20, 19))
    );
    assert!(
        light
            .content
            .iter()
            .any(|c| c.bg == ratatui_core::style::Color::Rgb(240, 238, 230))
    );
    for xy in [(0, 0), (0, 1), (90, 3)] {
        assert_ne!(dark[xy].bg, light[xy].bg);
        use vibe_tui_kit::theme::light_palette::*;
        assert!(
            matches!(light[xy].bg, BG | PANEL | CARD | SEL),
            "{:?}",
            light[xy]
        );
    }
}
#[test]
fn filter_metadata_and_reset_persist() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let mut live = Live::new(false);
    live.views = fresh(&path);
    option(&mut live.views, "direct_keys", "true");
    live.views.page = "options";
    live.views.config.options.load("-s\tvibemux.conf:8\tmouse on\n-w\tdefault\twindow-size latest\n-p\tdefault\tremain-on-exit off");
    live.tick(b"");
    let text = live.rows.join("\n");
    assert!(
        text.contains("-s mouse") && text.contains("vibemux.conf:8") && text.contains("/ фильтр"),
        "{text}"
    );
    for (query, expected) in [
        ("window-size", "-w window-size"),
        ("remain-on-exit", "-p remain-on-exit"),
        ("direct", "settings.toml"),
    ] {
        for byte in format!("/{query}").bytes() {
            live.tick(&[byte]);
        }
        assert!(live.rows.join("\n").contains(expected), "{:?}", live.rows);
        if query != "direct" {
            live.tick(b"\x1b");
        }
    }
    live.tick(b"\x1b[3~");
    assert!(!fresh(&path).config.extra.direct_keys);
}

#[test]
fn restore_editor_rejects_missing_program() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let mut v = fresh(&path);
    let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
    for key in "/vibemux.restore.program"
        .chars()
        .map(K::Char)
        .chain([K::Enter])
        .chain("vmx-missing-executable-92217".chars().map(K::Char))
        .chain([K::Enter])
    {
        v.option_page(DISPLAY, Some(key), &mut b, &mut Pending::default());
    }
    v.option_page(DISPLAY, None, &mut b, &mut Pending::default());
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    assert!(text.contains("executable on PATH"), "{text}");
    assert!(!path.exists());
}

#[test]
fn theme_editor_enum() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    for (before, value) in [
        ("system", "light"),
        ("light", "neon"),
        ("light", "dark"),
        ("dark", "system"),
    ] {
        let mut v = fresh(&path);
        let mut b = Buffer::empty(Area::new(0, 0, 120, 36));
        for k in "/vibemux.theme"
            .chars()
            .map(K::Char)
            .chain([K::Enter])
            .chain(std::iter::repeat_n(K::Backspace, before.len()))
            .chain(value.chars().map(K::Char))
            .chain([K::Enter])
        {
            v.option_page(DISPLAY, Some(k), &mut b, &mut Pending::default());
        }
        v.option_page(DISPLAY, None, &mut b, &mut Pending::default());
        if value == "neon" {
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("system, dark or light"), "{text}");
        }
        assert_eq!(
            fresh(&path).config.extra.theme,
            if value == "neon" { before } else { value }
        );
    }
}
#[test]
fn settings_mouse_dispatch() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    for (enabled, cmd) in [
        (false, "set-option -g mouse off"),
        (true, "set-option -g mouse on"),
    ] {
        let mut v = fresh(&path);
        edit(&mut v, Mouse, &[K::Enter]);
        let mut out = Pending::default();
        v.child_path(&mut out);
        assert_eq!(out.script.as_deref(), Some(cmd));
        assert_eq!(fresh(&path).draft().mouse, enabled);
    }
}

#[test]
fn annotated_session_scope_saves_global_command() {
    let mut live = Live::new(false);
    live.views.page = "options";
    live.views
        .config
        .options
        .load("-g\tvibemux.conf:7\trepeat-time 800");
    for k in b"/repeat-time" {
        live.tick(&[*k]);
    }
    let text = live.rows.join("\n");
    assert!(
        text.contains("-g repeat-time") && text.contains("vibemux.conf:7"),
        "{text}"
    );
    for k in b"\r\x7f\x7f\x7f650" {
        live.tick(&[*k]);
    }
    assert_eq!(
        live.tick(b"\r").script.as_deref(),
        Some("set-option -g repeat-time '650'")
    );
}
