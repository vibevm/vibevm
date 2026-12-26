#![deny(unsafe_code)]

//! Settings drafts never write until explicitly applied.
use super::*;
use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::{SyntaxTheme, Tier};
use rat_salsa::Control;
use ratatui_crossterm::crossterm::event::KeyCode;
pub(super) fn language(prefs: &ResolvedPrefs) -> UiLang {
    if prefs.get("vibe.ui.language").and_then(toml::Value::as_str) == Some("ru") {
        UiLang::Ru
    } else {
        UiLang::En
    }
}
impl PrefsApp {
    pub(crate) fn captures_keys(&self) -> bool {
        self.danger_open()
            || self.agent_captures()
            || self.dialog.is_some()
            || self.search.is_some()
            || self.lint.is_some()
            || (self.form_focused
                && self.form.as_ref().is_some_and(|f| {
                    f.provenance_open
                        || f.focused_field()
                            .is_some_and(|field| field.control.is_text())
                }))
    }
    pub(crate) fn has_unsaved_changes(&self) -> bool {
        self.vibemux.dirty() > 0
            || self.agents.dirty > 0
            || self.form.as_ref().is_some_and(|f| f.is_modified())
    }
    pub(crate) fn mouse_unsaved_choice(&mut self, choice: usize) -> bool {
        if let Some((_, i)) = &mut self.dialog
            && choice < 3
        {
            *i = choice;
            true
        } else {
            false
        }
    }
    pub(crate) fn unsaved_choice(&self) -> Option<usize> {
        self.dialog.map(|(_, i)| i)
    }
    pub(crate) fn preview_leaf(&mut self) {
        let id = self.selected_leaf();
        match id {
            Some(id) if self.open_page.as_ref() != Some(&id) => self.open_page_by_id(&id),
            None => self.close_page(),
            _ => {}
        }
        self.form_focused = false;
    }
    pub(super) fn appearance_target(&self) -> Option<&'static str> {
        let form = self.form.as_ref()?;
        let page = super::super::form::appearance::Page::of(form)?;
        page.target(&self.theme)
    }

    pub(in crate::commands::prefs::tui) fn apply_appearance_match(&mut self) -> bool {
        use super::super::form::control::FieldControl;
        let Some(target) = self.appearance_target() else {
            return false;
        };
        let Some(FieldControl::Selection(selection)) = self
            .form
            .as_mut()
            .and_then(|f| f.focused_field_mut())
            .map(|field| &mut field.control)
        else {
            return false;
        };
        selection.select_option(target);
        self.refresh_appearance();
        true
    }

    pub(in crate::commands::prefs::tui) fn refresh_appearance(&mut self) {
        self.theme = build_theme(&self.prefs);

        let Some(form) = self.form.as_mut() else {
            return;
        };
        form.sync_preset();
        let mut palette = tree_settings::parse_palette(
            self.prefs
                .get(tree_settings::KEY_PALETTE)
                .and_then(toml::Value::as_str),
        );
        let mut syntax = self.theme.syntax_theme();
        let mut tier = self.theme.tier();
        for field in &form.fields {
            let v = field.control.current_value();
            match field.key.as_str() {
                tree_settings::KEY_PALETTE => palette = tree_settings::parse_palette(v.as_str()),
                tree_settings::KEY_SYNTAX_THEME => {
                    syntax = v
                        .as_str()
                        .map(SyntaxTheme::parse_or_default)
                        .unwrap_or_default();
                }
                tree_settings::KEY_TIER => {
                    tier = match v.as_str() {
                        Some("auto") => tree_settings::detect_env_tier(),
                        Some("0") => Tier::T0,
                        Some("1") => Tier::T1,
                        Some("2") => Tier::T2,
                        Some("3") => Tier::T3,
                        _ => tier,
                    }
                }
                "vibe.ui.language" => {
                    self.lang = match v.as_str() {
                        Some("ru") => UiLang::Ru,
                        Some("en") => UiLang::En,
                        _ => crate::commands::tg_i18n::current_lang(),
                    }
                }
                _ => {}
            }
        }
        if (palette.label(), syntax, tier)
            != (
                self.theme.palette_name(),
                self.theme.syntax_theme(),
                self.theme.tier(),
            )
        {
            self.theme = Theme::new_with_syntax(palette, syntax, tier);
        }
    }
    pub(in crate::commands::prefs::tui) fn save(&mut self) -> bool {
        if self.vibemux.dirty() > 0 {
            return self.save_mux();
        }
        let Some(f) = self.form.as_mut() else {
            return true;
        };
        if f.has_blocking_error() {
            self.flash = Some(
                self.lang
                    .tr(
                        "Check the highlighted value",
                        "Проверьте выделенное значение",
                    )
                    .into(),
            );
            return false;
        }
        let result = f
            .apply(&self.schema)
            .map_err(anyhow::Error::from)
            .and_then(|_| f.reload(&self.schema));
        match result {
            Ok(prefs) => {
                if f.is_modified() {
                    self.recent
                        .insert(0, self.open_page.clone().unwrap_or_default());
                    self.recent.truncate(3);
                }
                self.prefs = prefs;
                f.reset(&self.prefs);
                self.bodies.clear();
                self.refresh_appearance();
                self.rebuild_keep_selection();
                self.flash = Some(self.lang.tr("✓ Saved", "✓ Сохранено").into());
                true
            }
            Err(e) => {
                self.flash = Some(format!(
                    "{}: {e}",
                    self.lang.tr("Save failed", "Не удалось сохранить")
                ));
                false
            }
        }
    }
    pub(in crate::commands::prefs::tui) fn request_leave(
        &mut self,
        quit: bool,
    ) -> Control<super::super::AppEvent> {
        if self.has_unsaved_changes() {
            self.dialog = Some((quit, 2));
            Control::Changed
        } else if quit {
            Control::Quit
        } else {
            self.close_page();
            self.preview_leaf();
            Control::Changed
        }
    }
    pub(in crate::commands::prefs::tui) fn dialog_key(
        &mut self,
        key: KeyCode,
    ) -> Control<super::super::AppEvent> {
        let Some((quit, mut i)) = self.dialog else {
            return Control::Unchanged;
        };
        match key {
            KeyCode::Up | KeyCode::Left => i = (i + 2) % 3,
            KeyCode::Down | KeyCode::Right | KeyCode::Tab => i = (i + 1) % 3,
            KeyCode::Esc => {
                self.dialog = None;
                return Control::Changed;
            }
            KeyCode::Enter => {
                self.dialog = None;
                if i == 2 {
                    return Control::Changed;
                }
                if i == 0 && !self.save() {
                    return Control::Changed;
                }
                if i == 0 {
                    self.agents.save();
                }
                if i == 1 {
                    self.vibemux.discard();
                    self.agents.discard();
                    if let Some(form) = self.form.as_mut() {
                        form.reset(&self.prefs);
                    }
                    self.refresh_appearance();
                }
                return self.request_leave(quit);
            }
            _ => return Control::Unchanged,
        }
        self.dialog = Some((quit, i));
        Control::Changed
    }
}
