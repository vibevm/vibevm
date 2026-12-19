#![deny(unsafe_code)]

use super::PrefsApp;
use crate::commands::prefs::tui::form::control::FieldControl;

impl PrefsApp {
    pub(crate) fn mouse_action_key(
        &mut self,
        action: u8,
    ) -> Option<ratatui_crossterm::crossterm::event::KeyEvent> {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        if self.mouse_blocked() {
            return None;
        }
        let event = match action {
            0 if self.form.is_some() => KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            1 if self.form.is_some() => KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL),
            2 if !self.has_unsaved_changes()
                && self
                    .open_page
                    .as_ref()
                    .is_some_and(|id| id.starts_with("vibe.prefs.spot.")) =>
            {
                KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)
            }
            3 if self.appearance_target().is_some() => {
                KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE)
            }
            4 if self
                .form
                .as_ref()
                .and_then(|f| f.focused_field())
                .is_some_and(|f| !f.control.is_text()) =>
            {
                KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE)
            }
            _ => return None,
        };
        self.form_focused = true;
        Some(event)
    }

    fn mouse_blocked(&self) -> bool {
        self.dialog.is_some() || self.search.is_some() || self.lint.is_some()
    }

    pub(crate) fn mouse_focus(&mut self, pane: u8) -> bool {
        if self.mouse_blocked() || pane > 1 {
            return false;
        }
        self.form_focused = pane == 1;
        true
    }

    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if self.mouse_blocked() || pane != 0 || index >= self.rows.len() {
            return false;
        }
        // Never replace an unsaved draft by clicking another page.
        if self.has_unsaved_changes() && self.table.selected() != Some(index) {
            return false;
        }
        self.table.select(Some(index));
        if self.selected_row().is_some_and(|row| row.is_openable()) {
            self.open_selected();
        }
        self.form_focused = false;
        true
    }

    pub(crate) fn mouse_field(&mut self, index: usize, option: Option<usize>) -> bool {
        if self.mouse_blocked() {
            return false;
        }
        let Some(form) = self.form.as_mut() else {
            return false;
        };
        if index >= form.fields.len() {
            return false;
        }
        form.focus = index;
        self.form_focused = true;
        if let Some(option) = option {
            match &mut form.fields[index].control {
                FieldControl::Toggle(value) => *value = !*value,
                FieldControl::Selection(selection) => {
                    if option >= selection.options().len() {
                        return false;
                    }
                    let desired = selection.options()[option].clone();
                    selection.select_option(&desired);
                }
                _ => {}
            }
        }
        self.refresh_appearance();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::prefs::tui::state::PrefsCtx;
    use vibe_settings::{
        loader::LayeredRaw,
        resolver::resolve,
        schema::{KeyMeta, KeyType, Schema, Scope},
    };

    #[test]
    fn radio_click_previews_and_dirty_draft_cannot_be_replaced() {
        let mut schema = Schema::new();
        schema
            .register(
                KeyMeta::new("vibe.tree.palette", KeyType::String, Scope::User, "palette")
                    .unwrap()
                    .with_default(toml::Value::String("rose-pine".into())),
            )
            .unwrap();
        let prefs = resolve(
            LayeredRaw::default(),
            &schema,
            toml::Table::new(),
            toml::Table::new(),
        );
        let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
        app.open_page_focused("vibe.prefs.appearance.palette", "vibe.tree.palette");
        let index = app.form.as_ref().unwrap().focus;
        let before = app.form.as_ref().unwrap().fields[index]
            .control
            .current_value();
        assert!(app.mouse_field(index, Some(1)));
        assert_ne!(
            app.form.as_ref().unwrap().fields[index]
                .control
                .current_value(),
            before
        );
        assert!(app.has_unsaved_changes());
        let selected = app.table.selected();
        let other = if selected == Some(0) { 1 } else { 0 };
        assert!(!app.mouse_select(0, other));
        assert_eq!(app.table.selected(), selected);
        assert!(!app.mouse_field(usize::MAX, Some(0)));
        assert!(app.mouse_action_key(2).is_none());
        assert_eq!(
            app.mouse_action_key(0).unwrap().code,
            ratatui_crossterm::crossterm::event::KeyCode::Char('s')
        );
        assert_eq!(
            app.mouse_action_key(1).unwrap().code,
            ratatui_crossterm::crossterm::event::KeyCode::Char('l')
        );
        for (width, height) in [(80, 24), (160, 40)] {
            use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
            use ratatui_core::{buffer::Buffer, layout::Rect};
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            let mut hits = HitMap::default();
            crate::commands::prefs::tui::render::draw_with_hits(
                area, &mut buf, &mut app, &mut hits,
            );
            for action in [0, 1] {
                assert!((0..height).any(|y| {
                    (0..width).any(|x| hits.hit(x, y) == Some(HitTarget::SettingsAction(action)))
                }));
            }
            app.dialog = Some((false, 0));
            assert!(app.mouse_action_key(0).is_none());
            hits.clear();
            crate::commands::prefs::tui::render::draw_with_hits(
                area, &mut buf, &mut app, &mut hits,
            );
            assert_eq!(hits.hit(0, 0), Some(HitTarget::Block));
            assert!(!(0..height).any(|y| {
                (0..width).any(|x| matches!(hits.hit(x, y), Some(HitTarget::SettingsAction(_))))
            }));
            app.dialog = None;
        }
    }
}
