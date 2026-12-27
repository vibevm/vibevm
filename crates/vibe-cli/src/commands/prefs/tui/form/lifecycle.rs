#![deny(unsafe_code)]
//! The Configurable lifecycle — `is_modified` / `apply` / `reset` (PROP-041 §4
//! `#configurable-lifecycle`, `#write-layer-choice`). The clean-room IntelliJ
//! `Configurable` contract: a cheap `is_modified()` (form vs the captured
//! baseline), `apply()` (writes via the persist path P9a's `TreeSettings` uses,
//! to the chosen write-layer; throws a typed error on a scope-forbidden layer or
//! an invalid value), `reset()` (prefs → form). `apply` is gated on
//! `is_modified()` — the form never writes a no-op. The `clear_focused`
//! provenance-edit method (§5 `#provenance-edit`) lives in [`super::provenance_edit`].
//!
//! ## Write path (#write-layer-choice)
//!
//! `apply` mirrors [`TreeSettings::try_set`] exactly, parameterised by the
//! chosen layer: load the layer table ([`load_layer`]), set each modified dotted
//! path through the library's scope-checked gate ([`set_in_layer`] — the same
//! call the CLI `prefs set` and the tree TUI go through, so every surface
//! refuses and writes identically), diff against the schema defaults
//! ([`diff_from_default`] — only L1 drops default values),
//! and install atomically ([`write_layer`] — sibling `.tmp` + rename). Writing
//! to a layer the key's `scope` forbids is refused up front with a typed error
//! citing PROP-040 §7 (the VSCode `.vscode-overwrites-contributors` pain).
//!
//! [`TreeSettings::try_set`]: crate::commands::tree::tui::settings::TreeSettings::try_set
//! [`load_layer`]: vibe_settings::loader::load_layer
//! [`set_in_layer`]: vibe_settings::cli::set_in_layer
//! [`diff_from_default`]: vibe_settings::persist::diff_from_default
//! [`write_layer`]: vibe_settings::persist::write_layer

specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#configurable-lifecycle"
);

pub use super::apply_error::ApplyError;
use specmark::spec;
use vibe_settings::cli::{check_writable, set_in_layer};
use vibe_settings::loader::load_layer;
use vibe_settings::persist::{diff_from_default, write_layer};
use vibe_settings::resolver::ResolvedPrefs;
use vibe_settings::schema::Schema;

use super::Form;
use super::control::TextKind;

