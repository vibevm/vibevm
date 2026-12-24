#![deny(unsafe_code)]
use super::*;
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn filters(query: &str) -> (ag::Chips, String) {
    let mut chips = ag::Chips::default();
    let mut text = Vec::new();
    for token in query.split_whitespace() {
        match token.split_once(':') {
            Some(("host", value)) if !value.is_empty() => {
                chips.hosts.insert(value.into());
            }
            Some(("repo", value)) if !value.is_empty() => {
                chips.repos.insert(value.into());
            }
            _ => text.push(token),
        }
    }
    (chips, text.join(" "))
}
fn search_placement(r: &vibe_agents::AgentStatusRecord, names: &Names) -> ag::Placement {
    let mut p = placement(r, names);
    p.repo = agents_stage::tree_label(std::path::Path::new(&r.owner.workspace.worktree_id));
    p
}
impl Provider {
    pub fn close(&mut self) {
        self.live.closed_ms = Some(now_ms());
    }
    pub fn lingering(&self) -> bool {
        self.live.closed_ms.is_some() && !self.live.expired(now_ms())
    }
    pub fn chips(&self) -> &ag::Chips {
        &self.live.chips
    }

    pub fn init(&mut self, roster: &Roster, lang: UiLang) {
        self.snapshot = roster.snapshot.clone();
        self.names = names(&roster.pult);
        self.now = roster.pult.now_ms;
        self.recent = roster.pult.stage.layout.recent.clone();
        self.lang = Some(lang);
        self.live = Default::default();
    }
    pub fn rank(&mut self, q: &str) -> Vec<Match> {
        self.query = q.to_owned();
        let Some(lang) = self.lang else { return vec![] };
        if q.len() > 2048 || q.split_whitespace().count() > 32 {
            self.live.chips = Default::default();
            self.live.hits.clear();
            return vec![];
        }
        let (chips, text) = filters(q);
        self.live.chips = chips;
        self.live.hits = ag::rank(
            &self.snapshot,
            &text,
            &self.live.chips,
            |r| search_placement(r, &self.names),
            self.now,
            lang,
        );
        self.highlight = q.is_empty() && self.recent.len() > 1;
        if q.is_empty() {
            self.live.hits.sort_by_key(|h| {
                self.recent
                    .iter()
                    .position(|m| m.key().host == h.id.host && m.key().id == h.id.agent.0)
                    .unwrap_or(usize::MAX)
            });
        }
        self.live
            .hits
            .iter()
            .enumerate()
            .map(|(i, h)| {
                h.as_match(
                    Category::Agents,
                    Target::Agent(h.id.clone()),
                    1000 - i as i64,
                )
            })
            .collect()
    }
}
impl WorkspaceApp {
    pub(in super::super) fn sync_agent_hits(&mut self) {
        let s = &mut self.omni.search;
        let p = &mut s.agents;
        if p.highlight && s.tabs.get(s.tab_idx) == Some(&Some(Category::Agents)) {
            p.highlight = false;
            s.matches.sort_by_key(|m| std::cmp::Reverse(m.score));
            if s.matches.len() > 1 {
                s.selected = 1
            }
        }
        let changed = p.snapshot != self.roster.snapshot;
        if changed {
            p.snapshot = self.roster.snapshot.clone();
            p.names = names(&self.roster.pult);
        }
        p.now = if s.is_open {
            self.roster.pult.now_ms
        } else {
            now_ms()
        };
        p.live.refresh(
            &p.snapshot,
            |r| search_placement(r, &p.names),
            p.now,
            changed,
            self.lang,
        );
        for m in &mut s.matches {
            if let Target::Agent(id) = &m.item.target
                && let Some(h) = p.live.hits.iter().find(|h| &h.id == id)
            {
                m.item.subtitle.clone_from(&h.subtitle)
            }
        }
    }
    pub(in super::super) fn activate_agent(
        &mut self,
        id: &ag::Identity,
        mode: Activation,
    ) -> Control<AppEvent> {
        if self.is_selector() {
            return self.inspection_only();
        }
        let s = &self.omni.search;
        let Some(Target::Agent(displayed)) = s.selected_item().map(|i| &i.target) else {
            return Control::Changed;
        };
        let guard = ag::Guard {
            ranked_query: &s.agents.query,
            pending: false,
            explicit: None,
            dropped: false,
            displayed,
        };
        let before = ag::Inventory::from_snapshot(&self.roster.snapshot, identity_placement);
        self.roster.last = None;
        self.roster.refresh();
        match ag::activate(s, guard, id, mode, self.lang, &before, |_| {
            ag::Inventory::from_snapshot(&self.roster.snapshot, identity_placement)
        }) {
            ag::Decision::Notice(msg) => self.worktree_notice(msg),
            ag::Decision::Open {
                agent_id,
                foreground,
            } => {
                self.omni.search.accept(Target::Agent(id.clone()));
                return self.focus_agent(agent_id, foreground);
            }
            ag::Decision::Discard | ag::Decision::Defer => {}
        }
        Control::Changed
    }
    pub(in super::super) fn agent_action(&mut self, name: &str) -> Control<AppEvent> {
        match name {
            "agents.next-waiting" => self.waiting(agents_nav::Direction::Forward),
            "agents.prev-waiting" => self.waiting(agents_nav::Direction::Backward),
            _ => {
                if let Some(index) = Tier1Agent::ALL
                    .iter()
                    .position(|a| Some(a.slug()) == name.strip_prefix("agents.launch."))
                {
                    self.open_new_agent(index)
                }
                Control::Changed
            }
        }
    }
}

