#![deny(unsafe_code)]
//! The per-type field controls (PROP-041 §4 `#form-per-type`). Each
//! [`FieldControl`] is the editable shape for one preference key, derived from
//! the key's [`KeyMeta`]: **bool → toggle**, **enum / closed-set string →
//! selection** (composed through the shared `RadioGroup`, PROP-037 §2.7, per
//! PROP-041 §1 `#built-on-tree-tui`), **int / string → `TextField`**
//! (PROP-037 §2.8), **array / table → not editable in this form yet** (§4
//! names them but no list/sub-form editor is composed — no built-in
//! `vibe.tree.*` key is Array/Table).
//!
//! The closed-set `vibe.tree.*` string keys (palette, mode, sort, shape) are
//! declared `KeyType::String` in the schema but take one of a fixed option set
//! — [`known_options`] surfaces that set so they render as selections (the
//! right UX) instead of free-form text. A future `enum_values` field on
//! `KeyMeta` (REVIEW phase 2.4, see PROP-040 §6 `#schema-fields`) will carry
//! this on the metadata itself; until then the table here is the one place the
//! closed sets live for the surface.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#form-per-type");

#[cfg(test)]
use ratatui_core::{buffer::Buffer, layout::Rect};
use specmark::spec;
use vibe_settings::schema::{KeyMeta, KeyType};

#[cfg(test)]
use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::RadioGroup;
use crate::commands::tree::tui::ui::TextField;

// ── known closed-enum option sets for vibe.tree.* string keys ────────────────

/// The closed option set for a string key that is effectively an enum, or
/// `None` for a free-form string. Mirrors the `parse_*` tables in
/// [`crate::commands::tree::tui::settings`] (palette/mode/sort/shape) — the
/// spellings the resolver already accepts, listed once here so the form renders
/// a selection instead of asking the user to type a closed-set value.
fn known_options(key: &str) -> Option<&'static [&'static str]> {
    use crate::commands::tree::tui::settings::ui_prefs::*;
    match key {
        "vibe.editor.shell.ribbon" => Some(&["full", "compact", "tabs", "hidden"]),
        "vibe.editor.shell.ruler" => Some(&["off", "thin", "full"]),
        "vibe.editor.shell.status-bar" => Some(&["word", "quiet"]),
        "vibe.editor.shell.keytips" => Some(&["on-entry", "tabs", "always"]),
        "vibe.editor.shell.icons" => Some(&["full", "simple"]),
        "vibe.editor.shell.ambiguous-width" => Some(&["auto", "narrow", "wide"]),
        "vibe.editor.shell.macos-option-as-alt" => Some(&["auto", "yes", "no"]),
        "vibe.editor.page.special-chars" => {
            Some(crate::commands::tree::tui::settings::page_prefs::SpecialChars::OPTIONS)
        }
        EDITOR_MINIMAP_STYLE => Some(MinimapStylePref::OPTIONS),
        EDITOR_MINIMAP_WIDTH => Some(MinimapWidthPref::OPTIONS),
        DEFAULT_MODE => Some(UiLaunchMode::OPTIONS),
        MONOCHROME_ROLE => Some(MonochromeRole::OPTIONS),
        TREEMAP_METRIC => Some(TreemapMetric::OPTIONS),
        DEFAULT_VIEW => Some(WorktreeViewMode::OPTIONS),
        "vibe.editor.width" => Some(&["centered-column", "fit-to-screen"]),
        "vibe.ui.language" => Some(crate::commands::lang::language_codes()),
        "vibe.tree.syntax-theme" => {
            use crate::commands::tree::tui::theme::SyntaxTheme;
            static OPTIONS: std::sync::LazyLock<Vec<&str>> =
                std::sync::LazyLock::new(|| SyntaxTheme::ALL.iter().map(|t| t.id()).collect());
            Some(&OPTIONS)
        }
        "vibe.tree.palette" => Some(&[
            "rose-pine",
            "catppuccin-mocha",
            "catppuccin-macchiato",
            "catppuccin-frappe",
            "catppuccin-latte",
            "misanthropic-light",
            "misanthropic-dark",
            "midnight",
        ]),
        "vibe.tree.tier" => Some(&["auto", "0", "1", "2", "3"]),
        "vibe.tree.mode" => Some(&["all", "sub-tables", "tabs"]),
        "vibe.tree.sort" => Some(&["topological", "alphabetical"]),
        "vibe.tree.shape" => Some(&["members-as-roots", "load-type-forest", "pruned-tree"]),
        _ => None,
    }
}

