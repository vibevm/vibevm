use super::*;
use crate::commands::workspace_tui::tui_store::{
    TuiStoreLayout,
    contrib::{AreaPublishDefaults, ContribStore, DEFAULT_AREA_ID, MessageMode},
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn settings() -> PublishSettings {
    PublishSettings {
        targets: vec![PublishTarget::Spot {
            alias: "releases".into(),
        }],
        ..Default::default()
    }
}
fn editor() -> SettingsEditor {
    SettingsEditor::new(settings(), PathBuf::from("/workspace"), vec![])
}

#[test]
fn independent_multiple_targets_and_configured_git() {
    let mut editor = editor();
    editor.target_kind = 1;
    editor.target_value = "/registries/local".into();
    editor.add_target();
    editor.target_kind = 2;
    editor.target_value = "origin".into();
    editor.add_target();
    assert!(editor.error.is_some());
    editor.suggestions.push(PublishTarget::Git {
        alias: "origin".into(),
    });
    editor.add_target();
    let saved = editor.validate().unwrap();
    assert_eq!(saved.targets.len(), 3);
    assert_eq!(saved.min_ms, 1500);
    assert_eq!(saved.max_ms, 3500);
}

#[test]
fn suggestions_are_optional_defaults_not_target_restrictions() {
    let mut editor = SettingsEditor::new(
        PublishSettings::default(),
        PathBuf::from("/work"),
        vec![PublishTarget::Spot {
            alias: "cached".into(),
        }],
    );
    assert!(editor.settings.targets.is_empty());
    editor.target_value = "independent".into();
    editor.add_target();
    assert_eq!(editor.validate().unwrap().targets.len(), 1);
}

#[test]
fn inline_captions_never_enter_persistent_settings() {
    let mut editor = editor().with_inline_text("password=private\ntoken=12345678".into());
    let SettingsEvent::Save(draft) = editor.submit() else {
        panic!("expected Save")
    };
    assert!(draft.inline_text.contains("private"));
    let serialized = toml::to_string(&draft.settings).unwrap();
    assert!(!serialized.contains("private"));
    assert!(!serialized.contains("12345678"));
    let restored: PublishSettings = toml::from_str(&serialized).unwrap();
    let reopened = SettingsEditor::new(restored, PathBuf::from("/work"), vec![])
        .with_inline_text(draft.inline_text);
    assert!(reopened.caption.inline.contains("private"));
}

#[test]
fn switching_source_preserves_both_buffers_and_file_reference_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("caption.md"), "caption").unwrap();
    let mut editor =
        SettingsEditor::new(settings(), dir.path().into(), vec![]).with_inline_text("draft".into());
    editor.caption.file = "caption.md".into();
    editor.focus = 9;
    editor.handle(key(KeyCode::Right), UiLang::En);
    assert_eq!(editor.caption.mode, MessageMode::File);
    editor.handle(key(KeyCode::Left), UiLang::En);
    assert_eq!(editor.caption.inline, "draft");
    assert_eq!(editor.caption.file, "caption.md");
    let prefs = editor.validate().unwrap();
    let reopened = SettingsEditor::new(
        toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap(),
        dir.path().into(),
        vec![],
    );
    assert_eq!(reopened.caption.file, "caption.md");
}

#[test]
fn source_validation_and_delay_delete_constraints() {
    let mut editor = editor();
    editor.settings.delete_old = true;
    assert!(editor.validate().is_err());
    editor.settings.replace = true;
    editor.min_ms = "4000".into();
    assert!(editor.validate().is_err());
    editor.max_ms = "5000".into();
    assert!(editor.validate().is_ok());
    editor.settings.image = "https://example.test/secret".into();
    assert!(editor.validate().is_err());
    editor.settings.image.clear();
    editor.caption.mode = MessageMode::File;
    editor.caption.file = "missing.md".into();
    assert!(editor.validate().is_err());
}

#[test]
fn sanitization_runs_at_store_boundary_without_plaintext_caption() {
    let dir = tempfile::tempdir().unwrap();
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    let mut store = ContribStore::default();
    let mut prefs = settings();
    prefs.targets.push(PublishTarget::Local {
        path: "https://user:password@host".into(),
    });
    prefs.image = "token=12345".into();
    prefs.message_file = "caption.md".into();
    prefs.min_ms = 900_000;
    prefs.max_ms = 1;
    store.area_publish_defaults.push(AreaPublishDefaults {
        area_id: DEFAULT_AREA_ID.into(),
        settings: prefs,
    });
    store.save(&layout).unwrap();
    let loaded = ContribStore::load(&layout);
    let clean = &loaded.area_publish_defaults[0].settings;
    assert_eq!(clean.targets.len(), 1);
    assert!(clean.image.is_empty());
    assert_eq!(clean.message_file, "caption.md");
    assert_eq!((clean.min_ms, clean.max_ms), (60_000, 60_000));
    let bytes = std::fs::read_to_string(layout.contrib_file()).unwrap();
    assert!(!bytes.contains("password"));
    assert!(!bytes.contains("token="));
}

#[test]
fn telegram_editor_owns_escape_and_ctrl_s_without_closing_form() {
    let mut editor = editor();
    editor.focus = 9;
    editor.handle(key(KeyCode::Enter), UiLang::En);
    assert!(editor.caption.editing());
    editor.handle(key(KeyCode::Char('x')), UiLang::En);
    assert!(matches!(
        editor.handle(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            UiLang::En
        ),
        SettingsEvent::Keep
    ));
    assert_eq!(editor.caption.inline, "x");
    assert!(!editor.caption.editing());
    assert!(matches!(
        editor.handle(key(KeyCode::Esc), UiLang::En),
        SettingsEvent::Cancel
    ));
}

#[test]
fn only_explicit_ok_saves_and_cancel_is_focusable() {
    let mut editor = editor();
    for focus in [0, 1, 4, 5, 6, 7, 8, 10, 11] {
        editor.focus = focus;
        assert!(matches!(
            editor.handle(key(KeyCode::Enter), UiLang::En),
            SettingsEvent::Keep
        ));
    }
    editor.settings.delete_old = false;
    assert!(matches!(
        editor.handle(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            UiLang::En
        ),
        SettingsEvent::Keep
    ));
    editor.focus = 12;
    assert!(matches!(
        editor.handle(key(KeyCode::Enter), UiLang::En),
        SettingsEvent::Save(_)
    ));
    editor.focus = 13;
    assert!(matches!(
        editor.handle(key(KeyCode::Enter), UiLang::En),
        SettingsEvent::Cancel
    ));
}

#[test]
fn draw_is_pure_even_with_a_cover_path() {
    let mut editor = editor();
    editor.settings.image = "missing.png".into();
    let area = Rect::new(0, 0, 100, 28);
    let mut buf = Buffer::empty(area);
    // Theme's default construction is shared with the workspace shell.
    let theme = Theme::default();
    editor.draw(area, &mut buf, &theme, UiLang::En);
    assert_eq!(editor.settings.image, "missing.png");
}