#[test]
fn agents_search_everywhere_chips_and_linger() {
    use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use vibe_agents::{PaneOwner, StatusEngine, WorkspaceRef};
    let mut engine = StatusEngine::default();
    for (id, host, repo) in [
        ("one", "a", "alpha"),
        ("two", "b", "alpha"),
        ("three", "a", "beta"),
    ] {
        assert!(engine.register(
            PaneOwner {
                id: id.into(),
                workspace: WorkspaceRef {
                    host: host.into(),
                    worktree_id: repo.into()
                },
                provider: Some(Tier1Agent::Hermes),
                pid: None,
                session_id: None,
                launch_token: id.into(),
                structured: false,
                local: true
            },
            1
        ));
    }
    let mut roster = Roster::default();
    roster.snapshot = engine.snapshot();
    let mut s = search_everywhere::SearchState::default();
    for lang in [UiLang::En, UiLang::Ru] {
        s.agents.init(&roster, lang);
        assert_eq!(s.agents.live.closed_ms, None);
        s.open(Screen::Tree, false, vec![]);
        s.mouse_tab(
            s.tabs
                .iter()
                .position(|t| *t == Some(Category::Agents))
                .unwrap(),
        );
        for (q, n) in [
            ("host:a", 2),
            ("repo:alpha", 2),
            ("host:a repo:alpha two", 0),
            ("host:a repo:alpha one", 1),
        ] {
            s.query = q.into();
            s.refresh();
            assert_eq!(s.matches.len(), n, "{q}");
        }
        for tier in [Tier::T0, Tier::T3] {
            let area = Rect::new(0, 0, 120, 36);
            let mut buf = Buffer::empty(area);
            super::super::search_render::draw(
                area,
                &mut buf,
                &s,
                &Theme::new(PaletteName::RosePine, tier),
                lang,
            );
            let text: String = buf.content().iter().map(|c| c.symbol()).collect();
            assert!(text.contains("[host:a] [repo:alpha] one"));
        }
        s.close();
        let live = &mut s.agents.live;
        let closed = live.closed_ms.unwrap();
        for elapsed in [299, 300] {
            live.hits[0].subtitle.clear();
            live.refresh(
                &roster.snapshot,
                identity_placement,
                closed + elapsed,
                true,
                lang,
            );
            assert_eq!(live.hits[0].subtitle.is_empty(), elapsed == 300);
        }
    }
}