/// The short label for a selection group — the last segment of the dotted path
/// (e.g. `vibe.tree.palette` → `palette`). Surfaced as the `RadioGroup` title.
fn short_label(path: &str) -> String {
    path.rsplit('.').next().unwrap_or(path).to_owned()
}

// ── Selection ────────────────────────────────────────────────────────────────

/// A single-choice selection over a closed option set, **composed through the
/// shared `ui::RadioGroup`** (PROP-037 §2.7, per PROP-041 §4 `#form-per-type` +
/// §1 `#built-on-tree-tui`): the widget owns the label (it titles the block),
/// the options, the marks, the navigation, and the render; this type keeps the
/// form's lifecycle surface — the current value for `is_modified` / `apply`
/// and the Space/Enter cycle. Backs `KeyType::Enum` and the closed-set string
/// keys.
#[derive(Debug, Clone)]
pub struct Selection {
    /// The composed radio group — the single source of label/options/selection.
    group: RadioGroup,
    derived_last: bool,
}

impl Selection {
    /// Build a selection with `label`, `options`, and the initially-selected
    /// index (clamped into range; an empty option list leaves the selection 0).
    #[must_use]
    pub fn new(label: impl Into<String>, options: Vec<String>, selected: usize) -> Self {
        Self {
            group: RadioGroup::new(label, options).selected(selected),
            derived_last: false,
        }
    }

    pub(super) fn with_derived_last(mut self) -> Self {
        self.derived_last = true;
        self
    }

    /// The option labels.
    #[must_use]
    pub fn options(&self) -> &[String] {
        self.group.options()
    }

    /// The selected option's label.
    #[must_use]
    pub fn selected_option(&self) -> &str {
        self.group
            .options()
            .get(self.group.selected_index())
            .map(String::as_str)
            .unwrap_or("")
    }

    /// Cycle to the next option, wrapping (Space/Enter, §4 `#form-per-type`) —
    /// delegated to the widget's navigation verb.
    pub(crate) fn select_option(&mut self, value: &str) {
        if let Some(index) = self.options().iter().position(|o| o == value) {
            self.group = self.group.clone().selected(index);
        }
    }

    pub fn cycle_next(&mut self) {
        self.group.select_down();
        if self.derived_last && self.group.selected_index() + 1 == self.options().len() {
            self.group.select_down();
        }
    }

    /// Cycle to the previous option.
    pub fn cycle_prev(&mut self) {
        self.group.select_up();
        if self.derived_last && self.group.selected_index() + 1 == self.options().len() {
            self.group.select_up();
        }
    }

    /// Render through the composed `RadioGroup` (§1 `#built-on-tree-tui` — the
    /// widget owns the draw: its label as the title row, then one marked row
    /// per option). A per-frame copy carries the focus flag — render is pure,
    /// the stored group keeps the edit state — the same pattern the form's
    /// `TextField` cursor follows.
    #[cfg(test)]
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, focused: bool) {
        self.group.clone().focused(focused).render(area, buf, theme);
    }
}

// ── FieldControl ─────────────────────────────────────────────────────────────

