#![deny(unsafe_code)]
use super::*;

#[test]
fn prefix_command_opens_settings() {
    for cmd in ["settings", ":settings"] {
        let mut live = super::super::s1_acceptance_frames::s2::Live::new(false);
        for byte in format!("\x02:{cmd}").bytes() {
            live.tick(&[byte]);
        }
        let out = live.tick(b"\r");
        assert_eq!(out.script.as_deref(), Some("show-options -H"));
        assert!(
            live.rows[0].contains("Настройки") && live.rows[0].contains("Внешний вид"),
            "{}",
            live.rows[0]
        );
        assert_eq!(live.views.page, "settings");
        assert_eq!(live.views.settings.as_ref().unwrap().selected, Theme);
    }
}

#[test]
fn filter_matches_labels_descriptions_and_option_names() {
    for lang in [UiLang::En, UiLang::Ru] {
        let d = Display {
            lang,
            width: 120,
            height: 36,
            tier: vibe_tui_kit::UiTier::T3,
        };
        let mut v = Views::default();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.toml");
        v.load_path(d, Some(path.clone()));
        v.open(Some("settings"));
        let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
        let mut press = |k| {
            v.settings_page(d, Some(KeyEvent::from(k)), &mut b);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            (v.settings.as_ref().unwrap().selected, text, v.draft().theme)
        };
        for query in ["prefix", lang.tr("BEFORE A COMMAND", "ПЕРЕД КОМАНДОЙ")] {
            for c in format!("/{query}").chars() {
                press(K::Char(c));
            }
            press(K::Down);
            assert_eq!(press(K::Up).0, Leader);
            press(K::Esc);
        }
        for c in lang.tr("/THEMEx", "/ТЕМАx").chars() {
            press(K::Char(c));
        }
        let empty = press(K::Enter).1;
        assert!(empty.contains(lang.tr("No matches", "Нет совпадений")));
        let footer = &empty.chars().skip(120 * 35).collect::<String>();
        assert!(
            footer.contains(lang.tr("reset", "сбросить"))
                && footer.contains(lang.tr("back", "назад")),
            "{footer}"
        );
        assert_eq!(press(K::Backspace).0, Theme);
        assert_eq!(press(K::Enter).2, settings::Appearance::Dark);
        press(K::Delete);
        press(K::Tab);
        assert_eq!(press(K::Enter).2, settings::Appearance::System);
        assert!(
            press(K::Esc)
                .1
                .contains(lang.tr("Filter settings", "Фильтр настроек"))
        );
    }
}
