#![deny(unsafe_code)]
use super::*;
use std::path::PathBuf;
use vibe_agents::browser::{
    Find, Route,
    session::{self, Session},
};

#[derive(Default)]
pub(super) struct Pane {
    root: Option<(PathBuf, String)>,
    replace: bool,
    cycling: bool,
    displayed: Option<u64>,
}
impl Pane {
    fn preferences(&self) -> serde_json::Value {
        self.root()
            .map(|(_, tree)| vibe_agents::browser::preferences_for(tree.as_ref()))
            .unwrap_or_else(vibe_agents::browser::preferences)
    }
    pub(super) fn root(&self) -> Option<(PathBuf, String)> {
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
fn search_page(nodes: &[serde_json::Value], find: &mut Find, query: &str) -> Option<usize> {
    let mut text = String::new();
    let mut starts = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        if node["ignored"] == true || node["role"]["value"] == "RootWebArea" {
            continue;
        }
        if let Some(name) = node["name"]["value"].as_str().filter(|v| !v.is_empty()) {
            if !text.is_empty() {
                text.push(' ');
            }
            starts.push((text.len(), i));
            text.push_str(name);
        }
    }
    let current = find.current;
    let same = find.query == query;
    find.search(query, &text);
    if same && current < find.matches.len() {
        find.current = current;
    }
    let offset = *find.matches.get(find.current)?;
    starts
        .into_iter()
        .rev()
        .find(|(start, _)| *start <= offset)
        .map(|(_, i)| i)
}
impl Preview {
    pub(in super::super) fn for_session(dir: PathBuf, tree: &str) -> Self {
        let mut view = Self::default();
        view.live.root = Some((dir, tree.into()));
        view
    }

    pub(super) fn bound(&self) -> bool {
        self.live.root.is_some()
    }
    pub(super) fn handle(&mut self, key: &str) -> Option<Intent> {
        let (dir, tree) = self.live.root()?;
        session::transaction(&dir, &tree, |_, s| self.route(s, key))
            .ok()
            .flatten()
    }
    pub(in super::super) fn escape(&mut self) -> bool {
        let Some((dir, tree)) = self.live.root() else {
            return false;
        };
        session::transaction(&dir, &tree, |_, s| {
            let Some(tab) = s.tabs.current().and_then(|id| s.tabs.page(id).ok()) else {
                return false;
            };
            if tab.entered {
                tab.entered = false;
                s.gate.entered = false;
                return true;
            }
            if tab.address.is_some() || tab.find.as_ref().is_some_and(|f| f.focused) {
                self.route(s, "Esc");
                return true;
            }
            false
        })
        .unwrap_or(false)
    }
    pub(super) fn route(&mut self, s: &mut Session, key: &str) -> Option<Intent> {
        use vibe_agents::browser::gate::{Approval, Caller};
        if matches!(key, "Esc" | "Enter" | "Ctrl+L") {
            self.history = false;
        }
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
        if key.starts_with("tab:")
            || matches!(
                key,
                "Ctrl+Tab" | "Ctrl+Shift+Tab" | "Ctrl+F" | "F7" | "Esc" | "Ctrl+L"
            )
        {
            self.live.cycling = false;
        }
        if (key == "Ctrl+T" || (key == "Home" && s.tabs.current().is_none()))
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
            self.window.tools_focus = false;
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
        let tab = s.tabs.page(id).ok()?;
        let nodes = s.pages.get(&id).map_or(&[][..], |p| p.nodes.as_slice());
        let finding =
            !tab.entered && tab.address.is_none() && tab.find.as_ref().is_some_and(|f| f.focused);
        // Keep n/N typeable until the first navigation command.
        let key = match key {
            "n" if finding && self.live.cycling => "Enter",
            "N" if finding && self.live.cycling => "Shift+Enter",
            "Shift+Enter" if tab.address.is_some() => "Enter",
            _ => key,
        };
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
                self.live.cycling = false;
                if let Some(i) = search_page(nodes, find, &query) {
                    self.window.scroll = i;
                }
                return None;
            }
        }
        let before = tab.url().to_owned();
        let root = self.live.root();
        let tree = root.as_ref().map(|(_, tree)| std::path::Path::new(tree));
        let route = if key == "Enter" && !tab.entered && tab.address.is_some() {
            tab.submit_address(&self.live.preferences()).ok()?;
            Route::Handled
        } else {
            tab.key_in(
                key,
                true,
                self.window.tools_focus && tab.inspector_on_stage,
                tree,
            )
        };
        s.gate.entered = tab.entered;
        self.live.replace = key == "Ctrl+L";
        self.inspector = tab.inspector_on_stage;
        if !self.inspector || matches!(key, "Ctrl+F" | "F7" | "Ctrl+L") {
            self.window.tools_focus = false;
        } else if matches!(key, "Shift+F12" | "Ctrl+Z") {
            self.window.tools_focus = true;
        }
        if finding && matches!(key, "Enter" | "Shift+Enter" | "Up" | "F3" | "Ctrl+G") {
            self.live.cycling = true;
            let find = tab.find.as_mut()?;
            let query = find.query.clone();
            if let Some(i) = search_page(nodes, find, &query) {
                self.window.scroll = i;
            }
            return None;
        }
        match route {
            Route::Reload => {
                tab.reload(tree?).ok()?;
            }
            Route::Boundary(end) => {
                self.window.scroll = if end { self.window.max_scroll } else { 0 }
            }
            Route::Scroll(down) => {
                let step = self.window.hits.len().max(1);
                self.window.scroll = if down {
                    self.window
                        .scroll
                        .saturating_add(step)
                        .min(self.window.max_scroll)
                } else {
                    self.window.scroll.saturating_sub(step)
                };
            }
            _ => (),
        }
        if tab.url() != before || route == Route::Reload {
            self.window.scroll = 0;
            self.selected = false;
            s.pages.remove(&id);
        }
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
                self.window.tools_focus = true;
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
            self.window.tools_focus = false;
            self.live.displayed = id;
            self.selected = false;
        }
        self.render_session(&s, &tree, b, t, l, a, ascii);
        self.draw_history(&s, b, t, l, a);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use vibe_agents::browser::gate::{Agent, Caller, Class};
    #[test]
    fn find_cycles_visible_nodes_and_closes() {
        let mut s = Session::default();
        let id = s.tabs.open("localhost:8080", None, 0).unwrap().unwrap();
        s.pages.entry(id).or_default().nodes = ["é one", "one", "one", "one"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| serde_json::json!({"name":{"value":name},"ignored":i==1}))
            .collect();
        let mut preview = Preview::default();
        for key in ["Ctrl+F", "o", "n", "e"] {
            preview.route(&mut s, key);
        }
        for (key, current, node) in [
            ("Enter", 1, 2),
            ("n", 2, 3),
            ("n", 0, 0),
            ("Shift+Enter", 2, 3),
            ("N", 1, 2),
        ] {
            preview.route(&mut s, key);
            let find = s.tabs.page(id).unwrap().find.as_ref().unwrap();
            assert_eq!(find.query, "one");
            assert_eq!(find.matches.len(), 3);
            assert_eq!((find.current, preview.window.scroll), (current, node));
        }
        preview.route(&mut s, "Esc");
        assert!(s.tabs.page(id).unwrap().find.is_none());
    }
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

