#![deny(unsafe_code)]

//! The edit form over an open page's keys (PROP-041 §4 `#edit-form`). One
//! [`FormField`] per page key, each carrying its [`KeyMeta`], the editable
//! [`FieldControl`] (toggle / selection / text / not-editable), and the resolved
//! baseline (the value captured at build / apply / reset — `is_modified` compares
//! the control against this). The form owns the field-focus index, the chosen
//! write-layer, and the three layer file paths.
//!
//! The per-type control derivation lives in [`control`]; the Configurable
//! lifecycle (`is_modified` / `apply` / `reset`) in [`lifecycle`]; the render in
//! [`render`]. This module owns the aggregate + the default lazy body
//! constructor ([`default_body`], the §2 `#page-lazy-body` composition every
//! built-in page pins) + the focus / write-layer navigation.
//!
//! The form is a **surface** over PROP-040's data layer (PROP-041 §1
//! `#surface-not-engine`): it reads `ResolvedPrefs` + `Schema` and writes
//! through the same load → set-dotted → diff-from-default → atomic-write path
//! P9a's [`TreeSettings`] uses (PROP-037 §9), parameterised by the chosen
//! write-layer.
//!
//! [`TreeSettings`]: crate::commands::tree::tui::settings::TreeSettings

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#edit-form");

pub(crate) mod appearance;
pub mod apply_error;
pub mod control;
pub(crate) mod git;
mod git_render;
#[cfg(test)]
mod git_tests;
mod labels;
pub mod lifecycle;
pub mod provenance;
pub mod provenance_edit;
pub mod render;
pub mod validation;

#[cfg(test)]
mod tier_tests;

use std::path::{Path, PathBuf};

use crate::commands::tree::tui::settings::ui_prefs::DIFF_EXTERNAL_TOOL;
use specmark::spec;
use vibe_settings::loader::Layer;
use vibe_settings::schema::KeyMeta;

use crate::commands::tree::tui::settings::TreeSettings;

use super::registry::{BodyCtx, PageBody, PageDecl};
use control::FieldControl;
use control::build_control;

// ── LayerPaths ───────────────────────────────────────────────────────────────

/// The three settings layer file paths (PROP-040 §3), owned by the form so
/// `apply` can write to the chosen layer without touching the process env at
/// write time. Built once from the env (mirroring [`TreeSettings::new`]) for a
/// production form, or from explicit paths for a test form (tempdir-backed).
#[derive(Debug, Clone)]
pub(crate) struct LayerPaths {
    /// L1 — user-machine (`~/.vibe/settings.toml`).
    l1: PathBuf,
    /// L2 — repo-shared (`<repo>/.vibe/settings.toml`).
    l2: PathBuf,
    /// L3 — user-project (`<repo>/.vibe/settings.local.toml`).
    l3: PathBuf,
}

impl LayerPaths {
    /// Build from the three explicit paths (the test entry point — production
    /// builds use [`LayerPaths::from_env`]).
    #[must_use]
    pub(crate) fn new(l1: PathBuf, l2: PathBuf, l3: PathBuf) -> Self {
        Self { l1, l2, l3 }
    }
    /// Build from the process env, reusing [`TreeSettings`]'s path logic so the
    /// form and the `vibe tree` TUI agree on where the layers live (PROP-040 §3
    /// fixes L1 at `~/.vibe/`, L2/L3 at `<cwd>/.vibe/`). `pub(crate)` so the
    /// cross-layer lint-all action ([`super::lint`]) can build the same paths
    /// without re-deriving them.
    #[must_use]
    pub(crate) fn from_env() -> Self {
        let ts = TreeSettings::new();
        Self {
            l1: ts.layer_path(Layer::L1).to_owned(),
            l2: ts.layer_path(Layer::L2).to_owned(),
            l3: ts.layer_path(Layer::L3).to_owned(),
        }
    }
    /// The file path for a given layer.
    #[must_use]
    pub(crate) fn path(&self, layer: Layer) -> &Path {
        match layer {
            Layer::L1 => &self.l1,
            Layer::L2 => &self.l2,
            Layer::L3 => &self.l3,
        }
    }
}

// ── FormField ────────────────────────────────────────────────────────────────

