#![deny(unsafe_code)]
use super::*;
mod live {
    use super::*;
    use std::sync::{Arc, Mutex};
    use vibe_mux::server::{Client, ClientHost, ClientHostFactory, Effects, Server, Surfaces};

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Option<Arc<ModelSnapshot>>>>);
    impl ClientHostFactory for Capture {
        fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
            Box::new(self.clone())
        }
    }
    impl ClientHost for Capture {
        fn render(&mut self, model: Arc<ModelSnapshot>, _: Surfaces) -> Effects {
            *self.0.lock().unwrap() = Some(model);
            Default::default()
        }
    }
    fn display() -> Display {
        Display {
            width: 120,
            height: 64,
            lang: UiLang::En,
            tier: vibe_tui_kit::UiTier::T3,
        }
    }
    fn script(key: &str, value: Option<&str>) -> String {
        let d = display();
        let mut v = Views::default();
        v.load_path(d, None);
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        let mut out = Pending::default();
        let mut press = |code| v.option_page(d, Some(code), &mut b, &mut out);
        for c in format!("/{key}").chars() {
            press(K::Char(c));
        }
        if let Some(value) = value {
            press(K::Enter);
            for _ in 0..16 {
                press(K::Backspace);
            }
            for c in value.chars() {
                press(K::Char(c));
            }
            press(K::Enter);
        } else {
            press(K::Delete);
        }
        out.script.unwrap()
    }
    #[test]
    fn server_filter_includes_local_rows() {
        let d = display();
        for query in ["-s", "server", "сервер"] {
            let mut v = Views::default();
            v.load_path(d, None);
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            for c in format!("/{query}").chars() {
                v.option_page(d, Some(K::Char(c)), &mut b, &mut Pending::default());
            }
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            for key in LOCAL.keys() {
                assert!(text.contains(&format!("-s {}", key)), "{query}: {key}");
            }
        }
    }
    #[test]
    fn categories_edit_and_reset_live_options_and_lock_the_desktop() {
        use crate::shell::desktop::slim_bar;
        for lang in [UiLang::En, UiLang::Ru] {
            let tmp = tempfile::tempdir().unwrap();
            let capture = Capture::default();
            let server = Server::start_with_config(
                &tmp.path().join("ipc"),
                vec![],
                Box::new(capture.clone()),
                None,
            )
            .unwrap();
            let mut ctl = Client::connect(&server.endpoint).unwrap();
            ctl.execute("new-session -s desk").unwrap();
            let (mut client, _) = Client::attach(
                &server.endpoint,
                SessionId(0),
                ClientCapabilities {
                    size: TermSize::cells(120, 36),
                    read_only: false,
                    ignore_size: false,
                    tier_t3: true,
                    is_ui_client: true,
                    label: String::new(),
                },
            )
            .unwrap();

            let d = Display { lang, ..display() };
            let mut v = Views::default();
            v.load_path(d, None);
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            for (value, origin, label) in [
                ("top", "default", lang.tr("default", "по умолчанию")),
                ("bottom", "runtime", lang.tr("runtime", "во время работы")),
            ] {
                if value == "bottom" {
                    client
                        .execute("set-option -gw pane-border-status bottom")
                        .unwrap();
                }
                let rows = client.execute("show-options -H").unwrap();
                assert!(
                    rows.contains(&format!("\t{origin}\tpane-border-status {value}")),
                    "{rows}"
                );
                v.config.options.load(&rows);
                v.open(Some("settings"));
                v.settings.as_mut().unwrap().selected = settings::Setting::Border;
                v.settings_page(d, None, &mut b);
                let text: String = b.content.iter().map(|c| c.symbol()).collect();
                assert!(
                    text.contains(&format!("tmux: pane-border-status -w · {label}")),
                    "{text}"
                );
            }
            client
                .execute("set-option -gwu pane-border-status")
                .unwrap();
            for (category, row, key, new, flag) in [
                (7, 0, "window-size", "manual", "-gw"),
                (5, 1, "focus-follows-mouse", "on", "-g"),
                (3, 0, "base-index", "2", "-g"),
                (3, 1, "pane-border-status", "bottom", "-gw"),
                (6, 0, "allow-passthrough", "on", "-gp"),
                (6, 1, "history-limit", "512", "-g"),
            ] {
                v.open(Some("settings"));
                v.config
                    .options
                    .load(&client.execute("show-options -H").unwrap());
                let mut press = |k| {
                    let mut out = Pending::default();
                    v.settings_surface(d, Some(KeyEvent::from(k)), Some(k), &mut b, &mut out);
                    out.script
                };
                press(K::Tab);
                for _ in 0..category {
                    press(K::Down);
                }
                press(K::Right);
                for _ in 0..row {
                    press(K::Down);
                }
                let mut script = press(K::Enter);
                if flag == "-g" && key != "focus-follows-mouse" {
                    for _ in 0..10 {
                        press(K::Backspace);
                    }
                    for c in new.chars() {
                        press(K::Char(c));
                    }
                    script = press(K::Enter);
                }
                let script = script.unwrap();
                assert_eq!(script, format!("set-option {flag} {key} {new}"));
                client.execute(&script).unwrap();
                assert_eq!(
                    client
                        .execute(&format!("show-options -v {key}"))
                        .unwrap()
                        .trim(),
                    new
                );
                if key == "window-size" {
                    client.input(b"\x02r").unwrap();
                    let snapshot = || capture.0.lock().unwrap().clone().unwrap();
                    let initial = snapshot();
                    let wid = initial.sessions[&SessionId(0)].active_window.unwrap();
                    let size = initial.windows[&wid].sizing().size();
                    client.resize(TermSize::cells(92, 30)).unwrap();
                    let m = snapshot();
                    assert_eq!(m.windows[&wid].sizing().size(), size);
                    let bar = slim_bar::render(
                        d,
                        &m,
                        slim_bar::Context {
                            session: SessionId(0),
                            client: *m.clients.keys().next().unwrap(),
                            time: "12:00",
                        },
                    );
                    assert!(bar.cells.content.iter().any(|c| c.symbol().contains("🔒")));
                }
                if flag == "-gp" {
                    client
                        .execute("set-option -p allow-passthrough all")
                        .unwrap();
                    assert_eq!(
                        client
                            .execute("show-options -pv allow-passthrough")
                            .unwrap()
                            .trim(),
                        "all"
                    );
                }
                press(K::Delete);
                press(K::Tab);
                let reset = press(K::Enter).unwrap();
                if flag == "-gp" {
                    let text: String = b.content.iter().map(|c| c.symbol()).collect();
                    assert!(text.contains("tmux: allow-passthrough -p"), "{text}");
                    assert_eq!(
                        reset,
                        "set-option -pu allow-passthrough; set-option -gpu allow-passthrough"
                    );
                }
                client.execute(&reset).unwrap();
                if flag == "-gp" {
                    assert_eq!(
                        client
                            .execute("show-options -pv allow-passthrough")
                            .unwrap()
                            .trim(),
                        "off"
                    );
                }
                let default = vibe_mux::model::options::list_all()
                    .find(|(k, _)| *k == key)
                    .unwrap()
                    .1;
                assert_eq!(
                    client
                        .execute(&format!("show-options -gv {key}"))
                        .unwrap()
                        .trim(),
                    default
                );
            }
        }
    }
    #[test]
    fn client_controls_change_new_desktops_and_pointer_behavior() {
        for lang in [UiLang::En, UiLang::Ru] {
            let tmp = tempfile::tempdir().unwrap();
            let server = Server::start_with_config(
                &tmp.path().join("ipc"),
                vec![],
                Box::new(Capture::default()),
                Some(tmp.path().join("vibemux.conf")),
            )
            .unwrap();
            let mut ctl = Client::connect(&server.endpoint).unwrap();
            ctl.execute("new-session -s desk").unwrap();
            let d = Display { lang, ..display() };
            let mut v = Views::default();
            v.load_path(d, None);
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            use crate::output::terminal::{mouse_bytes, pointer};
            use ratatui_crossterm::crossterm::event::{
                KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
            };
            let projection = wm::project(
                &wm::ArrangementIntention::new(wm::DesktopIntention::Tiled(
                    wm::split::SplitNode::Leaf(1),
                )),
                wm::Size {
                    cols: d.width,
                    rows: d.height,
                },
                Default::default(),
                1,
                wm::DEFAULT_MIN_TILE,
            );
            let text = |b: &Buffer| b.content.iter().map(|c| c.symbol()).collect::<String>();
            let hud = |v: &mut Views| {
                let mut scene = Buffer::empty(Rect::new(0, 0, d.width, d.height));
                let c = crate::compositor::Compositor::new(d.tier);
                for width in [d.width - 1, d.width] {
                    v.pointer
                        .decorate(Display { width, ..d }, &projection, &mut scene, &c, true);
                }
                text(&scene).contains("→")
            };
            assert!(hud(&mut v));
            let bypass = |v: &mut Views, modifiers| {
                for kind in [
                    MouseEventKind::Down(MouseButton::Left),
                    MouseEventKind::Drag(MouseButton::Left),
                ] {
                    let bytes = mouse_bytes(MouseEvent {
                        kind,
                        column: 1,
                        row: 1,
                        modifiers,
                    });
                    let event = pointer(&bytes).unwrap();
                    assert!(!v.captures(event.0));
                    let mut out = Pending::default();
                    v.pointer_event(event, &projection, &mut Default::default(), &mut out, d);
                    assert!(out.script.is_none());
                }
            };
            bypass(&mut v, KeyModifiers::SHIFT);
            for (category, row, value) in [
                (2, 1, "main-vertical"),
                (3, 2, "grid"),
                (3, 3, "on"),
                (5, 2, "Alt"),
                (7, 1, "off"),
                (7, 2, "off"),
            ] {
                v.open(Some("settings"));
                let mut press = |k| {
                    let mut out = Pending::default();
                    v.settings_surface(d, Some(KeyEvent::from(k)), Some(k), &mut b, &mut out);
                    if let Some(script) = out.script {
                        ctl.execute(&script).unwrap();
                    }
                    (0..d.width)
                        .map(|x| b[(x, d.height - 3)].symbol())
                        .collect::<String>()
                };
                press(K::Tab);
                for _ in 0..category {
                    press(K::Down);
                }
                press(K::Right);
                let mut line = String::new();
                for _ in 0..row {
                    line = press(K::Down);
                }
                let default = lang.tr("default", "по умолчанию");
                let runtime = lang.tr("runtime", "во время работы");
                assert!(line.trim_end().ends_with(default), "{line}");
                assert!(press(K::Enter).trim_end().ends_with(runtime));
                press(K::Delete);
                press(K::Tab);
                assert!(press(K::Enter).trim_end().ends_with(default));
                assert!(press(K::Enter).trim_end().ends_with(runtime));
                let line = (0..d.width)
                    .map(|x| b[(x, 9 + row * 2)].symbol())
                    .collect::<String>();
                assert!(line.trim_end().ends_with(value), "{line}");
            }
            v.close();
            assert!(!hud(&mut v));
            bypass(&mut v, KeyModifiers::ALT);
            let mut out = Pending::default();
            v.action(A::NewWindow, &mut out);
            v.child_path(&mut out);
            let cmd = out.script.take().unwrap();
            assert!(cmd.contains("select-layout"));
            ctl.execute(&cmd).unwrap();
            assert_eq!(
                ctl.execute("show-options -gv window-size").unwrap().trim(),
                "latest"
            );
            v.settings
                .as_mut()
                .unwrap()
                .controls
                .activate(settings::Setting::DesktopMode);
            v.action(A::NewWindow, &mut out);
            v.child_path(&mut out);
            let floating = out.script.take().unwrap();
            assert!(floating.ends_with("toggle-floating"));
            ctl.execute(&floating).unwrap();
            assert_eq!(
                ctl.execute("display-message -p '#{vibemux_pane_floating}'")
                    .unwrap()
                    .trim(),
                "1"
            );
            v.take_size(&mut out);
            assert_eq!(out.script.take().as_deref(), Some("refresh-client"));
            v.config.process = "bash".into();
            for key in [K::Esc, K::Enter] {
                v.action(A::KillPane, &mut out);
                v.child_path(&mut out);
                assert!(out.script.is_none());
                b.reset();
                v.appearance(&mut b, d);
                assert!(text(&b).contains(lang.tr(
                    "Close window running bash?",
                    "Закрыть окно с процессом bash?"
                )));
                v.settings_surface(d, Some(key.into()), Some(key), &mut b, &mut out);
                v.child_path(&mut out);
                assert_eq!(
                    out.script.take().as_deref(),
                    (key == K::Enter).then_some("kill-pane")
                );
            }
        }
    }
    #[test]
    fn editor_updates_live_session_and_survives_restart_and_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vibemux.conf");
        let cases = [
            ("mode-keys", "vi", "emacs", "-w"),
            ("switch-mode-match-style", "bold", "reverse", "-w"),
            ("pane-border-status", "bottom", "off", "-w"),
            ("allow-passthrough", "all", "off", "-p"),
        ];
        for stage in 0..3 {
            let capture = Capture::default();
            let server = Server::start_with_config(
                &tmp.path().join(format!("ipc{stage}")),
                vec![],
                Box::new(capture.clone()),
                Some(path.clone()),
            )
            .unwrap();
            let mut ctl = Client::connect(&server.endpoint).unwrap();
            ctl.execute("new-session -s desk").unwrap();
            let (mut client, _) = Client::attach(
                &server.endpoint,
                SessionId(0),
                ClientCapabilities {
                    size: TermSize::cells(120, 36),
                    read_only: false,
                    ignore_size: false,
                    tier_t3: true,
                    is_ui_client: true,
                    label: String::new(),
                },
            )
            .unwrap();
            let check = |client: &mut Client, key: &str, expected: &str| {
                client.input(b"\x02r").unwrap();
                let model = capture.0.lock().unwrap().clone();
                let session = model.as_ref().unwrap().sessions.values().next().unwrap();
                assert_eq!(session.options.value(key), expected, "{stage}: {key}");
                assert_eq!(
                    client
                        .execute(&format!("show-options -v {key}"))
                        .unwrap()
                        .trim(),
                    expected
                );
            };
            for (key, value, default, flag) in [
                ("buffer-limit", "77", "50", "-s"),
                ("pane-base-index", "4", "0", "-gw"),
            ] {
                if stage == 0 {
                    client.execute(&script(key, Some(value))).unwrap();
                }
                let read = |client: &mut Client| {
                    client
                        .execute(&format!("show-options {flag}v {key}"))
                        .unwrap()
                };
                assert_eq!(
                    read(&mut client).trim(),
                    if stage == 2 { default } else { value }
                );
                if stage == 1 {
                    client.execute(&script(key, None)).unwrap();
                    assert_eq!(read(&mut client).trim(), default);
                }
            }
            for (key, value, default, scope) in cases {
                if stage == 0 {
                    client.execute(&script(key, Some(value))).unwrap();
                }
                let reset = if key == "pane-border-status" {
                    "top"
                } else {
                    default
                };
                check(&mut client, key, if stage == 2 { reset } else { value });
                if stage == 1 {
                    client
                        .execute(&format!(
                            "set-option -g {key} {value}; set-option {scope} {key} {value}"
                        ))
                        .unwrap();
                    client.execute(&script(key, None)).unwrap();
                    check(&mut client, key, reset);
                    assert_eq!(
                        client
                            .execute(&format!("show-options -gv {key}"))
                            .unwrap()
                            .trim(),
                        default
                    );
                }
            }
        }
    }
}

