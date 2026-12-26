#![deny(unsafe_code)]
use super::super::{agents_pult::Pult, agents_stage::hint_mode::Hit};
use super::*;
use vibe_agents::browser::session::{self, Session};

fn captured(s: &Session) -> bool {
    s.pending.is_some()
        || s.tabs.list().any(|(id, t)| {
            Some(*id) == s.tabs.current()
                && (t.entered || t.address.is_some() || t.find.as_ref().is_some_and(|f| f.focused))
        })
}
impl Preview {
    pub(in super::super) fn shortcut_captured(&self) -> bool {
        self.live
            .root()
            .and_then(|(dir, tree)| session::read(&dir, &tree).ok())
            .is_none_or(|s| captured(&s))
    }
    fn command(&mut self, name: &str) -> bool {
        let Some((dir, tree)) = self.live.root() else {
            return false;
        };
        session::transaction(&dir, &tree, |_, s| {
            if captured(s) {
                return false;
            }
            if name == "tabs.new.browser" {
                self.route(s, "Ctrl+T");
                return s.tabs.current().is_some();
            }
            let Some(id) = s.tabs.current() else {
                return false;
            };
            let key = match name {
                "browser.show.history" | "browser.address" => "Ctrl+L",
                "browser.find" => "Ctrl+F",
                "browser.back" => "Backspace",
                "browser.forward" => "Shift+Backspace",
                "browser.reload" | "browser.hard.reload" => "Ctrl+R",
                _ => return false,
            };
            self.route(s, key);
            self.history = name == "browser.show.history";
            // Reload drops the saved page; hard reload also resets local inspection and search state.
            if name == "browser.hard.reload"
                && let Ok(tab) = s.tabs.page(id)
            {
                tab.find = None;
                tab.inspector = false;
                tab.inspector_on_stage = false;
                self.inspector = false;
                self.window = Default::default();
            }
            true
        })
        .unwrap_or(false)
    }
    pub(super) fn draw_history(&self, s: &Session, b: &mut Buffer, t: &Theme, l: UiLang, a: Rect) {
        if !self.history || a.height < 4 {
            return;
        }
        let Some(bar) = s
            .tabs
            .list()
            .find(|(id, _)| Some(**id) == s.tabs.current())
            .and_then(|(_, tab)| tab.address.as_ref())
        else {
            return;
        };
        let title = l.tr("History · ↑↓ Enter Esc", "История · ↑↓ Enter Esc");
        let rows = std::iter::once(title).chain(bar.suggestions.iter().map(String::as_str));
        for (i, text) in rows.take(usize::from(a.height - 3)).enumerate() {
            let y = a.y + 3 + i as u16;
            let style = if i == 0 || text == bar.selected() {
                t.role_fg_bold(Role::Iris)
            } else {
                t.text()
            };
            b.set_stringn(
                a.x,
                y,
                " ".repeat(a.width.into()),
                a.width.into(),
                t.surface_band(),
            );
            b.set_stringn(a.x, y, text, usize::from(a.width), style);
        }
    }
}
impl Pult {
    pub(in super::super) fn browser_command(&mut self, name: &str) {
        if self.browser_active() {
            self.bind_browser();
            self.browser.command(name);
            return;
        }
        if name != "tabs.new.browser" {
            return;
        }
        let st = &mut self.stage;
        let Some(id) = st
            .layout
            .current()
            .filter(|id| st.sessions.contains_key(*id))
        else {
            return;
        };
        let hit = Hit {
            target: st.target(id),
            raw: String::new(),
            slot: st.layout.view.focus,
            x: 0,
            y: 0,
            label: "browser:tab".into(),
            picked: false,
        };
        if let Some(mut view) = st.session_preview(&hit)
            && view.command(name)
        {
            self.browser = view;
            st.link = Some(hit);
            st.layout.rail = false;
        }
    }
}
