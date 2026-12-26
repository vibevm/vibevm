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
    fn preferences(&self) -> serde_json::Value {
        self.root()
            .map(|(_, tree)| vibe_agents::browser::preferences_for(tree.as_ref()))
            .unwrap_or_else(vibe_agents::browser::preferences)
    }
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
        if matches!(key, "Ctrl+T" | "Home")
            && !s
                .tabs
                .list()
                .any(|(i, t)| Some(*i) == s.tabs.current() && t.entered)
        {
            let id = s.tabs.home(&self.live.preferences()).ok()??;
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
        if let Some(next) = key.strip_prefix("tab:").and_then(|v| v.parse().ok())
            && !s.tabs.page(id).ok()?.entered
        {
            s.tabs.switch(next).ok()?;
            self.selected = false;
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
        let route = if key == "Enter" && !tab.entered && tab.address.is_some() {
            tab.submit_address(&self.live.preferences()).ok()?;
            Route::Handled
        } else {
            tab.key(key, true, false)
        };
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
            self.window.scroll = 0;
            self.live.displayed = id;
            self.selected = false;
        }
        self.render_session(&s, &tree, b, t, l, a, ascii);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use vibe_agents::browser::gate::{Agent, Caller, Class};
    #[test]
    fn workspace_home_and_search() {
        let root = tempfile::tempdir().unwrap();
        let settings = root.path().join(".vibe");
        std::fs::create_dir(&settings).unwrap();
        let mut preview = Preview::for_session(root.path().into(), root.path().to_str().unwrap());
        let mut s = Session::default();
        for (key, engine, host) in [
            ("Home", "bing", "www.bing.com"),
            ("Ctrl+T", "kagi", "kagi.com"),
        ] {
            let url = format!("https://{engine}.example.org");
            std::fs::write(
                settings.join("settings.toml"),
                format!(
                    "[agents.browser]\nhome_page=\"{url}\"\ndefault_search_engine=\"{engine}\"\n"
                ),
            )
            .unwrap();
            preview.route(&mut s, key);
            let id = s.tabs.current().unwrap();
            assert_eq!(s.tabs.page(id).unwrap().url(), url);
            preview.route(&mut s, "Ctrl+L");
            for c in "a b".chars() {
                preview.route(&mut s, &c.to_string());
            }
            preview.route(&mut s, "Enter");
            assert_eq!(
                s.tabs.page(id).unwrap().url(),
                format!("https://{host}/search?q=%61%20%62")
            );
            assert!(!s.pages.contains_key(&id));
        }
    }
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
