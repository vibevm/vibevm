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
//! ([`diff_from_default`] — a key set to its default is dropped from the file),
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
        let mut changed = self
            .fields
            .iter()
            .filter(|f| self.layer_for(&f.key) == layer && f.value() != f.baseline)
            .peekable();
        if changed.peek().is_none() {
            return Ok(());
        }
        let path = self.paths.path(layer);
        let mut table = load_layer(path).map_err(|err| ApplyError::Load {
            layer: layer.label().to_owned(),
            message: err.to_string(),
        })?;
        for field in changed {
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
        let mut diffed = diff_from_default(&table, schema);
        if layer == vibe_settings::loader::Layer::L1
            && table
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
mod tests {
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
    fn system_language_is_saved_explicitly() {
        let dir = tempdir().unwrap();
        let field = field(
            "vibe.ui.language",
            KeyType::String,
            Scope::User,
            Some(&"en".into()),
        );
        let mut form = Form::for_test("Language", vec![field], Layer::L3, paths(&dir));
        form.fields[0].control.step_next();
        form.apply(&schema()).unwrap();
        let table = load_layer(&dir.path().join("l1.toml")).unwrap();
        assert_eq!(table["vibe"]["ui"]["language"].as_str(), Some("system"));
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
    fn diff_drops_a_key_set_back_to_its_default() {
        let dir = tempdir().unwrap();
        let l3 = dir.path().join("settings.local.toml");
        fs::write(&l3, "# L3 — user-project.\n[vibe.tree]\nflag = false\n").unwrap();
        let mut form = Form::for_test(
            "a page",
            vec![field(
                "vibe.tree.flag",
                KeyType::Bool,
                Scope::User,
                Some(&toml::Value::Boolean(false)),
            )],
            Layer::L3,
            paths(&dir),
        );
        if let FieldControl::Toggle(b) = &mut form.fields[0].control {
            *b = true;
        }
        form.apply(&schema()).unwrap();
        let written = fs::read_to_string(&l3).unwrap();
        assert!(
            !written.contains("flag = true"),
            "default-valued key dropped: {written}"
        );
    }
}
