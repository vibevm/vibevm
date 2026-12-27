#![deny(unsafe_code)]

use super::super::control::{FieldControl, build_control};
use super::*;
use std::fs;
use tempfile::tempdir;
use vibe_settings::cli::PrefsError;
use vibe_settings::loader::{Layer, LayeredRaw};
use vibe_settings::resolver::resolve;
use vibe_settings::schema::{KeyMeta, KeyType, Scope};

use super::super::LayerPaths;

/// A schema with a Bool key (Scope::User) + an Int key (Scope::User) + a
/// String key (Scope::Machine — the scope-forbidden fixture; declared here
/// because the library gate is schema-driven and production fields derive
/// their metas from the schema, so the two always agree).
fn schema() -> Schema {
    let mut s = Schema::new();
    s.register(
        KeyMeta::new("vibe.tree.flag", KeyType::Bool, Scope::User, "a flag")
            .unwrap()
            .with_default(toml::Value::Boolean(true)),
    )
    .unwrap();
    s.register(
        KeyMeta::new("vibe.tree.count", KeyType::Int, Scope::User, "tier")
            .unwrap()
            .with_default(toml::Value::Integer(3)),
    )
    .unwrap();
    s.register(
        KeyMeta::new(
            "vibe.tree.machine_path",
            KeyType::String,
            Scope::Machine,
            "a machine path",
        )
        .unwrap(),
    )
    .unwrap();
    s
}

fn prefs() -> ResolvedPrefs {
    resolve(
        LayeredRaw::default(),
        &schema(),
        toml::Table::new(),
        toml::Table::new(),
    )
}

fn paths(dir: &tempfile::TempDir) -> LayerPaths {
    LayerPaths::new(
        dir.path().join("l1.toml"),
        dir.path().join("l2.toml"),
        dir.path().join("settings.local.toml"),
    )
}

/// A field built from a meta + resolved value (test helper).
fn field(
    key: &str,
    ty: KeyType,
    scope: Scope,
    resolved: Option<&toml::Value>,
) -> super::super::FormField {
    let meta = KeyMeta::new(key, ty, scope, "a test setting")
        .unwrap()
        .with_default(resolved.cloned().unwrap_or(toml::Value::Boolean(false)));
    let baseline = resolved
        .cloned()
        .or_else(|| meta.default.clone())
        .unwrap_or_else(|| toml::Value::String(String::new()));
    let control = build_control(&meta, resolved);
    super::super::FormField {
        key: key.to_owned(),
        meta,
        control,
        baseline,
    }
}

#[test]
fn is_modified_is_false_initially_true_after_an_edit() {
    let dir = tempdir().unwrap();
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.flag",
            KeyType::Bool,
            Scope::User,
            Some(&toml::Value::Boolean(true)),
        )],
        Layer::L3,
        paths(&dir),
    );
    assert!(!form.is_modified(), "not modified at build");
    if let FieldControl::Toggle(b) = &mut form.fields[0].control {
        *b = false;
    }
    assert!(form.is_modified(), "modified after an edit");
}

#[test]
fn apply_writes_through_persist_to_the_chosen_layer() {
    let dir = tempdir().unwrap();
    let l3 = dir.path().join("settings.local.toml");
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.flag",
            KeyType::Bool,
            Scope::User,
            Some(&toml::Value::Boolean(true)),
        )],
        Layer::L3,
        paths(&dir),
    );
    if let FieldControl::Toggle(b) = &mut form.fields[0].control {
        *b = false;
    }
    assert!(form.is_modified());
    form.apply(&schema()).unwrap();
    let written = fs::read_to_string(&l3).unwrap();
    assert!(written.contains("flag = false"), "L3 carries: {written}");
    assert!(written.contains("L3"), "role-marker present");
    assert!(!form.is_modified(), "baseline updated post-apply");
}

#[test]
fn apply_is_a_noop_when_not_modified() {
    let dir = tempdir().unwrap();
    let l3 = dir.path().join("settings.local.toml");
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.flag",
            KeyType::Bool,
            Scope::User,
            Some(&toml::Value::Boolean(true)),
        )],
        Layer::L3,
        paths(&dir),
    );
    form.apply(&schema()).unwrap();
    assert!(!l3.exists(), "no no-op write");
}