/// One editable field in the form (PROP-041 §4). Carries the key's metadata, the
/// editable control, and the resolved baseline (the value at build / last apply
/// / last reset — `is_modified` compares the control's current value against
/// this).
#[derive(Debug, Clone)]
pub struct FormField {
    /// The dotted preference path.
    pub key: String,
    /// The key's declared metadata (type, scope, applies, default, …).
    pub meta: KeyMeta,
    /// The editable control (toggle / selection / text / not-editable).
    pub control: FieldControl,
    /// The resolved value captured at build / apply / reset — the `is_modified`
    /// baseline.
    baseline: toml::Value,
}

impl FormField {
    /// An untouched, absent optional integer is not an invalid edit.
    pub(super) fn is_valid(&self) -> bool {
        use crate::commands::tree::tui::settings::page_prefs::*;
        let bounds = match self.key.as_str() {
            PAGE_PADDING_LEFT | PAGE_PADDING_RIGHT => Some(0..=16),
            PAGE_PADDING_TOP | PAGE_PADDING_BOTTOM => Some(0..=4),
            PAGE_SCROLL_OFF => Some(0..=10),
            PAGE_SCROLL_OFF_H => Some(0..=20),
            PAGE_PARAGRAPH_SPACING => Some(0..=2),
            PAGE_CODE_WIDTH => Some(40..=200),
            _ => None,
        };
        if let Some(range) = bounds {
            return self
                .value()
                .as_integer()
                .is_some_and(|v| range.contains(&v));
        }
        if self.key == "vibe.editor.column-width" {
            return matches!(&self.control, FieldControl::Text { field, .. }
                if field.value().parse::<i64>().is_ok_and(|n| (40..=160).contains(&n)));
        }
        self.control.is_valid()
            || (self.meta.default.is_none()
                && self.baseline == toml::Value::String(String::new())
                && matches!(
                    &self.control,
                    FieldControl::Text { field, kind: control::TextKind::Int }
                        if field.value().is_empty()
                ))
    }
    /// The `applies` badge label for this field (PROP-040 §10, shown per field
    /// per PROP-041 §4 `#apply-indicator`).
    #[must_use]
    pub fn applies_label(&self) -> &'static str {
        self.meta.applies.label()
    }
}

// ── Form ─────────────────────────────────────────────────────────────────────

/// The per-type edit form over an open page's keys (PROP-041 §4). Owns one
/// [`FormField`] per key, the field-focus index, the chosen write-layer, and the
/// three layer file paths. The Configurable lifecycle (`is_modified` / `apply` /
/// `reset`) lives in [`lifecycle`]; the render in [`render`]. Built through the
/// page's lazy body constructor on first open — [`default_body`] for every
/// built-in page (§2 `#page-lazy-body`).
pub struct Form {
    /// The page description (rendered at the top of the form).
    pub description: String,
    /// One field per key, in page-declaration order.
    pub fields: Vec<FormField>,
    /// The focused field index.
    pub focus: usize,
    /// The layer `apply` writes to (PROP-041 §4 `#write-layer-choice`). Defaults
    /// to L3 for a project session, L1 for a no-project session; `Tab` cycles.
    pub write_layer: Layer,
    /// Whether the provenance view is open for the focused field (PROP-041 §5
    /// `#provenance-view`). Toggled by `?`; follows the focus — when open, the
    /// block renders under whichever field is focused.
    pub provenance_open: bool,
    /// The three layer file paths.
    pub(super) paths: LayerPaths,
    git: Option<git::GitForm>,
}

/// The default lazy body constructor (PROP-041 §2 `#page-lazy-body`, §4
/// `#form-per-type`): the per-type form over the declaration's `keys` — one
/// field per key, derived from the key's `KeyMeta` + resolved value, with the
/// `#write-layer-choice` default for the session. Called on a page's **first
/// open** only (the app caches the built body); every built-in page pins this
/// as its [`PageDecl::body`].
#[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#form-per-type")]
pub fn default_body(decl: &PageDecl, ctx: &BodyCtx<'_>) -> PageBody {
    let paths = LayerPaths::from_env();
    let write_layer = default_write_layer(ctx.has_project);
    let fields = decl
        .keys
        .iter()
        .filter_map(|key| {
            let meta = ctx.schema.get(key)?.clone();
            let value = field_value(ctx.prefs, key);
            let resolved = value.as_ref();
            let control = appearance_control(key, &meta, resolved);
            let baseline = if key == "vibe.tree.tier"
                || (resolved.is_none()
                    && meta.default.is_none()
                    && matches!(control, FieldControl::Selection(_)))
            {
                control.current_value()
            } else {
                resolved
                    .cloned()
                    .or_else(|| meta.default.clone())
                    .unwrap_or_else(|| toml::Value::String(String::new()))
            };
            Some(FormField {
                key: key.clone(),
                meta,
                control,
                baseline,
            })
        })
        .collect();
    PageBody {
        form: Form {
            description: decl.description.clone(),
            fields,
            focus: 0,
            write_layer,
            provenance_open: false,
            paths,
            git: None,
        },
    }
}