#[test]
fn localized_live_filter_and_scoped_reset() {
    for (lang, query, key, flag) in [
        (UiLang::Ru, "СКВОЗНАЯ", "allow-passthrough", "-p"),
        (UiLang::En, "buffer-limit", "buffer-limit", "-s"),
        (UiLang::En, "pane-base-index", "pane-base-index", "-w"),
        (UiLang::Ru, "клавиша входа", "prefix", "-g"),
    ] {
        let mut v = Views::default();
        let d = Display {
            lang,
            width: 120,
            height: 22,
            tier: vibe_tui_kit::UiTier::T3,
        };
        v.load_path(d, None);
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        let mut out = Pending::default();
        for c in format!("/{query}").chars() {
            v.option_page(d, Some(K::Char(c)), &mut b, &mut out);
        }
        let row = (0..d.width).map(|x| b[(x, 1)].symbol()).collect::<String>();
        assert!(row.starts_with(&format!("{flag} {key}")), "{row}");
        v.option_page(d, Some(K::Delete), &mut b, &mut out);
        let mut expected = format!("set-option {flag}u {key}");
        if matches!(flag, "-p" | "-w") {
            expected.push_str(&format!("; set-option -g{}u {key}", &flag[1..]));
        }
        assert_eq!(out.script, Some(expected));
    }
}

