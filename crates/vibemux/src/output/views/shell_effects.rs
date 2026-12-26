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
    assert_eq!(live.tick(b"\r").script.as_deref(), Some("show-options"));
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
    assert_eq!(out.script.as_deref(), Some("split-window -h"));
    for k in ["direct_keys", "tmux_shim"] {
        v.save_extra(k, "true").unwrap();
    }
    let mut v = fresh(&p);
    assert_eq!(v.direct(chord).as_deref(), Some("previous-window"));
    v.child_path(&mut out);
    assert!(out.script.unwrap().contains("vibemux-shim"));
}

// effect-witness: vibemux.restore.allow_list
#[test]
fn restore_only_explicit_local_target() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("settings.toml");
    fs::write(&p, "vibemux.restore.program='nvim'").unwrap();
    let mut v = fresh(&p);
    assert_eq!(v.fresh_session(), "new-session");
    v.save_extra("restore.allow_list", r#"["nvim"]"#).unwrap();
    assert_eq!(fresh(&p).fresh_session(), "new-session nvim");
    fs::write(
        &p,
        "[vibemux.restore]\nprogram='nvim; ls'\nallow_list=['nvim; ls']",
    )
    .unwrap();
    assert_eq!(fresh(&p).fresh_session(), "new-session");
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
