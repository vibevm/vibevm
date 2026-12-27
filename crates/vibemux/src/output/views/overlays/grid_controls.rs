#![deny(unsafe_code)]
use super::*;
impl Views {
    pub(in crate::output::views) fn grids(
        &mut self,
        d: Display,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
        name: &str,
        targets: &[PaneId],
    ) {
        if self.preferences.is_none() || self.settings.is_none() {
            self.load_path(d, self.config.path.clone());
        }
        let prefs = self.preferences.as_mut().unwrap();
        let gallery = self
            .gallery
            .get_or_insert_with(|| grids::Gallery::load_in(prefs, d.lang));
        let mut changed = false;
        if self.page == "editor"
            && let Some(editor) = &mut self.editor
        {
            if let Some(effect) = key.and_then(|k| editor.key(k)) {
                match effect {
                    grid_editor::Effect::Save(layout) => {
                        if layout.save(prefs).is_ok() {
                            *gallery = grids::Gallery::load_in(prefs, d.lang);
                            changed = true;
                        }
                        self.page = "grids";
                    }
                    grid_editor::Effect::Cancel => self.page = "grids",
                    grid_editor::Effect::Preview(_) => self.page = "slots",
                }
            }
            editor.render(b, d.tier);
        } else {
            if let Some(action) = key.and_then(|k| gallery.key(k.code)) {
                use grids::Action::*;
                match action {
                    Apply(spec) => {
                        out.script = spec
                            .to_vmx1()
                            .map(|s| format!("select-layout '{}'", s.replace('\'', "'\\''")));
                        launch::grid_commands(prefs, &spec, targets, out);
                        self.close();
                        return;
                    }
                    Edit(layout) => {
                        self.editor = grid_editor::Editor::new(layout);
                        self.page = "editor";
                    }
                    New => {
                        let mut layout = gallery.grids[gallery.selected].clone();
                        layout.spec.name = "New".into();
                        layout.spec.id = "new".into();
                        self.editor = grid_editor::Editor::new(layout);
                        self.page = "editor";
                    }
                    Back => {
                        self.close();
                        return;
                    }
                    Delete(id) => {
                        if prefs.remove_grid(&id).is_ok() {
                            *gallery = grids::Gallery::load_in(prefs, d.lang);
                            changed = true;
                        }
                    }
                    Default(id) => {
                        if let Some(page) = &mut self.settings {
                            page.controls
                                .values
                                .insert(settings::Setting::DefaultGrid.descriptor().key, id);
                        }
                    }
                }
            }
            gallery.render(b, d.tier, 1, name);
            if gallery.query.is_none() {
                self.grid_trust(d, b, key);
            }
        }
        if changed && self.persist_preferences().is_err() {
            self.config.error = true;
        }
    }
}
