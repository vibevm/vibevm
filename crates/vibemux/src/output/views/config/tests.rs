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
        v.settings.as_mut().unwrap().click(6, 25, 120, 36);
        key(&mut v, K::Enter, Restore, restore);
        v.settings.as_mut().unwrap().click(6, 3, 120, 36);
        v.settings.as_mut().unwrap().click(40, 15, 120, 36);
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
        for width in [72, 83, 84, 120] {
            let mut b = Buffer::empty(Rect::new(0, 0, width, 22));
            for origin in ["default", "runtime", "vibemux.conf:42"] {
                page.page(lang, origin, &[], b.area, &mut b);
                let line = |y| (0..width).map(|x| b[(x, y)].symbol()).collect::<String>();
                assert_eq!(line(9).contains("│"), width >= 84);
                assert!(line(19).contains("tmux: prefix"));
                assert!(line(19).contains(match origin {
                    "default" => lang.tr("default", "по умолчанию"),
                    "runtime" => lang.tr("runtime", "во время работы"),
                    _ => origin,
                }));
            }
        }
        v.config
            .options
            .load("-g\t/tmp/vibemux.conf:17\tprefix F12\n");
        v.settings_page(d, None, &mut b);
        assert!(
            b.content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .contains("vibemux.conf:17")
        );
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