#[test]
fn history_paging_reload_and_tools() {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path();
    let path = tree.join("local.html");
    std::fs::write(&path, "hello").unwrap();
    let url = format!("file://{}", path.display());
    let mut s = Session::default();
    let id = s.tabs.open_in(tree, &url).unwrap();
    s.tabs
        .page(id)
        .unwrap()
        .navigate("localhost:8000", false)
        .unwrap();
    let mut v = Preview::for_session(tree.into(), tree.to_str().unwrap());
    v.route(&mut s, "Backspace");
    assert_eq!(s.tabs.page(id).unwrap().url(), url);
    v.window.max_scroll = 9;
    for (key, n) in [("PgDn", 1), ("End", 9), ("PgUp", 8), ("Home", 0)] {
        v.route(&mut s, key);
        assert_eq!(v.window.scroll, n);
    }
    s.pages.entry(id).or_default();
    v.route(&mut s, "Ctrl+R");
    assert!(!s.pages.contains_key(&id));
    v.route(&mut s, "Shift+F12");
    assert!(v.inspector);
    v.click(0, 0);
    v.route(&mut s, "Ctrl+W");
    assert!(v.inspector);
    v.window.tools = Rect::new(1, 1, 5, 2);
    v.click(2, 1);
    v.route(&mut s, "Ctrl+W");
    assert!(!v.inspector);
    s.gate.driver = Some("Alex".into());
    let a = Rect::new(0, 0, 120, 36);
    let mut b = Buffer::empty(a);
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    v.render_session(
        &s,
        "tree",
        &mut b,
        &Theme::new(PaletteName::MisanthropicDark, Tier::T3),
        UiLang::Ru,
        Rect { height: 33, ..a },
        false,
    );
    assert!(
        b.content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .contains("ведёт")
    );
}