// Never prefill an executable command from a project-controlled layer.
fn field_value(prefs: &vibe_settings::resolver::ResolvedPrefs, key: &str) -> Option<toml::Value> {
    if key == "vibe.ui.language" {
        let rule = vibe_settings::schema::register::descriptor(key)?.rule;
        prefs
            .inspect(key)
            .and_then(|v| v.l1)
            .filter(|v| rule.valid(v))
            .or_else(|| Some("system".into()))
    } else if key == DIFF_EXTERNAL_TOOL {
        prefs.inspect(key)?.l1
    } else {
        prefs.get(key).cloned()
    }
}

fn appearance_control(key: &str, meta: &KeyMeta, resolved: Option<&toml::Value>) -> FieldControl {
    use crate::commands::tree::tui::settings::page_prefs::*;
    let value = resolved.or(meta.default.as_ref());
    let (options, index) = match key {
        PAGE_HEADING_RHYTHM => (
            vec!["even", "by-level"],
            usize::from(value.and_then(toml::Value::as_str) == Some("by-level")),
        ),
        PAGE_PARAGRAPH_SPACING => (
            vec!["0", "1", "2"],
            value
                .and_then(toml::Value::as_integer)
                .unwrap_or(1)
                .clamp(0, 2) as usize,
        ),
        _ => return build_control(meta, resolved),
    };
    FieldControl::Selection(control::Selection::new(
        "",
        options.into_iter().map(str::to_owned).collect(),
        index,
    ))
}
impl FormField {
    fn value(&self) -> toml::Value {
        let v = self.control.current_value();
        if self.key == "vibe.editor.page.paragraph-spacing"
            && let Some(n) = v.as_str().and_then(|v| v.parse().ok())
        {
            return toml::Value::Integer(n);
        }
        v
    }
}
const PRESET: &str = "appearance-preset";
impl Form {
    pub(crate) fn add_preset(&mut self) {
        use vibe_settings::schema::{KeyType, Scope};
        if self.fields.len() < 4 {
            return;
        }
        let meta = KeyMeta::new(PRESET, KeyType::String, Scope::User, "Appearance preset")
            .expect("valid UI key");
        let options = ["Word", "Minimum", "Keyboard", "Custom"]
            .map(str::to_owned)
            .to_vec();
        self.fields.insert(
            0,
            FormField {
                key: PRESET.into(),
                meta,
                control: FieldControl::Selection(
                    control::Selection::new("", options, 0).with_derived_last(),
                ),
                baseline: "Word".into(),
            },
        );
        self.sync_preset();
    }
    // A derived selector never differs from its own baseline after an event.
    // Only the four real fields enter the layer transaction.
    pub(crate) fn sync_preset(&mut self) {
        use crate::commands::tree::tui::settings::page_prefs::*;
        let Some((selector, rest)) = self.fields.split_first_mut() else {
            return;
        };
        if selector.key != PRESET {
            return;
        }
        let FieldControl::Selection(s) = &mut selector.control else {
            return;
        };
        let name = s.selected_option();
        if selector.baseline.as_str() != Some(name) && name != "Custom" {
            let preset = match name {
                "Minimum" => AppearancePreset::Minimum,
                "Keyboard" => AppearancePreset::Keyboard,
                _ => AppearancePreset::Word,
            };
            let (a, b, c, d) = preset.apply_values();
            for (field, val) in rest
                .iter_mut()
                .zip([a.label(), b.label(), c.label(), d.label()])
            {
                if let FieldControl::Selection(sel) = &mut field.control {
                    sel.select_option(val);
                }
            }
        }
        let value = |i: usize| match &rest[i].control {
            FieldControl::Selection(v) => v.selected_option(),
            _ => "",
        };
        let (Some(ribbon), Some(ruler), Some(status_bar), Some(keytips)) = (
            RibbonMode::parse(value(0)),
            RulerMode::parse(value(1)),
            StatusBarMode::parse(value(2)),
            KeyTipsMode::parse(value(3)),
        ) else {
            return;
        };
        let prefs = ShellAppearancePrefs {
            ribbon,
            ruler,
            status_bar,
            keytips,
            ..Default::default()
        };
        let current = match AppearancePreset::from_shell_prefs(&prefs) {
            AppearancePreset::Minimum => "Minimum",
            AppearancePreset::Word => "Word",
            AppearancePreset::Keyboard => "Keyboard",
            AppearancePreset::Custom => "Custom",
        };
        s.select_option(current);
        selector.baseline = current.into();
    }
    fn layer_for(&self, key: &str) -> Layer {
        if matches!(key, DIFF_EXTERNAL_TOOL | "vibe.ui.language")
            || self.fields.first().is_some_and(|f| f.key == PRESET)
        {
            Layer::L1
        } else {
            self.write_layer
        }
    }
    pub(crate) fn focused_layer(&self) -> Layer {
        self.focused_field()
            .map_or(self.write_layer, |f| self.layer_for(&f.key))
    }
    /// Test constructor with explicit layer paths (so `apply` can be exercised
    /// against a tempdir without touching the operator's real `~/.vibe/`).
    #[cfg(test)]
    pub(crate) fn for_test(
        description: impl Into<String>,
        fields: Vec<FormField>,
        write_layer: Layer,
        paths: LayerPaths,
    ) -> Self {
        Form {
            description: description.into(),
            fields,
            focus: 0,
            write_layer,
            provenance_open: false,
            paths,
            git: None,
        }
    }
    /// The focused field, if any.
    #[must_use]
    pub fn focused_field(&self) -> Option<&FormField> {
        self.fields.get(self.focus)
    }
    /// The focused field, mutable, if any.
    pub fn focused_field_mut(&mut self) -> Option<&mut FormField> {
        self.fields.get_mut(self.focus)
    }