/// The text-field flavour — how to parse the typed string back to a TOML value
/// for `apply` / `is_modified`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    /// A free-form UTF-8 string (`KeyType::String` without known options).
    String,
    /// A 64-bit signed integer (`KeyType::Int`).
    Int,
    /// A closed enum with no options carried yet (`KeyType::Enum` before
    /// `enum_values` lands — REVIEW phase 2.4); edited as text for now.
    Enum,
}

/// The editable control for one field, derived from `KeyMeta::key_type` (+ the
/// known closed-enum options for a string key). See [`build_control`].
///
/// `activate` is the Space/Enter verb: a toggle flips, a selection cycles to the
/// next option, text is a no-op (typing is how a text field edits). `current_value`
/// is the TOML value the control holds right now — the baseline `is_modified`
/// compares against and the value `apply` writes.
#[derive(Debug, Clone)]
pub enum FieldControl {
    /// A boolean toggle (`KeyType::Bool`).
    Toggle(bool),
    /// A single-choice selection (`KeyType::Enum`, or a String with known options).
    Selection(Selection),
    /// A free-form / numeric / enum-as-text text entry.
    Text {
        /// The editable text field (PROP-037 §2.8).
        field: TextField,
        /// How to parse the typed string back to a TOML value.
        kind: TextKind,
    },
    /// Array / Table — not editable in this form yet (§4 names them; no built-in
    /// `vibe.tree.*` key is Array/Table). Carries the reason note.
    NotEditable(&'static str),
}

impl FieldControl {
    /// Whether this control accepts typed characters (a `TextField`).
    #[must_use]
    pub fn is_text(&self) -> bool {
        matches!(self, FieldControl::Text { .. })
    }

    /// The Space/Enter verb (§4 `#form-per-type`): a toggle flips, a selection
    /// cycles to the next option, text / not-editable is a no-op.
    pub fn activate(&mut self) {
        match self {
            FieldControl::Toggle(b) => *b = !*b,
            FieldControl::Selection(s) => s.cycle_next(),
            FieldControl::Text { .. } | FieldControl::NotEditable(_) => {}
        }
    }

    /// Move to the preceding choice, or flip a toggle.
    pub fn step_prev(&mut self) {
        match self {
            Self::Toggle(value) => *value = !*value,
            Self::Selection(selection) => selection.cycle_prev(),
            Self::Text { .. } | Self::NotEditable(_) => {}
        }
    }

    /// Move to the next choice, or flip a toggle.
    pub fn step_next(&mut self) {
        self.activate();
    }

    /// The current TOML value of the control (for `is_modified` / `apply`). An
    /// `Int` text field whose typed string does not yet parse as an integer
    /// yields the raw `String` — so `is_modified` reads true mid-edit and
    /// `apply` can surface the invalid value as a typed error.
    #[must_use]
    pub fn current_value(&self) -> toml::Value {
        match self {
            FieldControl::Toggle(b) => toml::Value::Boolean(*b),
            FieldControl::Selection(s) => toml::Value::String(s.selected_option().to_owned()),
            FieldControl::Text { field, kind } => text_value(field.value(), *kind),
            // A non-editable field yields its captured baseline (passed through
            // by the form — `apply` skips unmodified fields regardless).
            FieldControl::NotEditable(_) => toml::Value::String(String::new()),
        }
    }

    /// Whether the control's editable value parses cleanly for its declared type
    /// (an `Int` text field whose string is not an integer is invalid). Used by
    /// `apply` to refuse a malformed value before writing (PROP-041 §6
    /// `#validation-feedback`'s gate; the inline-error rendering is a later
    /// phase).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            FieldControl::Text {
                field,
                kind: TextKind::Int,
            } => field.value().parse::<i64>().is_ok(),
            _ => true,
        }
    }
}

