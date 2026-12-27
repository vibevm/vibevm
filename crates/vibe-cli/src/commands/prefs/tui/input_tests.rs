#![deny(unsafe_code)]
use super::*;
use crate::commands::prefs::tui::state::{PrefsApp, PrefsCtx};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use vibe_settings::loader::LayeredRaw;
use vibe_settings::resolver::resolve;
use vibe_settings::schema::{KeyMeta, KeyType, Schema, Scope};

fn schema() -> Schema {
    let mut s = Schema::new();
    s.register(
        KeyMeta::new("vibe.tree.palette", KeyType::String, Scope::User, "p")
            .unwrap()
            .with_default(toml::Value::String("rose-pine".into())),
    )
    .unwrap();
    s
}

fn app() -> PrefsApp {
    let prefs = resolve(
        LayeredRaw::default(),
        &schema(),
        toml::Table::new(),
        toml::Table::new(),
    );
    let mut a = PrefsApp::new(prefs, schema(), PrefsCtx::new(true));
    a.select_first();
    a
}

fn press(code: KeyCode) -> Event {
    Event::Key(KeyEvent {
        code,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Press,
        state: ratatui_crossterm::crossterm::event::KeyEventState::NONE,
    })
}

#[test]
fn down_then_enter_opens_a_leaf_page() {
    let mut app = app();
    // Row 0 is the Appearance group; row 1 is the Palette leaf.
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    let ev = press(KeyCode::Enter);
    let ctrl = handle(&ev, &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(app.open_page.is_some(), "Enter opened the leaf page");
}

#[test]
fn esc_at_the_tree_quits() {
    let mut app = app();
    let ctrl = handle(&press(KeyCode::Esc), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Quit));
}

#[test]
fn q_quits() {
    let mut app = app();
    let ctrl = handle(&press(KeyCode::Char('q')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Quit));
}

