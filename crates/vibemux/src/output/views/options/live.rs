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
            if stage == 0 {
                client.execute(&script("buffer-limit", Some("77"))).unwrap();
                assert!(
                    ctl.execute("show-options -Hs")
                        .unwrap()
                        .contains("-s\tdefault\tbuffer-limit 77\n")
                );
                assert!(client.execute("show-options -g buffer-limit").is_err());
                client.execute(&script("buffer-limit", None)).unwrap();
                assert!(
                    !ctl.execute("show-options -Hs")
                        .unwrap()
                        .contains("buffer-limit ")
                );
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
            assert_eq!(
                row.contains("settings.toml:"),
                stage == 1 || (name == "agents.launch.show" && stage == 2),
                "{row}"
            );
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
                assert!(row.contains(&format!("{default:16} ")), "{row}");
            }
        }
    }
}
