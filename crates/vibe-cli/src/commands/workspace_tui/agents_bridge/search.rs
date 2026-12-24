#![deny(unsafe_code)]
use super::*;
impl Provider {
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
        self.live.hits = ag::rank(
            &self.snapshot,
            q,
            &Default::default(),
            |r| placement(r, &self.names),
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
        p.now = self.roster.pult.now_ms;
        p.live.refresh(
            &p.snapshot,
            |r| placement(r, &p.names),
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