    /// The file path for the chosen write-layer.
    pub(super) fn reload(
        &self,
        schema: &vibe_settings::schema::Schema,
    ) -> anyhow::Result<vibe_settings::resolver::ResolvedPrefs> {
        if let Some(g) = &self.git {
            return Ok(g.prefs.clone());
        }
        let raw = vibe_settings::loader::load_all(&self.paths.l1, &self.paths.l2, &self.paths.l3)?;
        Ok(vibe_settings::resolver::resolve(
            raw,
            schema,
            toml::Table::new(),
            toml::Table::new(),
        ))
    }
    pub(crate) fn write_path(&self) -> &Path {
        self.paths.path(self.focused_layer())
    }

    /// Move the field focus up one field (↑).
    pub fn move_up(&mut self) {
        if !self.fields.is_empty() {
            self.focus = self.focus.saturating_sub(1);
        }
    }

    /// Move the field focus down one field (↓).
    pub fn move_down(&mut self) {
        if !self.fields.is_empty() {
            self.focus = (self.focus + 1).min(self.fields.len() - 1);
        }
    }

    /// Cycle the write-layer L1 → L2 → L3 → L1 (Tab, PROP-041 §4
    /// `#write-layer-choice`).
    pub fn cycle_write_layer(&mut self) {
        if self.git.is_some() {
            return self.cycle_git();
        }
        if self.fields.first().is_some_and(|f| f.key == PRESET) {
            return;
        }
        if self
            .focused_field()
            .is_some_and(|f| f.key == DIFF_EXTERNAL_TOOL)
        {
            return;
        }
        self.write_layer = match self.write_layer {
            Layer::L1 => Layer::L2,
            Layer::L2 => Layer::L3,
            Layer::L3 => Layer::L1,
        };
    }

    /// Toggle the provenance view for the focused field (PROP-041 §5
    /// `#provenance-view`, wired to `?`).
    pub fn toggle_provenance(&mut self) {
        self.provenance_open = !self.provenance_open;
    }

    /// Focus the field whose key matches `key`, if any (PROP-041 §6 `#lint-all`'s
    /// jump-to-field: selecting a lint entry opens the owning page and focuses
    /// the offending field). A no-op when the key is not on this page.
    pub fn focus_key(&mut self, key: &str) {
        if let Some(idx) = self.fields.iter().position(|f| f.key == key) {
            self.focus = idx;
        }
    }
}

