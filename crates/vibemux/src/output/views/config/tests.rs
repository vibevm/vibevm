#![deny(unsafe_code)]
use super::*;
#[test]
fn konsole_indicators_are_independent() {
    assert!(is_konsole(true, None));
    assert!(is_konsole(false, Some("Konsole")));
    assert!(!is_konsole(false, Some("xterm")));
}

#[test]
fn settings_confirmation_routes_escape_and_persists_only_approval() {
    let (model, surfaces) = super::super::overlays::tests::sample();
    let model = model.snapshot();
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let p = wm::project(
        &model.windows[&WindowId(1)].intention,
        Size {
            cols: 120,
            rows: 36,
        },
        wm::ExclusiveZones::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let source = "vibemux.leader='f12'";
    fs::write(&path, source).unwrap();
    let mut views = Views::default();
    views.load_config(d);
    views.config.path = Some(path.clone());
    views.config.source = source.into();
    views.config.error = false;
    views.preferences = Some(VibemuxSettings::load(source, "", "", "").unwrap());
    views.settings.as_mut().unwrap().draft.leader = LeaderKey::F12;
    views.page = "settings";
    let mut key = |code| {
        views.paint(
            d,
            &model,
            ClientId(1),
            &surfaces,
            &mut Buffer::empty(Rect::new(0, 0, 120, 36)),
            Some(KeyEvent::from(code)),
            &mut Pending::default(),
            &p,
        );
        (
            views.page,
            views.draft().leader,
            views.settings.as_ref().unwrap().confirm_reset,
        )
    };
    for cancel in [K::Enter, K::Esc] {
        assert_eq!(key(K::Delete).2, Some(Leader));
        assert_eq!(key(cancel), ("settings", LeaderKey::F12, None));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    key(K::Delete);
    key(K::Tab);
    assert_eq!(key(K::Enter), ("settings", LeaderKey::CtrlB, None));
    let saved = VibemuxSettings::load(&fs::read_to_string(path).unwrap(), "", "", "").unwrap();
    assert_eq!(
        saved.effective().leader,
        crate::services::settings::Leader::CtrlB
    );
}

#[test]
fn editor_save_delete_and_conflict() {
    use crate::input::KeyModifiers as Mods;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("nested/settings.toml");
    let mut views = Views::default();
    views.config.path = Some(path.clone());
    views.page = "grids";
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let key = |views: &mut Views, code, mods| {
        views.grids(
            d,
            &mut Buffer::empty(Rect::new(0, 0, 120, 36)),
            Some(KeyEvent::new(code, mods)),
            &mut Pending::default(),
            "test",
            &[],
        )
    };
    let saved = || {
        VibemuxSettings::load(&fs::read_to_string(&path).unwrap(), "", "", "")
            .unwrap()
            .effective()
            .grids
            .contains_key("new")
    };
    key(&mut views, K::Char('n'), Mods::NONE);
    key(&mut views, K::Char('s'), Mods::CONTROL);
    assert!(saved());
    key(&mut views, K::Delete, Mods::NONE);
    assert!(!saved());
    fs::write(&path, "# concurrent edit").unwrap();
    key(&mut views, K::Char('n'), Mods::NONE);
    key(&mut views, K::Char('s'), Mods::CONTROL);
    assert!(views.config.error);
    assert_eq!(fs::read_to_string(path).unwrap(), "# concurrent edit");
}

#[test]
fn sidebar_and_controls_follow_keyboard_and_pointer_focus() {
    for lang in [UiLang::En, UiLang::Ru] {
        let d = Display {
            width: 120,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
            lang,
        };
        let mut v = Views::default();
        v.load_path(d, None);
        v.page = "settings";
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        let mut key = |v: &mut Views, k: K, selected: settings::Setting, expected: &str| {
            v.settings_page(d, Some(KeyEvent::from(k)), &mut b);
            assert_eq!(v.settings.as_ref().unwrap().selected, selected);
            let bottom: String = (0..120).map(|x| b[(x, 34)].symbol()).collect();
            assert!(bottom.contains(expected), "{bottom}");
        };
        let colors = lang.tr("color scheme", "цветовую схему");
        let leader = lang.tr("before a command", "перед командой");
        let restore = lang.tr("restoring a session", "восстановления сеанса");
        let before = v.draft();
        key(&mut v, K::Tab, Leader, leader);
        key(&mut v, K::Up, Theme, colors);
        key(&mut v, K::Right, Theme, colors);
        key(
            &mut v,
            K::Down,
            Ribbon,
            lang.tr("command ribbon", "ленту команд"),
        );
        key(
            &mut v,
            K::Left,
            Ribbon,
            lang.tr("command ribbon", "ленту команд"),
        );
        key(&mut v, K::Down, Leader, leader);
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
        let mut state = crate::shell::host::ShellState::default();
        let mut out = Pending::default();
        let mut click = |v: &mut Views, x, y| {
            v.pointer_event((0, x, y), &projection, &mut state, &mut out, d);
        };
        click(&mut v, 6, 25);
        key(&mut v, K::Enter, Restore, restore);
        click(&mut v, 6, 3);
        click(&mut v, 40, 15);
        key(
            &mut v,
            K::Down,
            Mouse,
            lang.tr("move windows", "перемещайте окна"),
        );
        assert_eq!(before, v.draft());
    }
}

#[test]
fn registry_surfaces_and_narrow_origins() {
    use crate::shell::nav::search::{self, Intent};
    if !isolated_settings() {
        return;
    }
    let repo = env::current_dir().unwrap();
    let home = repo.join("user");
    crate::prefs_test::set(&repo, &home, "vibemux.mouse", "false", "L2");
    let (_server, mut ctl) = restarted_prefix(&repo);
    let line_origin = |path: PathBuf, key: &str| {
        let source = fs::read_to_string(&path).unwrap();
        let n = source
            .lines()
            .position(|row| row.trim_start().starts_with(&format!("{key} =")))
            .unwrap()
            + 1;
        format!("{}:{n}", path.display())
    };
    for lang in [UiLang::En, UiLang::Ru] {
        let d = Display {
            width: 120,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
            lang,
        };
        let mut v = Views::default();
        v.load_config(d);
        v.page = "settings";
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        let page = v.settings.as_mut().unwrap();
        let hits = page.ribbon(lang, b.area, &mut b);
        let mut items = vec![];
        search::options(&mut items, lang, page.draft);
        for r in settings::SETTINGS {
            assert_eq!(
                hits.iter()
                    .filter(|(t, _)| *t == RibbonTarget::Command(r.command))
                    .count(),
                usize::from(r.quick)
            );
            assert_eq!(
                items
                    .iter()
                    .filter(|i| matches!(i.intent,Intent::Setting(s) if s==r.id))
                    .count(),
                1
            );
            page.selected = r.id;
            page.page(lang, "", &[], b.area, &mut b);
            let screen: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(screen.contains(r.label(lang)), "{}", r.key);
        }
        page.selected = Leader;
        v.config
            .options
            .load(&ctl.execute("show-options -H").unwrap());
        for width in [72, 83, 84, 120] {
            let mut b = Buffer::empty(Rect::new(0, 0, width, 22));
            v.settings_page(
                Display {
                    width,
                    height: 22,
                    ..d
                },
                None,
                &mut b,
            );
            let line = |y| (0..width).map(|x| b[(x, y)].symbol()).collect::<String>();
            assert_eq!(line(9).contains("│"), width >= 84);
            assert!(line(19).contains("tmux: prefix"), "{}", line(19));
            if width == 120 {
                assert!(line(19).contains("vibemux.conf:2"), "{}", line(19));
            }
        }
        let wide = Display { width: 240, ..d };
        let option = |v: &mut Views, key, edit, reset| local_option(v, wide, key, edit, reset).0;
        for value in ["all", "terminal"] {
            let row = option(&mut v, "agents.launch.show", Some(value), false);
            assert!(
                row.contains(&format!(
                    "{value:16} {}",
                    line_origin(home.join("settings.toml"), "show")
                )),
                "{row}"
            );
        }
        let row = option(&mut v, "agents.launch.show", None, true);
        assert!(
            row.contains(&format!(
                "{:<16} {} ·",
                "terminal",
                lang.tr("default", "по умолчанию")
            )),
            "{row}"
        );
        let row = option(&mut v, "vibemux.mouse", None, false);
        assert!(
            row.contains(&line_origin(repo.join(".vibe/settings.toml"), "mouse")),
            "{row}"
        );
        let row = option(&mut v, "vibemux.mouse", Some("true"), false);
        assert!(
            row.contains(&line_origin(
                repo.join(".vibe/settings.local.toml"),
                "mouse"
            )),
            "{row}"
        );
        option(&mut v, "vibemux.mouse", None, true);
        let mut screen = Buffer::empty(Rect::new(0, 0, wide.width, wide.height));
        let runtime =
            Server::start_with_config(&repo.join("runtime"), vec![], Box::new(Host), None).unwrap();
        let mut client = Client::connect(&runtime.endpoint).unwrap();
        client
            .execute("new-session -s desk; set-option -gw pane-border-status bottom")
            .unwrap();
        v.config
            .options
            .load(&client.execute("show-options -H").unwrap());
        v.settings.as_mut().unwrap().selected = Border;
        v.settings_page(wide, None, &mut screen);
        let text: String = screen.content.iter().map(|c| c.symbol()).collect();
        assert!(
            text.contains(lang.tr("runtime", "во время работы")),
            "{text}"
        );
        v.settings.as_mut().unwrap().selected = Leader;
        let mut b = Buffer::empty(Rect::new(0, 0, 72, 22));
        for k in [K::Tab, K::Up, K::Tab] {
            v.settings_page(
                Display {
                    width: 72,
                    height: 22,
                    ..d
                },
                Some(KeyEvent::from(k)),
                &mut b,
            );
        }
        assert_eq!(v.settings.as_ref().unwrap().selected, Theme);
        assert!(
            (0..72)
                .map(|x| b[(x, 0)].symbol())
                .collect::<String>()
                .contains(lang.tr("Appearance", "Внешний вид"))
        );
    }
}

// Isolate cwd and all three preference layers from the parallel test runner.
pub(super) fn isolated_settings() -> bool {
    if env::var_os("VMX_SETTINGS_CHILD").is_some() {
        return true;
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().canonicalize().unwrap();
    fs::create_dir(repo.join(".git")).unwrap();
    fs::create_dir(repo.join(".vibe")).unwrap();
    let result = std::process::Command::new(env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .current_dir(&repo)
        .env("VMX_SETTINGS_CHILD", &repo)
        .env("VIBEMUX_CONFIG_DIR", &repo)
        .env_remove("VIBEMUX_SETTINGS")
        .env("VIBE_SETTINGS", repo.join("user"))
        .output()
        .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
    false
}

fn local_option(
    v: &mut Views,
    d: Display,
    name: &str,
    edit: Option<&str>,
    reset: bool,
) -> (String, Pending) {
    let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
    let mut out = Pending::default();
    v.config.options.inspect(name);
    let mut press = |k| v.option_page(d, k, &mut b, &mut out);
    if let Some(value) = edit {
        press(Some(K::Enter));
        for _ in 0..16 {
            press(Some(K::Backspace));
        }
        for c in value.chars() {
            press(Some(K::Char(c)));
        }
        press(Some(K::Enter));
    } else if reset {
        press(Some(K::Delete));
    }
    press(None);
    v.child_path(&mut out);
    ((0..d.width).map(|x| b[(x, 1)].symbol()).collect(), out)
}

#[test]
fn mouse_holding_layer_and_live_reset() {
    use crate::output::in_server_host::Factory;
    use vibe_mux::server::{Client, Server};
    if !isolated_settings() {
        return;
    }
    let repo = env::current_dir().unwrap();
    let home = repo.join("user");
    let user = home.join("settings.toml");
    let local = repo.join(".vibe/settings.local.toml");
    let server = Server::start_with_config(
        &repo.join("ipc"),
        vec![],
        Box::new(Factory::default()),
        Some(repo.join("vibemux.conf")),
    )
    .unwrap();
    let mut ctl = Client::connect(&server.endpoint).unwrap();
    ctl.execute("new-session -s desk").unwrap();
    let d = Display {
        width: 240,
        height: 36,
        lang: UiLang::En,
        tier: vibe_tui_kit::UiTier::T3,
    };
    let mut v = Views::default();
    v.load_config(d);
    let mut change = |edit: Option<&str>, expected: &str, origin: &str| {
        let (row, out) = local_option(&mut v, d, "vibemux.mouse", edit, edit.is_none());
        assert!(row.contains(&format!(" {origin}")), "{row}");
        ctl.execute(&out.script.unwrap()).unwrap();
        assert_eq!(
            ctl.execute("show-options -gv mouse").unwrap().trim(),
            expected
        );
    };
    let clean =
        |path: &std::path::Path| assert!(!fs::read_to_string(path).unwrap().contains("mouse ="));
    change(Some("false"), "off", user.to_str().unwrap());
    change(None, "on", "default ·");
    clean(&user);
    crate::prefs_test::set(&repo, &home, "vibemux.mouse", "false", "L2");
    change(Some("true"), "on", local.to_str().unwrap());
    assert!(fs::read_to_string(&local).unwrap().contains("mouse = true"));
    clean(&user);
    change(
        None,
        "off",
        repo.join(".vibe/settings.toml").to_str().unwrap(),
    );
    clean(&local);
    clean(&user);
}

use vibe_mux::server::{Client, ClientHost, ClientHostFactory, Server};
pub(super) struct Host;
impl ClientHostFactory for Host {
    fn create(&mut self, _: ClientId) -> Box<dyn ClientHost> {
        unreachable!()
    }
}
pub(super) fn restarted_prefix(repo: &std::path::Path) -> (Server, Client) {
    let conf = repo.join("vibemux.conf");
    let start = || {
        let server = Server::start_with_config(
            &repo.join("ipc"),
            vec![],
            Box::new(Host),
            Some(conf.clone()),
        )
        .unwrap();
        let mut ctl = Client::connect(&server.endpoint).unwrap();
        ctl.execute("new-session -s desk").unwrap();
        (server, ctl)
    };
    {
        let (_server, mut ctl) = start();
        ctl.execute("set-option -s buffer-limit 75").unwrap();
        ctl.execute("set-option -g prefix F12").unwrap();
    }
    let (server, mut ctl) = start();
    let rows = ctl.execute("show-options -H").unwrap();
    assert!(
        rows.contains(&format!("{}:2\tprefix F12", conf.display())),
        "{rows}"
    );
    (server, ctl)
}
