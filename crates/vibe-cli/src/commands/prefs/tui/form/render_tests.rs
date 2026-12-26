#![deny(unsafe_code)]
use super::*;
use crate::commands::prefs::tui::form::control::{FieldControl, Selection, TextKind};
use crate::commands::prefs::tui::form::{FormField, LayerPaths};
use crate::commands::tree::tui::ui::TextField;
use vibe_settings::loader::{Layer, LayeredRaw};
use vibe_settings::resolver::resolve;
use vibe_settings::schema::{Applies, KeyMeta, KeyType, Scope};

/// An empty resolved prefs (no layers set) — sufficient for the render tests,
/// which do not open the provenance view (so `inspect` is never read).
fn prefs() -> ResolvedPrefs {
    resolve(
        LayeredRaw::default(),
        &vibe_settings::schema::Schema::new(),
        toml::Table::new(),
        toml::Table::new(),
    )
}

fn bool_field(name: &str, value: bool, applies: Applies) -> FormField {
    let meta = KeyMeta::new(name, KeyType::Bool, Scope::User, "a bool")
        .unwrap()
        .with_applies(applies)
        .with_default(toml::Value::Boolean(value));
    FormField {
        key: name.to_owned(),
        meta,
        control: FieldControl::Toggle(value),
        baseline: toml::Value::Boolean(value),
    }
}

fn selection_field(name: &str, opts: &[&str], selected: usize) -> FormField {
    let meta = KeyMeta::new(name, KeyType::String, Scope::User, "a selection")
        .unwrap()
        .with_default(toml::Value::String(opts[selected].into()));
    // The label is the key's short name — what `build_control` derives, and
    // what the composed `RadioGroup` titles its block by.
    let label = name.rsplit('.').next().unwrap_or(name);
    let sel = Selection::new(
        label,
        opts.iter().map(|s| (*s).to_owned()).collect(),
        selected,
    );
    FormField {
        key: name.to_owned(),
        meta,
        control: FieldControl::Selection(sel),
        baseline: toml::Value::String(opts[selected].into()),
    }
}

fn text_field(name: &str, value: &str, kind: TextKind) -> FormField {
    let ty = match kind {
        TextKind::Int => KeyType::Int,
        TextKind::String => KeyType::String,
        TextKind::Enum => KeyType::Enum,
    };
    let meta = KeyMeta::new(name, ty, Scope::User, "a text field").unwrap();
    FormField {
        key: name.to_owned(),
        meta,
        control: FieldControl::Text {
            field: TextField::new().with_value(value),
            kind,
        },
        baseline: toml::Value::String(value.into()),
    }
}

fn paths() -> LayerPaths {
    LayerPaths::new(
        std::path::PathBuf::from("/tmp/l1.toml"),
        std::path::PathBuf::from("/tmp/l2.toml"),
        std::path::PathBuf::from("/tmp/l3.toml"),
    )
}

#[test]
fn render_form_draws_label_badge_and_toggle_control() {
    let theme = Theme::default();
    let form = Form::for_test(
        "block order",
        vec![bool_field("vibe.tree.flag", true, Applies::Live)],
        Layer::L3,
        paths(),
    );
    let area = Rect::new(0, 0, 40, 12);
    let mut buf = Buffer::empty(area);
    render_form(area, &mut buf, &form, &prefs(), &theme);
    // The label and enabled toggle are visible.
    let rendered = buffer_string(&buf, area);
    assert!(rendered.contains("flag"), "label present: {rendered}");
    assert!(rendered.contains("[live]"), "applies badge present");
    assert!(rendered.contains("[✓] Enabled"), "toggle value present");
}

#[test]
fn render_form_draws_selection_options_with_on_off_glyphs() {
    let theme = Theme::default();
    let form = Form::for_test(
        "the mode",
        vec![selection_field("vibe.tree.mode", &["all", "tabs"], 0)],
        Layer::L3,
        paths(),
    );
    let area = Rect::new(0, 0, 40, 14);
    let mut buf = Buffer::empty(area);
    render_form(area, &mut buf, &form, &prefs(), &theme);
    let rendered = buffer_string(&buf, area);
    assert!(rendered.contains("all"));
    assert!(rendered.contains("tabs"));
    // Both on (●) and off (○) glyphs appear.
    assert!(rendered.contains('\u{25CF}'));
    assert!(rendered.contains('\u{25CB}'));
}

#[test]
fn render_form_draws_text_field_value() {
    let theme = Theme::default();
    let form = Form::for_test(
        "the tier",
        vec![text_field("vibe.tree.tier", "3", TextKind::Int)],
        Layer::L3,
        paths(),
    );
    let area = Rect::new(0, 0, 40, 12);
    let mut buf = Buffer::empty(area);
    render_form(area, &mut buf, &form, &prefs(), &theme);
    let rendered = buffer_string(&buf, area);
    assert!(rendered.contains("tier"));
    assert!(rendered.contains("3"));
}

#[test]
fn render_form_shows_write_layer_without_duplicate_hints() {
    let theme = Theme::default();
    let form = Form::for_test(
        "the palette",
        vec![bool_field("vibe.tree.flag", true, Applies::Live)],
        Layer::L3,
        paths(),
    );
    let area = Rect::new(0, 0, 60, 12);
    let mut buf = Buffer::empty(area);
    render_form(area, &mut buf, &form, &prefs(), &theme);
    let rendered = buffer_string(&buf, area);
    assert!(rendered.contains("Write layer:"), "selector present");
    assert!(rendered.contains("L3"), "layer label present");
    assert!(
        rendered.contains("user-project"),
        "layer descriptor present"
    );
    assert!(!rendered.contains("Ctrl+S") && !rendered.contains("move"));
}

#[test]
fn focused_field_label_carries_the_fold_glyph_marker() {
    let theme = Theme::default();
    let form = Form::for_test(
        "two fields",
        vec![
            bool_field("vibe.tree.a", true, Applies::Live),
            bool_field("vibe.tree.b", false, Applies::Live),
        ],
        Layer::L3,
        paths(),
    );
    let area = Rect::new(0, 0, 40, 16);
    let mut buf = Buffer::empty(area);
    render_form(area, &mut buf, &form, &prefs(), &theme);
    // The focused field (index 0) has the fold-collapsed marker (▸ at T≥1).
    let rendered = buffer_string(&buf, area);
    assert!(
        rendered.contains('\u{25B8}'),
        "focused field carries the fold marker: {rendered}"
    );
}

#[test]
fn short_viewport_keeps_last_field_visible() {
    let fields = (0..12)
        .map(|i| bool_field(&format!("vibe.tree.field{i}"), true, Applies::Live))
        .collect();
    let mut form = Form::for_test("Long form", fields, Layer::L1, paths());
    form.focus = 11;
    let area = Rect::new(0, 0, 80, 16);
    let mut buf = Buffer::empty(area);
    render_form(area, &mut buf, &form, &prefs(), &Theme::default());
    let rendered = buffer_string(&buf, area);
    assert!(rendered.contains("field11"), "{rendered}");
    assert!(rendered.contains("more above"), "{rendered}");
}

/// Flatten a buffer to its visible string (one line per row).
fn buffer_string(buf: &Buffer, area: Rect) -> String {
    let mut out = String::new();
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            out.push_str(buf[ratatui_core::layout::Position::new(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}