impl Form {
    pub(crate) fn change_count(&self) -> usize {
        self.fields
            .iter()
            .filter(|f| f.value() != f.baseline)
            .count()
            .max(usize::from(self.is_modified()))
    }
    /// Whether any field's editable value differs from its resolved baseline
    /// (PROP-041 §4 `#configurable-lifecycle`). Cheap: compares each control's
    /// current value to the captured baseline; no resolver call, no I/O.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#configurable-lifecycle"
    )]
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.git
            .as_ref()
            .is_some_and(|g| g.repository != g.override_active)
            || self.fields.iter().any(|f| f.value() != f.baseline)
    }

    /// Write every modified key to the chosen write-layer (PROP-041 §4
    /// `#configurable-lifecycle`, `#write-layer-choice`). Refuses a
    /// scope-forbidden layer or an invalid value with a typed error **before**
    /// writing anything (atomic intent — the form never half-applies), then
    /// writes through the same load → set-dotted → diff-from-default →
    /// atomic-write path P9a's `TreeSettings` uses. On success, updates each
    /// field's baseline so `is_modified` reads false post-apply.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#write-layer-choice"
    )]
    pub fn apply(&mut self, schema: &Schema) -> Result<(), ApplyError> {
        if self.git.is_some() {
            return self.apply_git();
        }
        self.sync_preset();
        // #configurable-lifecycle — apply is gated on is_modified; never write a no-op.
        if !self.is_modified() {
            return Ok(());
        }
        // Validate every modified field up front (scope + value shape) so the
        // write phase cannot fail mid-way and leave a partial layer on disk.
        for field in &self.fields {
            if field.value() == field.baseline {
                continue; // unmodified — skipped.
            }
            // #write-layer-choice — refuse a layer the key's scope forbids,
            // through the library gate the CLI `prefs set` uses (PROP-040 §7
            // #scope-matrix), so both surfaces refuse the same writes with the
            // same reason.
            check_writable(schema, &field.key, self.layer_for(&field.key))?;
            // An Int text field whose string is not an integer is invalid (§6
            // #validation-feedback gates apply; the inline-error render is a
            // later phase — the typed error carries the reason).
            if !field.is_valid() {
                let value = match &field.control {
                    super::control::FieldControl::Text { field, .. } => field.value().to_owned(),
                    _ => String::new(),
                };
                return Err(ApplyError::InvalidValue {
                    key: field.key.clone(),
                    value,
                    kind: int_kind_label(&field.control),
                });
            }
        }

        // An Editor form can contain both project preferences and a user-only command.
        let user = vibe_settings::loader::Layer::L1;
        self.apply_layer(schema, self.write_layer)?;
        if self.write_layer != user {
            self.apply_layer(schema, user)?;
        }

        // Update baselines so is_modified reads false post-apply (the form's
        // model is now the applied values — the Configurable contract).
        for field in &mut self.fields {
            field.baseline = field.value();
        }
        Ok(())
    }

    fn apply_layer(
        &self,
        schema: &Schema,
        layer: vibe_settings::loader::Layer,
    ) -> Result<(), ApplyError> {
        let changed = self
            .fields
            .iter()
            .filter(|f| self.layer_for(&f.key) == layer && f.value() != f.baseline);
        let path = self.paths.path(layer);
        let mut ordinary = Vec::new();
        for field in changed {
            if field.key.starts_with("agents.editor.")
                && crate::commands::prefs::tui::settings::editor::save_editor_layer(
                    path,
                    layer,
                    &field.key,
                    field.value(),
                )
                .map_err(|err| ApplyError::Write {
                    layer: layer.label().into(),
                    message: err.to_string(),
                })?
            {
                continue;
            }
            ordinary.push(field);
        }
        if ordinary.is_empty() {
            return Ok(());
        }
        let mut table = load_layer(path).map_err(|err| ApplyError::Load {
            layer: layer.label().to_owned(),
            message: err.to_string(),
        })?;
        for field in ordinary {
            let current = field.value();
            if field.key == "vibe.tree.tier" && current.as_str() == Some("auto") {
                super::provenance_edit::remove_dotted(&mut table, &field.key);
            } else {
                let current = if field.key == "vibe.tree.tier" {
                    current
                        .as_str()
                        .and_then(|value| value.parse::<i64>().ok())
                        .map(toml::Value::Integer)
                        .unwrap_or(current)
                } else {
                    current
                };
                set_in_layer(schema, &mut table, &field.key, current, layer)?;
            }
        }
        let diffed = if layer == vibe_settings::loader::Layer::L1 {
            let mut diffed = diff_from_default(&table, schema);
            if table
                .get("vibe")
                .and_then(|v| v.get("ui"))
                .and_then(|v| v.get("language"))
                .and_then(toml::Value::as_str)
                == Some("system")
            {
                set_in_layer(
                    schema,
                    &mut diffed,
                    "vibe.ui.language",
                    "system".into(),
                    layer,
                )?;
            }
            diffed
        } else {
            table
        };
        write_layer(path, &diffed, layer).map_err(|err| ApplyError::Write {
            layer: layer.label().to_owned(),
            message: err.to_string(),
        })?;

        Ok(())
    }

    /// Reload every field from the resolved prefs (PROP-041 §4
    /// `#configurable-lifecycle` — model → form). Rebuilds each control from the
    /// key's metadata + the fresh resolved value and resets the focus to the
    /// first field.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#configurable-lifecycle"
    )]
    pub fn reset(&mut self, prefs: &ResolvedPrefs) {
        if self.git.is_some() {
            return self.refresh_git();
        }
        for field in &mut self.fields {
            if field.key == super::PRESET {
                continue;
            }
            let value = super::field_value(prefs, &field.key);
            let resolved = value.as_ref();
            field.control = super::appearance_control(&field.key, &field.meta, resolved);
            field.baseline = if field.key == "vibe.tree.tier"
                || (resolved.is_none()
                    && field.meta.default.is_none()
                    && matches!(field.control, super::FieldControl::Selection(_)))
            {
                field.value()
            } else {
                resolved
                    .cloned()
                    .or_else(|| field.meta.default.clone())
                    .unwrap_or_else(|| toml::Value::String(String::new()))
            };
        }
        self.focus = 0;
        self.sync_preset();
    }
}

/// The kind label for an invalid-value error (right now only `Int` can be
/// invalid; kept as a fn so adding a kind is one line).
fn int_kind_label(control: &super::control::FieldControl) -> &'static str {
    match control {
        super::control::FieldControl::Text {
            kind: TextKind::Int,
            ..
        } => "int",
        super::control::FieldControl::Text {
            kind: TextKind::String,
            ..
        } => "string",
        super::control::FieldControl::Text {
            kind: TextKind::Enum,
            ..
        } => "enum",
        _ => "value",
    }
}

#[cfg(test)]
#[path = "editor_apply_tests.rs"]
mod tests;
