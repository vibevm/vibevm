#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use vibe_settings::{loader::LayeredRaw, resolver::resolve};

use crate::commands::prefs::tui::{
    form::render::render_with_hits,
    input,
    settings::{GROUP_APPEARANCE, builtin_registry},
    state::{PrefsApp, PrefsCtx},
};
use crate::commands::tree::tui::{
    settings::{KEY_PALETTE, KEY_SYNTAX_THEME, build_schema},
    theme::{PaletteName, SyntaxTheme, Tier},
    ui::hit_map::{HitMap, HitTarget},
};

fn build_app() -> PrefsApp {
    let schema = build_schema();
    let prefs = resolve(
        LayeredRaw::default(),
        &schema,
        toml::Table::new(),
        toml::Table::new(),
    );
    PrefsApp::new(prefs, schema, PrefsCtx::new(true))
}

fn buffer_text(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn syntax_highlighting_page_is_registered_after_palette_with_ten_radios_and_six_line_preview() {
    let reg = builtin_registry();
    let roots = reg.tree(true);
    let appearance = roots.iter().find(|n| n.id == GROUP_APPEARANCE).unwrap();
    let ids: Vec<&str> = appearance.children.iter().map(|c| c.id.as_str()).collect();
    let palette_pos = ids
        .iter()
        .position(|&id| id == "vibe.prefs.appearance.palette")
        .unwrap();
    let syntax_pos = ids
        .iter()
        .position(|&id| id == "vibe.prefs.appearance.syntax-highlighting")
        .expect("syntax-highlighting page registered under Appearance");
    assert!(palette_pos < syntax_pos);
    assert!(roots.iter().any(|n| {
        n.id == super::settings::GENERAL
            && n.children
                .iter()
                .any(|c| c.id == "vibe.prefs.appearance.tier")
    }));
    let mut app = build_app();
    app.open_page_focused(
        "vibe.prefs.appearance.syntax-highlighting",
        KEY_SYNTAX_THEME,
    );
    assert_eq!(app.theme.syntax_theme(), SyntaxTheme::FlatVibrant);

    let area = Rect::new(0, 0, 80, 32);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    let form = app.form.as_ref().unwrap();
    render_with_hits(
        area, &mut buf, form, &app.prefs, &app.theme, app.lang, &mut hits,
    );
    let text = buffer_text(&buf);
    assert!(text.contains("Flat Vibrant"));
    assert!(text.contains("Super Vibrant"));
    assert!(text.contains("Match with UI"));
    // Six-line pre-tokenized Rust preview present without spawning a parser.
    assert!(text.contains("fn ") && text.contains("#["));
    let has_match_hit = (0..area.height)
        .any(|y| (0..area.width).any(|x| hits.hit(x, y) == Some(HitTarget::SettingsAction(3))));
    assert!(
        has_match_hit,
        "Match with UI button must be clickable when enabled"
    );

    // Up/Down steps directly through the 10 syntax options and updates draft preview live.
    app.form_focused = true;
    input::handle(
        &Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
        &mut app,
    )
    .unwrap();
    assert_eq!(app.theme.syntax_theme(), SyntaxTheme::SuperVibrant);
    assert!(app.has_unsaved_changes());
}

#[test]
fn match_buttons_are_one_shot_disabled_when_matched_and_never_couple_subsequent_edits() {
    let mut app = build_app();
    // Default UI is Misanthropic Dark, default syntax is Flat Vibrant -> Match with UI enabled.
    app.open_page_focused(
        "vibe.prefs.appearance.syntax-highlighting",
        KEY_SYNTAX_THEME,
    );
    app.form_focused = true;
    input::handle(
        &Event::Key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE)),
        &mut app,
    )
    .unwrap();
    assert_eq!(
        app.theme.syntax_theme(),
        SyntaxTheme::Calm(PaletteName::MisanthropicDark)
    );
    assert!(app.has_unsaved_changes());

    // Once matched, Match with UI is disabled (no HitTarget::SettingsAction(3)).
    let area = Rect::new(0, 0, 80, 32);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    let form = app.form.as_ref().unwrap();
    render_with_hits(
        area, &mut buf, form, &app.prefs, &app.theme, app.lang, &mut hits,
    );
    let has_match_hit = (0..area.height)
        .any(|y| (0..area.width).any(|x| hits.hit(x, y) == Some(HitTarget::SettingsAction(3))));
    assert!(
        !has_match_hit,
        "Match with UI must be disabled when syntax already matches UI"
    );

    // Palette page: Match with syntax highlighting sets palette to Misanthropic Dark for Flat Vibrant.
    let mut app2 = build_app();
    app2.open_page_focused("vibe.prefs.appearance.palette", KEY_PALETTE);
    app2.form_focused = true;
    // Move to a different palette (not Misanthropic Dark) first.
    input::handle(
        &Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
        &mut app2,
    )
    .unwrap();
    let stepped = app2.theme.palette_name().to_owned();
    assert_ne!(stepped, PaletteName::MisanthropicDark.label());
    let area2 = Rect::new(0, 0, 80, 32);
    let mut buf2 = Buffer::empty(area2);
    let mut hits2 = HitMap::default();
    render_with_hits(
        area2,
        &mut buf2,
        app2.form.as_ref().unwrap(),
        &app2.prefs,
        &app2.theme,
        app2.lang,
        &mut hits2,
    );
    assert!(buffer_text(&buf2).contains("Match with syntax highlighting"));
    // Trigger Match with syntax highlighting via 'm'.
    input::handle(
        &Event::Key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE)),
        &mut app2,
    )
    .unwrap();
    assert_eq!(
        app2.theme.palette_name(),
        PaletteName::MisanthropicDark.label()
    );
    assert_eq!(app2.theme.syntax_theme(), SyntaxTheme::FlatVibrant);

    // T0 renders without panicking and keeps labels readable.
    let t0 = crate::commands::tree::tui::theme::Theme::new_with_syntax(
        PaletteName::MisanthropicDark,
        SyntaxTheme::FlatVibrant,
        Tier::T0,
    );
    let mut buf_t0 = Buffer::empty(Rect::new(0, 0, 80, 24));
    let mut hits_t0 = HitMap::default();
    render_with_hits(
        Rect::new(0, 0, 80, 24),
        &mut buf_t0,
        app2.form.as_ref().unwrap(),
        &app2.prefs,
        &t0,
        app2.lang,
        &mut hits_t0,
    );
    assert!(buffer_text(&buf_t0).contains("Match with syntax highlighting"));
}
