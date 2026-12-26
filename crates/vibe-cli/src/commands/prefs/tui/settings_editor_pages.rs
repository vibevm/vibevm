#![deny(unsafe_code)]
use super::{PageDecl, default_body};
use crate::commands::tree::tui::settings::page_prefs::*;

/// Returns false for ordinary form fields handled by the generic layer writer.
pub(in crate::commands) fn save_editor(
    path: &std::path::Path,
    key: &str,
    value: toml::Value,
) -> anyhow::Result<bool> {
    save_editor_layer(path, vibe_settings::loader::Layer::L1, key, value)
}
pub(in crate::commands) fn save_editor_layer(
    path: &std::path::Path,
    layer: vibe_settings::loader::Layer,
    key: &str,
    value: toml::Value,
) -> anyhow::Result<bool> {
    use crate::commands::tree::tui::settings::editor_migration;
    use vibe_settings::agents::{Writer, save_setting};
    if !key.starts_with("agents.editor.") {
        return Ok(false);
    }
    if layer == vibe_settings::loader::Layer::L1
        && editor_migration::needs_compat(path, key, &value)?
    {
        editor_migration::write_compat(path, key, value)?;
    } else {
        save_setting(path, layer, Writer::InteractiveTui, key, value)?;
    }
    Ok(true)
}
pub(super) const GROUP: &str = "vibe.prefs.editor";
pub(super) const PAGE: &str = "vibe.prefs.editor.appearance";
pub(super) fn appearance() -> PageDecl {
    PageDecl::new(PAGE, "Editor appearance", "")
        .with_parent(GROUP)
        .with_weight(10)
        .with_keys(&[
            "vibe.editor.shell.ribbon",
            "vibe.editor.shell.ruler",
            "vibe.editor.shell.status-bar",
            "vibe.editor.shell.keytips",
            "vibe.editor.shell.icons",
            "vibe.editor.shell.ambiguous-width",
            "vibe.editor.shell.macos-option-as-alt",
            "vibe.editor.column-width",
            PAGE_PADDING_LEFT,
            PAGE_PADDING_RIGHT,
            PAGE_PADDING_TOP,
            PAGE_PADDING_BOTTOM,
            PAGE_HEADING_RHYTHM,
            PAGE_PARAGRAPH_SPACING,
            PAGE_SCROLL_OFF,
            PAGE_SCROLL_OFF_H,
            PAGE_SOFT_WRAP,
            PAGE_SPECIAL_CHARS,
            PAGE_COMPACT,
            PAGE_SIZE_LOCK,
            PAGE_CODE_WIDTH,
        ])
        .with_body(|decl, ctx| {
            let mut body = default_body(decl, ctx);
            body.form.write_layer = vibe_settings::loader::Layer::L1;
            body.form.add_preset();
            body
        })
}

#[test]
fn editor_appearance_presets_are_derived_and_atomic() {
    use super::super::{
        form::{LayerPaths, render::render_with_lang},
        state::{PrefsApp, PrefsCtx},
    };
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::{settings::build_schema, theme::Theme},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use vibe_settings::{loader::LayeredRaw, resolver::resolve};
    let schema = build_schema();
    let prefs = resolve(
        LayeredRaw::default(),
        &schema,
        Default::default(),
        Default::default(),
    );
    let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
    app.open_page_focused(PAGE, "");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("user.toml");
    app.form.as_mut().unwrap().paths = LayerPaths::new(
        file.clone(),
        dir.path().join("project"),
        dir.path().join("local"),
    );
    assert!(!app.form.as_ref().unwrap().is_modified());
    for (i, preset) in [
        (1, AppearancePreset::Minimum),
        (2, AppearancePreset::Keyboard),
        (0, AppearancePreset::Word),
    ] {
        assert!(app.mouse_field(0, Some(i)));
        let form = app.form.as_mut().unwrap();
        let (a, b, c, d) = preset.apply_values();
        for (f, val) in form.fields[1..5]
            .iter()
            .zip([a.label(), b.label(), c.label(), d.label()])
        {
            assert_eq!(f.control.current_value().as_str(), Some(val));
        }
        form.apply(&app.schema).unwrap();
        assert!(!form.is_modified());
        assert!(!std::fs::read_to_string(&file).unwrap().contains("preset"));
        let saved = form.reload(&app.schema).unwrap();
        assert_eq!(
            AppearancePreset::from_shell_prefs(&read_page_prefs(&saved).shell),
            preset
        );
    }
    app.form_focused = true;
    use ratatui_crossterm::crossterm::event::{Event, KeyCode};
    for (code, expected) in [(KeyCode::Left, "Keyboard"), (KeyCode::Right, "Word")] {
        let _ = super::super::input::handle(&Event::Key(code.into()), &mut app).unwrap();
        assert_eq!(
            app.form.as_ref().unwrap().fields[0]
                .control
                .current_value()
                .as_str(),
            Some(expected)
        );
    }
    assert!(app.mouse_field(1, Some(3)));
    let form = app.form.as_mut().unwrap();
    assert_eq!(
        form.fields[0].control.current_value().as_str(),
        Some("Custom")
    );
    let area = Rect::new(0, 0, 120, 160);
    let mut buf = Buffer::empty(area);
    render_with_lang(
        area,
        &mut buf,
        form,
        &app.prefs,
        &Theme::default(),
        UiLang::Ru,
    );
    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
    for s in [
        "Набор оформления",
        "Свой",
        "Минимум",
        "Клавиатура",
        "Лист и текст",
        "Ритм заголовков",
        "при входе",
        "только вкладки",
        "как в Word",
        "важные",
    ] {
        assert!(text.contains(s), "{s}");
    }
    form.reset(&app.prefs);
    assert_eq!(
        form.fields[0].control.current_value().as_str(),
        Some("Word")
    );
    assert!(!form.is_modified());
}
