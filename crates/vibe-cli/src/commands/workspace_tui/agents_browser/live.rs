#![deny(unsafe_code)]
use super::*;
use std::path::PathBuf;
use vibe_agents::browser::{
    Route,
    session::{self, Session},
};

#[derive(Default)]
pub(super) struct Pane {
    root: Option<(PathBuf, String)>,
    replace: bool,
    displayed: Option<u64>,
}
impl Pane {
    fn root(&self) -> Option<(PathBuf, String)> {
        if self.root.is_some() {
            return self.root.clone();
        }
        Some((
            crate::commands::agents::state_dir().ok()?,
            std::env::current_dir()
                .ok()?
                .canonicalize()
                .ok()?
                .to_str()?
                .into(),
        ))
    }
}
fn page_text(s: &Session, id: u64) -> String {
    s.pages
        .get(&id)
        .into_iter()
        .flat_map(|p| &p.nodes)
        .filter_map(|n| n["name"]["value"].as_str())
        .collect::<Vec<_>>()
        .join(" ")
}
impl Preview {
    #[cfg(test)]
    pub(in super::super) fn for_session(dir: PathBuf, tree: &str) -> Self {
        let mut view = Self::default();
        view.live.root = Some((dir, tree.into()));
        view
    }

    pub(super) fn handle(&mut self, key: &str) -> Option<Intent> {
        let (dir, tree) = self.live.root()?;
        session::transaction(&dir, &tree, |_, s| self.route(s, key))
            .ok()
            .flatten()
    }
    fn route(&mut self, s: &mut Session, key: &str) -> Option<Intent> {
        use vibe_agents::browser::gate::{Approval, Caller};
        if matches!(key, "1" | "2" | "3")
            && let Some((a, class, kind)) = s.pending.take()
        {
            let answer = match key {
                "1" => Approval::Yes,
                "2" => Approval::Always,
                _ => Approval::No,
            };
            if s.gate
                .admit(Caller::Automation(&a), &a.tree, class, &kind, Some(answer))
                .is_ok()
            {
                s.controlling = Some(a);
            }
            return None;
        }
        if key == "F8" {
            if let Some((a, _, _)) = s.pending.take() {
                s.gate.interrupt(&a);
            }
            if let Some(agent) = s.controlling.take() {
                s.gate.interrupt(&agent);
            }
            return None;
        }
        if key == "Ctrl+T"
            && !s
                .tabs
                .list()
                .any(|(i, t)| Some(*i) == s.tabs.current() && t.entered)
        {
            let id = s.tabs.home(&vibe_agents::browser::preferences()).ok()??;
            s.pages.entry(id).or_default();
            self.selected = false;
            return None;
        }
        let id = s.tabs.current()?;
        if self.live.displayed != Some(id) {
            self.selected = false;
            self.live.displayed = Some(id);
        }
        if !s.tabs.page(id).ok()?.entered && matches!(key, "Ctrl+Tab" | "Ctrl+Shift+Tab") {
            let ids: Vec<_> = s.tabs.list().map(|(id, _)| *id).collect();
            let i = ids.iter().position(|v| *v == id)?;
            let next = ids[(i + if key == "Ctrl+Tab" { 1 } else { ids.len() - 1 }) % ids.len()];
            s.tabs.switch(next).ok()?;
            self.selected = false;
            self.live.replace = false;
            self.inspector = s.tabs.page(next).ok()?.inspector_on_stage;
            return None;
        }
        let text = page_text(s, id);
        let tab = s.tabs.page(id).ok()?;
        let edit = key.chars().count() == 1 || key == "Backspace";
        if !tab.entered && edit {
            let mut change = |v: &mut String| {
                if std::mem::take(&mut self.live.replace) {
                    v.clear();
                }
                if key == "Backspace" {
                    v.pop();
                } else {
                    v.push_str(key);
                }
            };
            if let Some(bar) = &mut tab.address {
                change(&mut bar.text);
                return None;
            }
            if let Some(find) = tab.find.as_mut().filter(|f| f.focused) {
                let mut query = find.query.clone();
                change(&mut query);
                find.search(&query, &text);
                return None;
            }
        }
        let before = tab.url().to_owned();
        let route = tab.key(key, true, false);
        s.gate.entered = tab.entered;
        if tab.url() != before {
            self.selected = false;
            s.pages.remove(&id);
        }
        self.live.replace = key == "Ctrl+L";
        self.inspector = tab.inspector_on_stage;
        if route != Route::Desk || !self.selected {
            return None;
        }
        match key {
            "P" | "В" => Some(Intent::Pocket),
            "Q" | "Ц" => Some(Intent::Quote),
            "O" | "О" => {
                tab.inspector = true;
                tab.inspector_on_stage = true;
                self.inspector = true;
                Some(Intent::Elements)
            }
            _ => None,
        }
    }
    pub(super) fn draw_live(&mut self, b: &mut Buffer, t: &Theme, l: UiLang, a: Rect, ascii: bool) {
        self.button = Rect::default();
        let Some((dir, tree)) = self.live.root() else {
            return;
        };
        let Ok(s) = session::read(&dir, &tree) else {
            return;
        };
        let id = s.tabs.current();
        if self.live.displayed != id {
            self.live.displayed = id;
            self.selected = false;
        }
        let clean = |v: &str| super::super::agents_bridge::display_text(v, ascii, l);
        let status = if let Some(name) = &s.gate.waiting {
            format!("{name} {}", l.tr("waiting", "ждёт"))
        } else if let Some(name) = &s.gate.driver {
            super::driver_title(l, name)
        } else {
            String::new()
        };
        let r = Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::styled(
                    l.tr(" Browser ", " Браузер "),
                    t.role_fg_bold(Role::Text),
                ),
                right_title: Some(Line::styled(clean(&status), t.role_fg(Role::Iris))),
                bottom_right: None,
                border_style: t.role_fg(Role::Iris),
                bg: t.base(),
                rounded: true,
                focused: true,
                inset_x: 1,
            },
            t,
            b,
        )
        .inner;
        if r.height < 4 || r.width == 0 {
            return;
        }
        let prefs = vibe_agents::browser::preferences();
        let tabs = s
            .tabs
            .list()
            .map(|(i, tab)| {
                format!(
                    "{}{} {}",
                    if Some(*i) == id { "*" } else { "" },
                    i,
                    tab.label(&tree, &prefs)
                )
            })
            .collect::<Vec<_>>()
            .join("  ");
        let mut line = |y: u16, v: &str, role| {
            b.set_stringn(r.x, r.y + y, clean(v), r.width as usize, t.role_fg(role));
        };
        line(0, &tabs, Role::Text);
        if let Some((a, class, kind)) = &s.pending {
            line(
                r.height - 1,
                &format!(
                    "{} {class:?} {kind} · {}",
                    a.name,
                    l.tr("1 Yes · 2 Always · 3 No", "1 Да · 2 Всегда · 3 Нет")
                ),
                Role::Gold,
            );
        }
        let Some((id, tab)) = s.tabs.list().find(|(i, _)| Some(**i) == id) else {
            line(1, l.tr("No tabs", "Нет вкладок"), Role::Muted);
            return;
        };
        line(
            1,
            tab.address.as_ref().map_or(tab.url(), |a| a.selected()),
            Role::Foam,
        );
        let text = page_text(&s, *id);
        if !text.is_empty() {
            self.button = Rect::new(r.x, r.y + 2, r.width, 1);
            line(
                2,
                &text,
                if self.selected {
                    Role::Gold
                } else {
                    Role::Text
                },
            );
        }
        self.inspector = tab.inspector_on_stage;
        if self.inspector {
            let page = s.pages.get(id);
            line(
                r.height - 2,
                &format!(
                    "DevTools · {} {} · {} {}",
                    l.tr("Console", "Консоль"),
                    page.map_or(0, |p| p.console.len()),
                    l.tr("Network", "Сеть"),
                    page.map_or(0, |p| p.network.len())
                ),
                Role::Iris,
            );
        }
        if s.pending.is_none()
            && let Some(f) = &tab.find
        {
            line(
                r.height - 1,
                &format!(
                    "{}: {} · {}/{}",
                    l.tr("Find", "Найти"),
                    f.query,
                    if f.matches.is_empty() {
                        0
                    } else {
                        f.current + 1
                    },
                    f.matches.len()
                ),
                Role::Gold,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use vibe_agents::browser::gate::{Agent, Caller, Class};
    #[test]
    fn page_scoped_controls() {
        let mut s = Session::default();
        s.tabs.open("localhost:8080", None, 0).unwrap();
        s.tabs.open("localhost:5173", None, 0).unwrap();
        let mut preview = Preview::default();
        preview.route(&mut s, "Ctrl+L");
        for c in "localhost:9000".chars() {
            preview.route(&mut s, &c.to_string());
        }
        preview.route(&mut s, "Enter");
        assert_eq!(s.tabs.page(2).unwrap().url(), "http://localhost:9000");
        preview.route(&mut s, "F7");
        preview.route(&mut s, "a");
        preview.route(&mut s, "Ctrl+Tab");
        preview.route(&mut s, "Esc");
        assert_eq!(s.tabs.page(2).unwrap().find.as_ref().unwrap().query, "a");
        preview.route(&mut s, "Ctrl+Shift+Tab");
        preview.route(&mut s, "Esc");
        assert!(s.tabs.page(2).unwrap().find.is_none());
        preview.route(&mut s, "Shift+F12");
        assert!(s.tabs.page(2).unwrap().inspector);
        preview.selected = true;
        assert_eq!(preview.route(&mut s, "В"), Some(Intent::Pocket));
        assert_eq!(preview.route(&mut s, "Ц"), Some(Intent::Quote));
        let agent = Agent {
            name: "a".into(),
            tree: "t".into(),
            turn: 2,
        };
        s.gate.enable(true);
        s.controlling = Some(agent.clone());
        preview.route(&mut s, "F8");
        assert_eq!(
            s.gate.admit(
                Caller::Automation(&agent),
                "t",
                Class::Observe,
                "tabs",
                None
            ),
            Err(vibe_agents::browser::Error::Cancelled)
        );
    }
}