#[test]
fn apply_refuses_a_scope_forbidden_layer_citing_section_7() {
    let dir = tempdir().unwrap();
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.machine_path",
            KeyType::String,
            Scope::Machine,
            Some(&toml::Value::String("/usr/bin".into())),
        )],
        Layer::L3,
        paths(&dir),
    );
    if let FieldControl::Text { field, .. } = &mut form.fields[0].control {
        field.type_char('!');
    }
    let err = form.apply(&schema()).unwrap_err();
    let msg = err.to_string();
    match err {
        ApplyError::ScopeForbidden { key, scope, layer } => {
            assert_eq!(key, "vibe.tree.machine_path");
            assert_eq!(scope, "machine");
            assert_eq!(layer, "L3");
        }
        other => panic!("expected ScopeForbidden, got {other:?}"),
    }
    assert!(msg.contains("scope-matrix"), "cites the REQ: {msg}");
}

#[test]
fn apply_scope_refusal_is_the_librarys_refusal() {
    // The form's gate IS the library's gate: for the same key/layer the
    // CLI `prefs set` refuses (`run_prefs(Set)` → `PrefsError::WrongLayer`),
    // apply refuses with the same key/scope/layer data — the lock that
    // keeps the TUI from re-growing its own scope check.
    let dir = tempdir().unwrap();
    let schema = schema();
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.machine_path",
            KeyType::String,
            Scope::Machine,
            Some(&toml::Value::String("/usr/bin".into())),
        )],
        Layer::L3,
        paths(&dir),
    );
    if let FieldControl::Text { field, .. } = &mut form.fields[0].control {
        field.type_char('!');
    }
    let form_err = match form.apply(&schema).unwrap_err() {
        ApplyError::ScopeForbidden { key, scope, layer } => (key, scope, layer),
        other => panic!("expected ScopeForbidden, got {other:?}"),
    };
    let cli_err = match vibe_settings::cli::run_prefs(
        vibe_settings::cli::PrefsOp::Set {
            key: "vibe.tree.machine_path",
            value: toml::Value::String("/usr/bin!".into()),
            layer: Layer::L3,
        },
        &schema,
        &LayeredRaw::default(),
        &toml::Table::new(),
        &toml::Table::new(),
    )
    .unwrap_err()
    {
        PrefsError::WrongLayer {
            key, scope, layer, ..
        } => (key, scope, layer.label().to_owned()),
    };
    assert_eq!(form_err, cli_err);
}

#[test]
fn apply_refuses_an_invalid_int_value() {
    let dir = tempdir().unwrap();
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.count",
            KeyType::Int,
            Scope::User,
            Some(&toml::Value::Integer(3)),
        )],
        Layer::L3,
        paths(&dir),
    );
    if let FieldControl::Text { field, .. } = &mut form.fields[0].control {
        field.backspace();
        field.type_char('x');
    }
    let err = form.apply(&schema()).unwrap_err();
    assert!(matches!(err, ApplyError::InvalidValue { .. }));
    assert!(err.to_string().contains("vibe.tree.count"));
}

#[test]
fn reset_reverts_edits_to_the_resolved_values() {
    let prefs = prefs();
    let dir = tempdir().unwrap();
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.flag",
            KeyType::Bool,
            Scope::User,
            Some(&toml::Value::Boolean(true)),
        )],
        Layer::L3,
        paths(&dir),
    );
    if let FieldControl::Toggle(b) = &mut form.fields[0].control {
        *b = false;
    }
    assert!(form.is_modified());
    form.reset(&prefs);
    assert!(!form.is_modified(), "reset reverted the edit");
    assert!(matches!(form.fields[0].control, FieldControl::Toggle(true)));
}

