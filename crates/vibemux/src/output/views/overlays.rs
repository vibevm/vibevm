use super::*;
impl Views {
    pub(super) fn navigation(
        &mut self,
        m: &ModelSnapshot,
        sid: SessionId,
        v: desktops::View,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
    ) {
        use windows::NavIntent::*;
        let empty = Buffer::empty(b.area);
        let s = &m.sessions[&sid];
        let mut cards: Vec<_> = s
            .links
            .iter()
            .map(|l| windows::WindowCard {
                id: l.window,
                title: &m.windows[&l.window].name,
                minimized: false,
                snapshot: if Some(l.window) == s.active_window {
                    b
                } else {
                    &empty
                },
            })
            .collect();
        let (intent, layer) = match self.page {
            "windows" => (
                key.and_then(|k| self.windows.key(v, &cards, k)),
                self.windows.render(v, &cards),
            ),
            "desktops" => {
                let desks: Vec<_> = cards
                    .iter()
                    .map(|c| desktops::Desktop {
                        title: c.title,
                        snapshot: c.snapshot,
                        windows: std::slice::from_ref(c),
                    })
                    .collect();
                let rows = [desktops::Session {
                    id: sid,
                    name: &s.name,
                    desktops: &desks,
                }];
                (
                    key.and_then(|k| self.desktops.key(v, &rows, k)),
                    self.desktops.render(v, &rows),
                )
            }
            _ => {
                cards.sort_by_key(|c| Some(c.id) != s.active_window);
                let mut view = switcher::Switcher::new(&cards, false);
                for _ in 0..self.cycle {
                    view.key(KeyEvent::from(K::Tab));
                }
                if key.is_some_and(|k| k.code == K::Tab) {
                    self.cycle = (self.cycle + 1) % cards.len().max(1);
                }
                (key.and_then(|k| view.key(k)), view.render(v, b))
            }
        };
        if let Some(i) = intent {
            self.close();
            out.script = match i {
                Activate { window, .. } => Some(format!("select-window -t {window}")),
                Desktop(id, index) => m.sessions[&id]
                    .links
                    .get(index)
                    .map(|l| format!("select-window -t {}", l.window)),
                Session(id) => Some(format!("switch-client -t {id}")),
                NewDesktop(id) => Some(format!("new-window -t {id}:")),
                Search => {
                    self.page = "search";
                    None
                }
                _ => None,
            };
        } else {
            *b = layer.cells;
        }
    }
    pub(super) fn grids(
        &mut self,
        d: Display,
        b: &mut Buffer,
        key: Option<KeyEvent>,
        out: &mut Pending,
        name: &str,
    ) {
        let prefs = self
            .preferences
            .get_or_insert_with(|| VibemuxSettings::load("", "", "", "").unwrap());
        let gallery = self
            .gallery
            .get_or_insert_with(|| grids::Gallery::load(prefs));
        if self.page == "editor"
            && let Some(editor) = &mut self.editor
        {
            if let Some(effect) = key.and_then(|k| editor.key(k)) {
                match effect {
                    grid_editor::Effect::Save(layout) => {
                        if layout.save(prefs).is_ok() {
                            *gallery = grids::Gallery::load(prefs);
                        }
                        self.page = "grids";
                    }
                    grid_editor::Effect::Cancel => self.page = "grids",
                    grid_editor::Effect::Preview(_) => self.page = "slots",
                }
            }
            editor.render(b, d.tier);
            return;
        }
        if let Some(action) = key.and_then(|k| gallery.key(k.code)) {
            use grids::Action::*;
            match action {
                Apply(spec) => {
                    out.script = spec
                        .to_vmx1()
                        .map(|s| format!("select-layout '{}'", s.replace('\'', "'\\''")));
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
                        *gallery = grids::Gallery::load(prefs);
                    }
                }
                Default(_) => (),
            }
        }
        gallery.render(b, d.tier, 1, name);
    }
}
