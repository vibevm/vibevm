#![deny(unsafe_code)]

use super::{
    render::draw_with_hits,
    settings::{PAGE_KEYBOARD_SHORTCUTS, PAGE_KEYBOARD_TERMINAL_KEYS},
    state::{PrefsApp, PrefsCtx},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::{build_schema, ui_prefs::KEYBOARD_LAYOUTS},
        theme::{PaletteName, Theme, Tier},
        ui::hit_map::{HitMap, HitTarget},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_settings::{loader::LayeredRaw, resolver::resolve};

#[test]
fn terminal_keys_localized_form_fits_settings_pane() {
    for (lang, locale) in [(UiLang::En, "en"), (UiLang::Ru, "ru")] {
        for tier in [Tier::T0, Tier::T3] {
            for (width, height) in [(80, 24), (120, 36)] {
                let schema = build_schema();
                let prefs = resolve(
                    LayeredRaw::default(),
                    &schema,
                    toml::Table::new(),
                    toml::Table::new(),
                );
                let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
                app.lang = lang;
                app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                app.rebuild();
                assert!(
                    app.select_search_target(PAGE_KEYBOARD_TERMINAL_KEYS, Some(KEYBOARD_LAYOUTS))
                );
                let area = Rect::new(0, 0, width, height);
                let mut buf = Buffer::empty(area);
                let mut hits = HitMap::default();
                draw_with_hits(area, &mut buf, &mut app, &mut hits);
                let mut text = String::new();
                for y in 0..height {
                    let row: String = (0..width).map(|x| buf[(x, y)].symbol()).collect();
                    assert_eq!(row.chars().count(), usize::from(width));
                    text.push_str(&row);
                    text.push('\n');
                }
                assert!(!text.contains('\x1b') && !text.contains("keyboard_"));
                for expected in [
                    lang.tr(
                        "Keyboard layouts and terminal key detection.",
                        "Раскладки клавиатуры и проверка клавиш терминала.",
                    ),
                    lang.tr("Keyboard layouts  [", "Раскладки клавиатуры  ["),
                    lang.tr("Custom Shift+digit symbols", "Свои символы Shift+цифр"),
                    lang.tr("Hide layout hint", "Скрыть подсказку раскладки"),
                ] {
                    assert!(text.contains(expected), "missing {expected}:\n{text}");
                }
                let y = height - 1;
                let row = text.lines().last().unwrap();
                assert_eq!(text.matches("Ctrl+S").count(), 1, "{text}");
                assert!(
                    row.contains(lang.tr("Ctrl+S: Save", "Ctrl+S: сохранить")),
                    "{text}"
                );
                assert!(row.ends_with(lang.tr("?: Help", "?: справка")));
                let x = row[..row.find("Ctrl+S").unwrap()].chars().count() as u16;
                assert_eq!(hits.hit(x, y), Some(HitTarget::SettingsAction(0)));
                if let Some(dir) = std::env::var_os("VIBE_TERMINAL_KEYS_CAPTURES") {
                    let path = std::path::PathBuf::from(dir).join(format!(
                        "terminal-keys-{locale}-{width}x{height}-{tier:?}.txt"
                    ));
                    std::fs::write(path, text).unwrap();
                }
            }
        }
    }
}

#[test]
fn keyboard_pages_use_ascii_frames_in_t0() {
    for lang in [UiLang::En, UiLang::Ru] {
        for (width, height) in [(80, 24), (120, 36)] {
            let schema = build_schema();
            let prefs = resolve(
                LayeredRaw::default(),
                &schema,
                toml::Table::new(),
                toml::Table::new(),
            );
            let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
            app.lang = lang;
            app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
            for page in [PAGE_KEYBOARD_SHORTCUTS, PAGE_KEYBOARD_TERMINAL_KEYS] {
                assert!(app.select_search_target(page, None));
                let area = Rect::new(0, 0, width, height);
                let mut buf = Buffer::empty(area);
                draw_with_hits(area, &mut buf, &mut app, &mut HitMap::default());
                let text: String = buf.content().iter().map(|cell| cell.symbol()).collect();
                assert!(text.contains(lang.tr("Pages", "Страницы")));
                assert_eq!(buf[(0, 1)].symbol(), "+");
                assert_eq!(buf[(width - 1, 1)].symbol(), "+");
                assert!(
                    !text
                        .chars()
                        .any(|c| ('─'..='╿').contains(&c) || "▾▸◆●○↑↓←→".contains(c)),
                    "{page}: {text}"
                );
            }
        }
    }
}

#[test]
fn compact_appearance_has_one_clickable_footer_and_ascii_swatches() {
    let schema = build_schema();
    let prefs = resolve(
        LayeredRaw::default(),
        &schema,
        toml::Table::new(),
        toml::Table::new(),
    );
    let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
    app.lang = UiLang::Ru;
    app.rebuild();
    assert!(app.select_search_target("vibe.prefs.appearance.palette", None));
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let area = Rect::new(0, 0, 64, 24);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    draw_with_hits(area, &mut buf, &mut app, &mut hits);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert_eq!(text.matches("Ctrl+S").count(), 1, "{text}");
    assert!(!text.contains(['…', '█']), "{text}");
    assert!(
        text.contains("Цветовая палитра") && text.contains("палитра  [сразу]"),
        "{text}"
    );
    let footer: String = (0..64).map(|x| buf[(x, 23)].symbol()).collect();
    assert!(footer.ends_with("?: справка"));
    for (label, id) in [("Ctrl+S: сохранить", 0), ("r: сброс", 4)] {
        let x = footer[..footer.find(label).unwrap()].chars().count() as u16;
        for col in x..x + label.chars().count() as u16 {
            assert_eq!(hits.hit(col, 23), Some(HitTarget::SettingsAction(id)));
        }
        assert!(app.mouse_action_key(id).is_some());
    }
}
