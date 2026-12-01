//! Regression coverage for optional integer controls and rendering-tier drafts.
use super::control::{FieldControl, build_control};
use super::*;
use crate::commands::prefs::tui::state::{PrefsApp, PrefsCtx};
use crate::commands::tree::tui::theme::{Tier, tier::detect_tier};
use vibe_settings::loader::{LayeredRaw, load_layer};
use vibe_settings::resolver::{ResolvedPrefs, resolve};
use vibe_settings::schema::{KeyMeta, KeyType, Schema, Scope};

const TIER: &str = "vibe.tree.tier";
const PAGE: &str = "vibe.prefs.appearance.tier";

fn schema() -> Schema {
    let mut schema = Schema::new();
    schema
        .register(KeyMeta::new(TIER, KeyType::Int, Scope::User, "Rendering tier").unwrap())
        .unwrap();
    schema
}

fn prefs(schema: &Schema, value: Option<i64>) -> ResolvedPrefs {
    let l3 = value
        .map(|value| toml::from_str(&format!("vibe.tree.tier = {value}")).unwrap())
        .unwrap_or_default();
    resolve(
        LayeredRaw {
            l3,
            ..LayeredRaw::default()
        },
        schema,
        toml::Table::new(),
        toml::Table::new(),
    )
}

fn form(schema: &Schema, prefs: &ResolvedPrefs, dir: &Path) -> Form {
    let decl = PageDecl::new(PAGE, "Rendering tier", "Select a rendering tier").with_keys(&[TIER]);
    let mut form = default_body(
        &decl,
        &BodyCtx {
            prefs,
            schema,
            has_project: true,
        },
    )
    .form;
    form.paths = LayerPaths::new(
        dir.join("l1.toml"),
        dir.join("l2.toml"),
        dir.join("l3.toml"),
    );
    form
}

fn select(form: &mut Form, value: &str) {
    for _ in 0..5 {
        if form.fields[0].control.current_value().as_str() == Some(value) {
            return;
        }
        form.fields[0].control.activate();
    }
    panic!("tier option {value} missing");
}

#[test]
fn unset_tier_opens_as_auto_without_diagnostics_or_modification() {
    let schema = schema();
    let dir = tempfile::tempdir().unwrap();
    let form = form(&schema, &prefs(&schema, None), dir.path());
    assert_eq!(
        form.fields[0].control.current_value().as_str(),
        Some("auto")
    );
    let FieldControl::Selection(selection) = &form.fields[0].control else {
        panic!("tier must be a selection");
    };
    assert_eq!(selection.options(), &["auto", "0", "1", "2", "3"]);
    assert!(form.diagnostics().is_empty());
    assert!(!form.is_modified());
}

#[test]
fn tier_save_writes_integer_and_auto_removes_only_the_target_key() {
    let schema = schema();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("l3.toml");
    std::fs::write(&path, "[vibe.tree]\nmode = 'all'\n").unwrap();
    let mut form = form(&schema, &prefs(&schema, None), dir.path());
    select(&mut form, "2");
    form.apply(&schema).unwrap();
    let table = load_layer(&path).unwrap();
    assert_eq!(table["vibe"]["tree"]["tier"].as_integer(), Some(2));
    assert_eq!(table["vibe"]["tree"]["mode"].as_str(), Some("all"));
    assert!(!form.is_modified());
    select(&mut form, "auto");
    form.apply(&schema).unwrap();
    let table = load_layer(&path).unwrap();
    assert!(table["vibe"]["tree"].get("tier").is_none());
    assert_eq!(table["vibe"]["tree"]["mode"].as_str(), Some("all"));
    assert!(!form.is_modified());
}

#[test]
fn resolved_tiers_start_clean_and_reset_and_clear_restore_auto() {
    let schema = schema();
    let dir = tempfile::tempdir().unwrap();
    for value in 0..=3 {
        let resolved = prefs(&schema, Some(value));
        let mut form = form(&schema, &resolved, dir.path());
        assert_eq!(
            form.fields[0].control.current_value().as_str(),
            Some(value.to_string().as_str())
        );
        assert!(!form.is_modified());
        form.reset(&prefs(&schema, None));
        assert_eq!(
            form.fields[0].control.current_value().as_str(),
            Some("auto")
        );
        assert!(!form.is_modified());
        form.reset(&resolved);
        form.clear_focused(&schema, &resolved).unwrap();
        assert_eq!(
            form.fields[0].control.current_value().as_str(),
            Some("auto")
        );
        assert!(form.diagnostics().is_empty());
        assert!(!form.is_modified());
    }
}

#[test]
fn tier_draft_previews_every_tier_and_auto_ignores_saved_override() {
    let schema = schema();
    let mut app = PrefsApp::new(prefs(&schema, Some(1)), schema, PrefsCtx::new(true));
    app.open_page_focused(PAGE, TIER);
    for (value, tier) in [
        ("0", Tier::T0),
        ("1", Tier::T1),
        ("2", Tier::T2),
        ("3", Tier::T3),
    ] {
        select(app.form.as_mut().unwrap(), value);
        app.refresh_appearance();
        assert_eq!(app.theme.tier(), tier);
    }
    select(app.form.as_mut().unwrap(), "auto");
    app.refresh_appearance();
    let colorterm = std::env::var("COLORTERM").ok();
    let term = std::env::var("TERM").ok();
    assert_eq!(
        app.theme.tier(),
        detect_tier(colorterm.as_deref(), term.as_deref())
    );
}

#[test]
fn absent_optional_integer_only_blocks_invalid_edits() {
    let meta = KeyMeta::new(
        "vibe.tree.count",
        KeyType::Int,
        Scope::User,
        "Optional count",
    )
    .unwrap();
    let control = build_control(&meta, None);
    let mut form = Form::for_test(
        "Optional integer",
        vec![FormField {
            key: meta.path.clone(),
            meta,
            baseline: control.current_value(),
            control,
        }],
        Layer::L3,
        LayerPaths::new("l1.toml".into(), "l2.toml".into(), "l3.toml".into()),
    );
    assert!(form.diagnostics().is_empty());
    assert!(!form.is_modified());
    let FieldControl::Text { field, .. } = &mut form.fields[0].control else {
        panic!("optional integers remain text fields");
    };
    field.type_char('x');
    assert!(form.has_blocking_error());
    let FieldControl::Text { field, .. } = &mut form.fields[0].control else {
        unreachable!();
    };
    field.backspace();
    field.type_char('2');
    assert!(!form.has_blocking_error());
}