/// The default write-layer for a session (PROP-041 §4 `#write-layer-choice`): L3
/// for a project session (per-project fine-tuning), L1 for a no-project session
/// (user-machine only — L2/L3 live under a repo that is not active).
fn default_write_layer(has_project: bool) -> Layer {
    if has_project { Layer::L3 } else { Layer::L1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::settings::TreeSettings;
    use vibe_settings::loader::LayeredRaw;
    use vibe_settings::resolver::{ResolvedPrefs, resolve};
    use vibe_settings::schema::{KeyMeta, KeyType, Schema, Scope};

    /// A schema with one bool + one closed-set string (mode) key.
    fn schema() -> Schema {
        let mut s = Schema::new();
        s.register(
            KeyMeta::new("vibe.tree.flag", KeyType::Bool, Scope::User, "a flag")
                .unwrap()
                .with_default(toml::Value::Boolean(true)),
        )
        .unwrap();
        s.register(
            KeyMeta::new("vibe.tree.mode", KeyType::String, Scope::User, "mode")
                .unwrap()
                .with_default(toml::Value::String("all".into())),
        )
        .unwrap();
        s
    }

    fn resolved() -> ResolvedPrefs {
        resolve(
            LayeredRaw::default(),
            &schema(),
            toml::Table::new(),
            toml::Table::new(),
        )
    }

    fn project_ctx<'a>(prefs: &'a ResolvedPrefs, schema: &'a Schema) -> BodyCtx<'a> {
        BodyCtx {
            prefs,
            schema,
            has_project: true,
        }
    }

    #[test]
    fn default_body_derives_one_field_per_key_with_controls() {
        let prefs = resolved();
        let decl = PageDecl::new("test", "Test", "a test page")
            .with_keys(&["vibe.tree.flag", "vibe.tree.mode"]);
        let form = default_body(&decl, &project_ctx(&prefs, &schema())).form;
        assert_eq!(form.fields.len(), 2);
        assert!(matches!(form.fields[0].control, FieldControl::Toggle(_)));
        assert!(matches!(form.fields[1].control, FieldControl::Selection(_)));
        assert_eq!(form.focus, 0);
        assert_eq!(form.description, "a test page");
    }

    #[test]
    fn default_write_layer_is_l3_with_project_l1_without() {
        assert_eq!(default_write_layer(true), Layer::L3);
        assert_eq!(default_write_layer(false), Layer::L1);
    }

    #[test]
    fn move_up_down_advances_field_focus() {
        let prefs = resolved();
        let decl = PageDecl::new("test", "Test", "a test page")
            .with_keys(&["vibe.tree.flag", "vibe.tree.mode"]);
        let mut form = default_body(&decl, &project_ctx(&prefs, &schema())).form;
        assert_eq!(form.focus, 0);
        form.move_down();
        assert_eq!(form.focus, 1);
        form.move_down(); // clamped
        assert_eq!(form.focus, 1);
        form.move_up();
        assert_eq!(form.focus, 0);
        form.move_up(); // saturating_sub → 0
        assert_eq!(form.focus, 0);
    }

    #[test]
    fn cycle_write_layer_wraps_l1_l2_l3() {
        let prefs = resolved();
        let decl = PageDecl::new("test", "Test", "a test page").with_keys(&["vibe.tree.flag"]);
        let mut form = default_body(&decl, &project_ctx(&prefs, &schema())).form;
        assert_eq!(form.write_layer, Layer::L3); // project session default
        form.cycle_write_layer();
        assert_eq!(form.write_layer, Layer::L1);
        form.cycle_write_layer();
        assert_eq!(form.write_layer, Layer::L2);
        form.cycle_write_layer();
        assert_eq!(form.write_layer, Layer::L3);
    }

    #[test]
    fn layer_paths_from_env_matches_tree_settings() {
        // The form's env-derived paths must agree with TreeSettings' (same L1/L2/L3).
        let ts = TreeSettings::new();
        let paths = LayerPaths::from_env();
        assert_eq!(paths.path(Layer::L1), ts.layer_path(Layer::L1));
        assert_eq!(paths.path(Layer::L2), ts.layer_path(Layer::L2));
        assert_eq!(paths.path(Layer::L3), ts.layer_path(Layer::L3));
    }
}