#[test]
fn closed_set_selection_resets_to_the_resolved_choice() {
    let dir = tempdir().unwrap();
    let mut s = Schema::new();
    s.register(
        KeyMeta::new("vibe.tree.mode", KeyType::String, Scope::User, "mode")
            .unwrap()
            .with_default(toml::Value::String("all".into())),
    )
    .unwrap();
    let prefs = resolve(
        LayeredRaw::default(),
        &s,
        toml::Table::new(),
        toml::Table::new(),
    );
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.mode",
            KeyType::String,
            Scope::User,
            Some(&toml::Value::String("all".into())),
        )],
        Layer::L3,
        paths(&dir),
    );
    form.fields[0].control.activate();
    assert_eq!(
        form.fields[0].control.current_value(),
        toml::Value::String("sub-tables".into())
    );
    assert!(form.is_modified());
    form.reset(&prefs);
    assert_eq!(
        form.fields[0].control.current_value(),
        toml::Value::String("all".into()),
        "reset restored 'all'"
    );
    assert!(!form.is_modified());
}

#[test]
fn l1_diff_drops_a_key_set_back_to_its_default() {
    let dir = tempdir().unwrap();
    let l1 = dir.path().join("l1.toml");
    fs::write(&l1, "# L1 — user.\n[vibe.tree]\nflag = false\n").unwrap();
    let mut form = Form::for_test(
        "a page",
        vec![field(
            "vibe.tree.flag",
            KeyType::Bool,
            Scope::User,
            Some(&toml::Value::Boolean(false)),
        )],
        Layer::L1,
        paths(&dir),
    );
    if let FieldControl::Toggle(b) = &mut form.fields[0].control {
        *b = true;
    }
    form.apply(&schema()).unwrap();
    let written = fs::read_to_string(&l1).unwrap();
    assert!(
        !written.contains("flag"),
        "default-valued key dropped: {written}"
    );
}

#[test]
fn language_form_round_trips_explicit_l1_choices() {
    let dir = tempdir().unwrap();
    let settings = crate::commands::tree::tui::settings::TreeSettings::new();
    let schema = settings.schema();
    let key = "vibe.ui.language";
    let read = |l1| {
        let raw = LayeredRaw {
            l1,
            ..Default::default()
        };
        let prefs = resolve(raw, &schema, Default::default(), Default::default());
        super::super::field_value(&prefs, key).unwrap()
    };
    assert_eq!(read(Default::default()).as_str(), Some("system"));
    assert_eq!(
        read("vibe.ui.language = 'invalid'".parse().unwrap()).as_str(),
        Some("system")
    );
    let mut current = toml::Value::from("system");
    for code in crate::commands::lang::language_codes()
        .iter()
        .copied()
        .skip(1)
        .chain(["system"])
    {
        let field = field(key, KeyType::String, Scope::User, Some(&current));
        let mut form = Form::for_test("Language", vec![field], Layer::L3, paths(&dir));
        form.fields[0].control.step_next();
        form.apply(&schema).unwrap();
        let table = load_layer(&dir.path().join("l1.toml")).unwrap();
        assert_eq!(table["vibe"]["ui"]["language"].as_str(), Some(code));
        current = read(table);
        assert_eq!(current.as_str(), Some(code));
    }
}

#[test]
fn editor_register_fields_survive_apply_layer() {
    for layer in [Layer::L1, Layer::L3] {
        let dir = tempdir().unwrap();
        let paths = paths(&dir);
        let path = paths.path(layer).to_owned();
        let fields = [
            ("agents.editor.minimap", false),
            ("agents.editor.word_wrap", true),
        ]
        .map(|(key, value)| field(key, KeyType::Bool, Scope::User, Some(&value.into())));
        let mut form = Form::for_test("Editor", fields.into(), layer, paths);
        for f in &mut form.fields {
            if let FieldControl::Toggle(b) = &mut f.control {
                *b = !*b;
            }
        }
        form.apply_layer(&schema(), layer).unwrap();
        let doc: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(doc["agents"]["editor"]["minimap"].as_bool(), Some(true));
        assert_eq!(doc["agents"]["editor"]["word_wrap"].as_bool(), Some(false));
    }
}