/// Render a typed text string + kind back to a TOML value (best-effort for Int;
/// a non-numeric string yields `Value::String` so the difference is visible).
fn text_value(text: &str, kind: TextKind) -> toml::Value {
    match kind {
        TextKind::Int => text
            .parse::<i64>()
            .map(toml::Value::Integer)
            .unwrap_or_else(|_| toml::Value::String(text.to_owned())),
        TextKind::String | TextKind::Enum => toml::Value::String(text.to_owned()),
    }
}

/// The TOML value rendered as an editable string (for pre-filling a text field).
fn value_to_edit_string(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => s.clone(),
        toml::Value::Integer(n) => n.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Float(f) => f.to_string(),
        _ => String::new(),
    }
}

/// Derive the field control from the key's metadata + resolved value (PROP-041
/// §4 `#form-per-type`). A string key with a known closed-enum option set
/// ([`known_options`]) renders as a selection regardless of its declared
/// `KeyType::String` — the surface's per-key knowledge of the closed set, until
/// `enum_values` is carried on the metadata (REVIEW phase 2.4).
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#form-per-type")]
pub fn build_control(meta: &KeyMeta, resolved: Option<&toml::Value>) -> FieldControl {
    // A closed-set string key → selection (the vibe.tree.* palette/mode/sort/shape
    // keys are declared String but are really closed enums).
    if let Some(options) = known_options(&meta.path) {
        let opts: Vec<String> = options.iter().map(|s| (*s).to_owned()).collect();
        let current = resolved.map(value_to_edit_string);
        let selected = current
            .as_ref()
            .and_then(|current| opts.iter().position(|o| o == current))
            .unwrap_or(0);
        return FieldControl::Selection(Selection::new(short_label(&meta.path), opts, selected));
    }
    match meta.key_type {
        KeyType::Bool => {
            FieldControl::Toggle(resolved.and_then(toml::Value::as_bool).unwrap_or(false))
        }
        // enum_values not carried yet → fall back to text (the closed-set path
        // above handles the vibe.tree.* string-enums; a raw Enum without options
        // is edited as text until REVIEW phase 2.4 lands the option list).
        KeyType::Enum => FieldControl::Text {
            field: TextField::new()
                .with_value(resolved.and_then(toml::Value::as_str).unwrap_or("")),
            kind: TextKind::Enum,
        },
        KeyType::Int => FieldControl::Text {
            field: TextField::new()
                .with_value(resolved.map(value_to_edit_string).unwrap_or_default()),
            kind: TextKind::Int,
        },
        KeyType::String => FieldControl::Text {
            field: TextField::new().with_value(
                resolved
                    .and_then(toml::Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
            kind: TextKind::String,
        },
        KeyType::Array | KeyType::Table => {
            FieldControl::NotEditable("not editable in this form yet")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_settings::schema::Scope;

    fn meta(path: &str, ty: KeyType) -> KeyMeta {
        KeyMeta::new(path, ty, Scope::User, "a test setting").unwrap()
    }

    #[test]
    fn bool_field_builds_a_toggle_and_flips() {
        let m = meta("vibe.tree.flag", KeyType::Bool);
        let mut c = build_control(&m, Some(&toml::Value::Boolean(true)));
        assert!(matches!(c, FieldControl::Toggle(true)));
        c.activate();
        assert_eq!(c.current_value(), toml::Value::Boolean(false));
        assert!(c.is_valid());
    }

    #[test]
    fn closed_set_string_builds_a_selection_that_cycles() {
        // vibe.tree.mode is declared String but is a closed enum {all, sub-tables, tabs}.
        let m = meta("vibe.tree.mode", KeyType::String);
        let mut c = build_control(&m, Some(&toml::Value::String("all".into())));
        let sel = match &c {
            FieldControl::Selection(s) => s,
            other => panic!("expected Selection, got {other:?}"),
        };
        assert_eq!(sel.selected_option(), "all");
        assert_eq!(sel.options().len(), 3);
        c.activate(); // cycle all → sub-tables
        assert_eq!(c.current_value(), toml::Value::String("sub-tables".into()));
        c.activate(); // → tabs
        c.activate(); // → all (wraps)
        assert_eq!(c.current_value(), toml::Value::String("all".into()));
    }

    #[test]
    fn free_form_string_builds_a_text_field_that_types() {
        let m = meta("vibe.tree.freeform", KeyType::String);
        let mut c = build_control(&m, Some(&toml::Value::String("hi".into())));
        match &mut c {
            FieldControl::Text { field, kind } => {
                assert_eq!(*kind, TextKind::String);
                assert_eq!(field.value(), "hi");
                field.type_char('!');
                assert_eq!(field.value(), "hi!");
            }
            other => panic!("expected Text, got {other:?}"),
        }
        assert_eq!(c.current_value(), toml::Value::String("hi!".into()));
        assert!(c.is_text());
    }

    #[test]
    fn int_field_builds_a_text_field_and_parses_when_valid() {
        let m = meta("vibe.tree.count", KeyType::Int);
        let mut c = build_control(&m, Some(&toml::Value::Integer(3)));
        match &c {
            FieldControl::Text { field, kind } => {
                assert_eq!(*kind, TextKind::Int);
                assert_eq!(field.value(), "3");
            }
            other => panic!("expected Text, got {other:?}"),
        }
        assert_eq!(c.current_value(), toml::Value::Integer(3));
        assert!(c.is_valid());
        // Type a non-digit → current_value falls back to String, is_valid false.
        if let FieldControl::Text { field, .. } = &mut c {
            field.type_char('a');
        }
        assert_eq!(c.current_value(), toml::Value::String("3a".into()));
        assert!(!c.is_valid());
    }

    #[test]
    fn array_and_table_are_not_editable() {
        let arr = build_control(&meta("tags", KeyType::Array), None);
        let tab = build_control(&meta("node", KeyType::Table), None);
        assert!(matches!(arr, FieldControl::NotEditable(_)));
        assert!(matches!(tab, FieldControl::NotEditable(_)));
    }

    #[test]
    fn known_options_covers_the_builtin_string_enums() {
        let key = "vibe.ui.language";
        let vibe_settings::schema::register::Rule::Choice(codes) =
            vibe_settings::schema::register::descriptor(key)
                .unwrap()
                .rule
        else {
            panic!()
        };
        assert_eq!(known_options(key), Some(codes));
        assert_eq!(known_options("vibe.tree.palette").map(|o| o.len()), Some(8));
        assert_eq!(known_options("vibe.tree.mode").map(|o| o.len()), Some(3));
        assert_eq!(known_options("vibe.tree.sort").map(|o| o.len()), Some(2));
        assert_eq!(known_options("vibe.tree.shape").map(|o| o.len()), Some(3));
        assert_eq!(known_options("vibe.tree.tier").map(|o| o.len()), Some(5));
    }

    #[test]
    fn selection_renders_through_the_shared_radio_group() {
        // §1 #built-on-tree-tui — the widget owns the render: the label titles
        // the block, the theme's on/off glyphs mark the options, and the focus
        // flag emphasises the selected option without touching the stored
        // group (render is pure).
        let theme = Theme::default();
        let sel = Selection::new("mode", vec!["all".into(), "tabs".into()], 1);
        let area = Rect::new(0, 0, 20, 4);
        let mut buf = Buffer::empty(area);
        sel.render(area, &mut buf, &theme, true);
        let rendered = buffer_string(&buf, area);
        assert!(rendered.contains("mode"), "the widget titles by the label");
        assert!(rendered.contains("all"));
        assert!(rendered.contains("tabs"));
        assert!(
            rendered.contains('\u{25CF}'),
            "the on-glyph marks the selected option"
        );
        assert!(
            rendered.contains('\u{25CB}'),
            "the off-glyph marks the rest"
        );
        assert_eq!(
            sel.selected_option(),
            "tabs",
            "the stored group is untouched"
        );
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
}
