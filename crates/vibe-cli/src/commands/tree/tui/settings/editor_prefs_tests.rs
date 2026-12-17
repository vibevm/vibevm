use tempfile::tempdir;
use vibe_settings::{loader::load_all, resolver};

use super::{
    EDITOR_MINIMAP_STYLE, EDITOR_MINIMAP_VISIBLE, EDITOR_MINIMAP_WIDTH, EDITOR_PREFER_EXTERNAL,
    MinimapStylePref, MinimapWidthPref, read_editor_prefs, set_editor_pref_key,
};
use crate::commands::{
    prefs::{
        LayerPaths,
        tui::form::control::{FieldControl, build_control},
    },
    tree::tui::settings::build_schema,
};

#[test]
fn editor_prefs_defaults_round_trip_and_expose_radio_options() {
    let dir = tempdir().expect("tempdir");
    let paths = LayerPaths {
        l1: dir.path().join("settings.toml"),
        l2: dir.path().join("project-settings.toml"),
        l3: dir.path().join("local-settings.toml"),
    };
    let schema = build_schema();
    let raw = load_all(&paths.l1, &paths.l2, &paths.l3).expect("load");
    let resolved = resolver::resolve(raw, &schema, toml::Table::new(), toml::Table::new());
    let defaults = read_editor_prefs(&resolved);
    assert_eq!(defaults.minimap_style, MinimapStylePref::Braille);
    assert_eq!(defaults.minimap_width, MinimapWidthPref::Normal);
    assert!(defaults.minimap_visible);
    assert!(!defaults.prefer_external);

    set_editor_pref_key(&paths, EDITOR_MINIMAP_STYLE, "half-block".into()).expect("style");
    set_editor_pref_key(&paths, EDITOR_MINIMAP_WIDTH, "wide".into()).expect("width");
    set_editor_pref_key(&paths, EDITOR_MINIMAP_VISIBLE, false.into()).expect("visible");
    set_editor_pref_key(&paths, EDITOR_PREFER_EXTERNAL, true.into()).expect("external");

    let reloaded_raw = load_all(&paths.l1, &paths.l2, &paths.l3).expect("reload");
    let reloaded = resolver::resolve(
        reloaded_raw,
        &schema,
        toml::Table::new(),
        toml::Table::new(),
    );
    let prefs = read_editor_prefs(&reloaded);
    assert_eq!(prefs.minimap_style, MinimapStylePref::HalfBlock);
    assert_eq!(prefs.minimap_width, MinimapWidthPref::Wide);
    assert!(!prefs.minimap_visible);
    assert!(prefs.prefer_external);

    let style_meta = schema.get(EDITOR_MINIMAP_STYLE).expect("style meta");
    let FieldControl::Selection(style_sel) = build_control(style_meta, None) else {
        panic!("expected radio selection for minimap-style");
    };
    assert_eq!(
        style_sel.options(),
        &MinimapStylePref::OPTIONS
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
    );

    let width_meta = schema.get(EDITOR_MINIMAP_WIDTH).expect("width meta");
    let FieldControl::Selection(width_sel) = build_control(width_meta, None) else {
        panic!("expected radio selection for minimap-width");
    };
    assert_eq!(
        width_sel.options(),
        &MinimapWidthPref::OPTIONS
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
    );
}