#[test]
fn every_registered_local_option_edits_and_resets() {
    let cases = [
        ("agents.launch.show", "all"),
        ("vibemux.launcher.favorites", r#"["system:path:vim"]"#),
        ("vibemux.launcher.hidden", r#"["system:path:less"]"#),
        (
            "vibemux.launcher.kind_override",
            r#"{"system:path:vim":"tui"}"#,
        ),
        ("vibemux.leader", "f12"),
        ("vibemux.ribbon_mode", "expanded"),
        ("vibemux.dock_visibility", "off"),
        ("vibemux.theme", "light"),
        ("vibemux.mouse", "false"),
        ("vibemux.slim", "false"),
        ("vibemux.broadcast", "true"),
        ("vibemux.direct_keys", "true"),
        ("vibemux.tmux_shim", "false"),
        ("vibemux.reduced_motion", "true"),
        (
            "vibemux.restore.program",
            if cfg!(windows) { "cmd" } else { "sh" },
        ),
        ("vibemux.restore.allow_list", r#"["sh"]"#),
        ("vibemux.trusted_repos", r#"["example"]"#),
        ("vibemux.grids", r#"{"test":{"start_cmd":"sh"}}"#),
    ];
    assert_eq!(cases.len(), LOCAL.len());
    for (name, value) in cases {
        let d = Display {
            width: 240,
            height: 36,
            lang: UiLang::En,
            tier: vibe_tui_kit::UiTier::T3,
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.toml");
        let default = &LOCAL[name];
        for stage in 0..3 {
            let mut v = Views::default();
            v.load_path(d, Some(path.clone()));
            v.page = "options";
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            let mut press = |k| {
                v.option_page(d, Some(k), &mut b, &mut Pending::default());
                (0..d.width).map(|x| b[(x, 1)].symbol()).collect::<String>()
            };
            let mut row = String::new();
            for c in format!("/{name}").chars() {
                row = press(K::Char(c));
            }
            assert!(
                row.starts_with(&format!("-s {name}"))
                    && row.contains(&format!("default: {default:?}")),
                "{row}"
            );
            let file = if name.starts_with("vibemux.launcher.") {
                "launchers.toml:"
            } else {
                "settings.toml:"
            };
            assert_eq!(row.contains(file), stage == 1, "{row}");
            if stage == 0 {
                press(K::Enter);
                for _ in default.chars() {
                    press(K::Backspace);
                }
                for c in value.chars() {
                    press(K::Char(c));
                }
                press(K::Enter);
            } else if stage == 1 {
                assert!(row.contains(value), "{row}");
                press(K::Delete);
            } else {
                assert!(row.contains(" default ·"), "{row}");
                assert!(row.contains(&format!("{default:16} ")), "{row}");
            }
        }
    }
}

#[test]
fn launcher_filter_lists_shared_catalog_settings() {
    let d = Display {
        width: 180,
        height: 36,
        lang: UiLang::Ru,
        tier: vibe_tui_kit::UiTier::T3,
    };
    let mut v = Views::default();
    v.load_path(d, None);
    let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
    for c in "/launcher".chars() {
        v.option_page(d, Some(K::Char(c)), &mut b, &mut Pending::default());
    }
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    for (name, _) in launchers::KEYS {
        assert!(text.contains(&format!("-s {name}")));
    }
    assert!(text.contains("по умолчанию ·"));
    assert!(!text.contains("vibemux.mouse"));
}