#[test]
fn space_toggles_a_group_fold() {
    let mut app = app();
    app.table.select(Some(0)); // Appearance group.
    let before = app.rows.len();
    let ctrl = handle(&press(KeyCode::Char(' ')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(app.rows.len() < before, "folding hid children");
}

#[test]
fn esc_on_an_open_page_closes_it() {
    let mut app = app();
    // Open the Palette leaf via Enter (builds the form — open_page + form are
    // set together by `open_selected`).
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    let _ = handle(&press(KeyCode::Enter), &mut app).unwrap();
    assert!(app.open_page.is_some());
    assert!(app.form.is_some(), "opening a page builds the form");
    // Esc closes the page (and drops the form).
    let ctrl = handle(&press(KeyCode::Esc), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(!app.form_focused, "Esc returned to the page tree");
}

#[test]
fn resize_repaints() {
    let mut app = app();
    let ctrl = handle(&Event::Resize(80, 24), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
}

#[test]
fn space_on_an_open_form_cycles_the_focused_selection() {
    // Open the Palette page (a closed-set string → Selection); Space cycles
    // the option; the form reads modified (PROP-041 §4 #form-per-type).
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    ); // Palette leaf.
    let _ = handle(&press(KeyCode::Enter), &mut app).unwrap();
    let form = app.form.as_ref().unwrap();
    let before = form
        .focused_field()
        .map(|f| f.control.current_value())
        .unwrap();
    // The palette starts at its default "rose-pine".
    assert_eq!(before, toml::Value::String("rose-pine".into()));
    // Space cycles to the next option.
    let ctrl = handle(&press(KeyCode::Char(' ')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    let form = app.form.as_ref().unwrap();
    let after = form
        .focused_field()
        .map(|f| f.control.current_value())
        .unwrap();
    assert_eq!(after, toml::Value::String("catppuccin-mocha".into()));
    assert!(form.is_modified(), "the edit marked the form modified");
}

#[test]
fn l_on_an_open_form_cycles_the_write_layer() {
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    let _ = handle(&press(KeyCode::Enter), &mut app).unwrap();
    let before = app.form.as_ref().unwrap().write_layer;
    let ctrl = handle(&press(KeyCode::Char('l')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    let after = app.form.as_ref().unwrap().write_layer;
    assert_ne!(before, after, "L cycled the write-layer");
}

// ── S3: provenance toggle + clear ───────────────────────────────────────

#[test]
fn question_mark_toggles_the_provenance_view() {
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    ); // Palette leaf.
    let _ = handle(&press(KeyCode::Enter), &mut app).unwrap();
    let form = app.form.as_ref().unwrap();
    assert!(!form.provenance_open, "provenance starts closed");
    // `?` opens it.
    let ctrl = handle(&press(KeyCode::Char('?')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(
        app.form.as_ref().unwrap().provenance_open,
        "provenance is open after ?"
    );
    // `?` again closes it.
    let ctrl = handle(&press(KeyCode::Char('?')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(
        !app.form.as_ref().unwrap().provenance_open,
        "provenance is closed after second ?"
    );
}

// ── S4: check-all-layers modal ──────────────────────────────────────────

#[test]
fn c_at_the_base_opens_the_lint_modal() {
    let mut app = app();
    assert!(app.lint.is_none());
    let ctrl = handle(&press(KeyCode::Char('c')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(app.lint.is_some(), "c opened the lint modal");
}

#[test]
fn c_on_an_open_form_also_opens_the_lint_modal() {
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    let _ = handle(&press(KeyCode::Enter), &mut app).unwrap();
    let ctrl = handle(&press(KeyCode::Char('c')), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(app.lint.is_some(), "c opened the lint modal from the form");
}

#[test]
fn esc_closes_the_lint_modal() {
    let mut app = app();
    app.open_lint();
    assert!(app.lint.is_some());
    let ctrl = handle(&press(KeyCode::Esc), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
    assert!(app.lint.is_none(), "Esc closed the lint modal");
}

#[test]
fn lint_modal_captures_arrow_keys_for_navigation() {
    let mut app = app();
    app.open_lint();
    // The lint modal has no entries (clean layers in the test env) — the
    // navigation is a clamped no-op but still returns Changed (repaint).
    let ctrl = handle(&press(KeyCode::Down), &mut app).unwrap();
    assert!(matches!(ctrl, Control::Changed));
}

#[test]
fn arrow_preview_and_unsaved_decisions_are_transactional() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let path = dir.path().join("settings.local.toml");
    app.bind_paths(
        dir.path().join("l1.toml"),
        dir.path().join("l2.toml"),
        path.clone(),
    );
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    app.open_selected();
    let drive = |a: &mut PrefsApp, code: KeyCode| handle(&press(code), a).unwrap();
    let _ = drive(&mut app, KeyCode::Right);
    assert_eq!(app.theme.palette_name(), "catppuccin-mocha");
    assert!(!path.exists());
    let _ = drive(&mut app, KeyCode::Left);
    assert_eq!(app.theme.palette_name(), "rose-pine");
    let _ = drive(&mut app, KeyCode::Right);
    let _ = drive(&mut app, KeyCode::Char('q'));
    assert_eq!(app.unsaved_choice(), Some(2));
    let _ = drive(&mut app, KeyCode::Enter);
    assert!(app.has_unsaved_changes());
    let _ = drive(&mut app, KeyCode::Esc);
    let _ = drive(&mut app, KeyCode::Up);
    let _ = drive(&mut app, KeyCode::Enter);
    assert!(!app.form_focused);
    assert_eq!(app.theme.palette_name(), "rose-pine");
    assert!(!path.exists());
    let _ = drive(&mut app, KeyCode::Tab);
    let _ = drive(&mut app, KeyCode::Right);
    let _ = drive(&mut app, KeyCode::Char('q'));
    let _ = drive(&mut app, KeyCode::Down);
    assert!(matches!(drive(&mut app, KeyCode::Enter), Control::Quit));
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("catppuccin-mocha")
    );
    assert_eq!(
        app.prefs
            .get("vibe.tree.palette")
            .and_then(toml::Value::as_str),
        Some("catppuccin-mocha")
    );
}
#[test]
fn lint_jump_cannot_hide_a_dirty_page() {
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    app.open_selected();
    let _ = handle(&press(KeyCode::Right), &mut app).unwrap();
    let _ = handle(&press(KeyCode::Char('c')), &mut app).unwrap();
    app.lint.as_mut().unwrap().entries = vec![super::super::lint::LintEntry {
        layer: vibe_settings::loader::Layer::L1,
        path: "vibe.ui.language".into(),
        kind: vibe_settings::schema::DiagnosticKind::WrongScope,
        message: String::new(),
    }];
    let _ = handle(&press(KeyCode::Enter), &mut app).unwrap();
    assert!(app.lint.is_none() && app.has_unsaved_changes());
    assert_eq!(
        app.open_page.as_deref(),
        Some("vibe.prefs.appearance.palette")
    );
    assert_eq!(app.flash.as_deref(), Some("Save or reset changes first"));
    let _ = handle(&press(KeyCode::Char('q')), &mut app).unwrap();
    assert_eq!(app.unsaved_choice(), Some(2));
}

#[test]
fn focused_text_keeps_printable_shortcuts() {
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    app.open_selected();
    app.form
        .as_mut()
        .unwrap()
        .focused_field_mut()
        .unwrap()
        .control = FieldControl::Text {
        field: crate::commands::tree::tui::ui::TextField::new(),
        kind: super::super::form::control::TextKind::String,
    };
    for open in [true, false] {
        let _ = handle(&press(KeyCode::F(6)), &mut app).unwrap();
        assert_eq!(app.form.as_ref().unwrap().provenance_open, open);
    }
    for c in "capq1234 /".chars() {
        let _ = handle(&press(KeyCode::Char(c)), &mut app).unwrap();
    }
    assert!(app.lint.is_none() && app.search.is_none() && app.captures_keys());
    assert_eq!(
        app.form
            .as_ref()
            .unwrap()
            .focused_field()
            .unwrap()
            .control
            .current_value()
            .as_str(),
        Some("capq1234 /")
    );
}

#[test]
fn provenance_shortcuts_toggle_on_non_text_fields() {
    let mut app = app();
    app.table.select(
        app.rows
            .iter()
            .position(|r| r.id == "vibe.prefs.appearance.palette"),
    );
    app.open_selected();
    for code in [KeyCode::Char('p'), KeyCode::F(6)] {
        for open in [true, false] {
            let _ = handle(&press(code), &mut app).unwrap();
            assert_eq!(app.form.as_ref().unwrap().provenance_open, open);
        }
    }
}
