#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use super::*;
use crate::commands::agents::{state_dir, status::State};
use agents_inbox::{Inbox, InboxAction as I};
use agents_pult::{
    Pult, PultAction as A,
    new_dialog::{NewDialog, Preflight},
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::time::Instant;
use vibe_agents::{
    AgentId, StatusSnapshot, Tier1Agent,
    attention::{ActivityMarksStore, BadgeSummary, SetScope, mark_agent_checked},
    catalog::preflight::Search,
    launch_seam::LocalProcessExecutor,
    sets::{SetMember, SetStore, View},
};
#[derive(Default)]
pub(super) struct Roster {
    pub pult: Pult,
    pub inbox: Inbox,
    pub inbox_active: bool,
    pub snapshot: StatusSnapshot,
    pub marks: ActivityMarksStore,
    last: Option<Instant>,
    #[cfg(test)]
    pub fixture: bool,
}
impl Roster {
    pub fn refresh(&mut self) {
        #[cfg(test)]
        if self.fixture || std::env::var_os("VIBE_AGENTS_STATE_DIR").is_none() {
            return;
        }
        if self.last.is_some_and(|t| t.elapsed().as_millis() < 500) {
            return;
        }
        self.last = Some(Instant::now());
        let Ok(path) = state_dir() else { return };
        if !path.is_dir() {
            return;
        }
        if let Ok(s) = State::open() {
            let mut snapshot = s.engine.snapshot();
            snapshot.rows.extend(
                self.snapshot
                    .rows
                    .iter()
                    .filter(|r| {
                        self.pult
                            .stage
                            .sessions
                            .get(&SetMember::agent(r))
                            .is_some_and(|s| s.hosted)
                    })
                    .cloned(),
            );
            self.snapshot = snapshot;
            self.marks = s.marks;
            self.pult.now_ms = s.now;
        }
        if !self.pult.captures()
            && let Ok(sets) = SetStore::load(&path.join("sets.json"))
        {
            self.pult.sets = sets;
        }
    }
    fn scope(&self) -> Option<SetScope> {
        let View::OnlySet(id) = &self.pult.view else {
            return None;
        };
        let set = self.pult.sets.sets().iter().find(|s| s.id == *id);
        Some(
            self.snapshot
                .rows
                .iter()
                .filter(|r| set.is_some_and(|s| s.members.contains(&SetMember::agent(r))))
                .map(|r| r.owner.id.clone())
                .collect(),
        )
    }
    pub fn badges(&self) -> BadgeSummary {
        BadgeSummary::compute(
            &self.snapshot,
            &self.marks,
            self.scope().as_ref(),
            self.pult.now_ms,
        )
    }
    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        if self.inbox_active {
            self.inbox.refresh(
                &self.snapshot,
                &self.marks,
                self.scope().as_ref(),
                self.pult.now_ms,
            );
            let st = &self.pult.stage;
            self.inbox.titles = st
                .sessions
                .keys()
                .map(|id| (id.clone(), st.title(id).to_owned()))
                .collect();
            let preview = self.inbox.selected().and_then(|i| {
                let row =
                    self.snapshot.rows.iter().find(|r| {
                        r.owner.id == i.agent_id && r.owner.workspace.host == i.host_id
                    })?;
                let d = &row.lead.details;
                Some((
                    &i.event_id,
                    d.interactive_prompt
                        .as_deref()
                        .or(d.last_assistant_message.as_deref())
                        .or(d.prompt.as_deref())
                        .unwrap_or(""),
                ))
            });
            let st = &mut self.pult.stage;
            st.ru = matches!(lang, UiLang::Ru);
            let paused = st.paused.is_some() && area.height >= 6;
            let body = Rect {
                height: area.height - u16::from(paused),
                ..area
            };
            agents_inbox::draw(body, buf, &self.inbox, theme, lang, preview);
            if paused {
                for y in (area.bottom() - 3..area.bottom() - 1).rev() {
                    for x in area.x..area.right() {
                        buf[(x, y + 1)] = buf[(x, y)].clone();
                        buf[(x, y)].reset();
                    }
                }
                buf.set_stringn(
                    area.x,
                    area.bottom() - 3,
                    display_text(
                        &format!("R · {}", st.status_line()),
                        theme.tier() == crate::commands::tree::tui::theme::Tier::T0,
                        lang,
                    ),
                    area.width as usize,
                    theme.text(),
                );
            }
        } else {
            self.pult
                .render(buf, area, theme, lang, &self.snapshot.rows)
        }
    }
}
impl WorkspaceApp {
    pub(super) fn focus_agent(&mut self, id: AgentId, enter: bool) -> Control<AppEvent> {
        let Some(row) = self
            .roster
            .snapshot
            .rows
            .iter()
            .find(|r| r.owner.id == id && !r.ended)
        else {
            self.worktree_notice(self.lang.tr("Agent already closed", "Агент уже закрыт"));
            return Control::Changed;
        };
        let member = SetMember::agent(row);
        let path = PathBuf::from(&row.owner.workspace.worktree_id);
        let local = row.owner.local;
        if enter && (!local || !path.is_absolute() || !path.is_dir()) {
            self.worktree_notice(self.lang.tr("Worktree removed", "Дерево удалено"));
            return Control::Changed;
        }
        if !self.navigate(Screen::Agents, NavIntent::Plain) {
            return Control::Changed;
        }
        self.roster.inbox_active = false;
        if self.roster.scope().is_some_and(|s| !s.contains(&id)) {
            self.roster.pult.view = View::All;
        }
        self.roster.pult.query.clear();
        self.roster.pult.select(member.clone());
        let st = &mut self.roster.pult.stage;
        st.sync(&self.roster.snapshot.rows);
        st.place(member, st.layout.view.focus, enter);
        if enter
            && self
                .roster
                .pult
                .stage
                .layout
                .current()
                .and_then(|i| self.roster.pult.stage.sessions.get(i))
                .is_some_and(|s| s.terminal.is_none() && !s.sleeping)
        {
            self.roster.pult.stage.agent = false;
            return self.request_foreground(ForegroundRequest::Agent(path));
        }
        Control::Changed
    }
    pub(super) fn open_new_agent(&mut self, provider: usize) {
        if !self.navigate(Screen::Agents, NavIntent::Plain) {
            return;
        }
        self.roster.inbox_active = false;
        let mut dialog = NewDialog::default();
        dialog.choices = self.roster.pult.stage.settings.providers();
        dialog.provider = provider;
        for check in Search::local().inventory(&LocalProcessExecutor, &self.root) {
            dialog.preflight.insert(
                check.agent,
                Preflight {
                    model_flag: check.model_flag,
                    ready: check.launchable(),
                    detail: format!("{:?}", check.status),
                },
            );
        }
        self.roster.pult.new_dialog = Some(dialog);
    }
    pub(super) fn waiting(&mut self, step: agents_nav::Direction) -> Control<AppEvent> {
        let r = &self.roster;
        let current = r
            .pult
            .selected()
            .filter(|_| self.active == Screen::Agents && !r.inbox_active)
            .map(|m| AgentId(m.key().id.clone()));
        match agents_nav::next_waiting(
            &r.snapshot,
            r.scope().as_ref(),
            current.as_ref(),
            step,
            self.lang,
        ) {
            Ok(id) => self.focus_agent(id, false),
            Err(s) => {
                self.worktree_notice(&s);
                Control::Changed
            }
        }
    }
    pub(super) fn agent_input(&mut self, k: KeyEvent, captures: bool) -> Option<Control<AppEvent>> {
        if let Some(result) = self.stage_event(&ratatui_crossterm::crossterm::event::Event::Key(k))
        {
            return Some(result);
        }
        if let Some(step) = agents_nav::direction(k, !captures) {
            return Some(self.waiting(step));
        }
        if self.active != Screen::Agents || !captures && k.modifiers.intersects(M::CONTROL | M::ALT)
        {
            return None;
        }
        let r = &mut self.roster;
        if !captures {
            match (k.code, k.modifiers) {
                (K::Char('1' | '!'), M::SHIFT) | (K::Char('!'), M::NONE) => r.inbox_active = false,
                (K::Char('2' | '@'), M::SHIFT) | (K::Char('@'), M::NONE) => r.inbox_active = true,
                (K::Char('1'), M::NONE)
                    if !r.inbox_active
                        || !r.inbox.selected().is_some_and(|i| {
                            i.attention_state == vibe_agents::AttentionState::Asking
                        }) =>
                {
                    r.inbox_active = !r.inbox_active
                }
                (K::F(2), M::NONE) => {
                    if let Some(provider) = r.pult.stage.settings.providers().first() {
                        self.open_new_agent(*provider)
                    } else {
                        let selected = r.pult.selected().cloned();
                        r.pult.stage.action("agents.shell.new", selected)
                    }
                }
                (K::F(6), M::NONE) if !r.inbox_active => {
                    let home = dirs::home_dir()?;
                    let dir = state_dir().ok()?;
                    let selected: Vec<_> = Search::local()
                        .inventory(&LocalProcessExecutor, &self.root)
                        .iter()
                        .filter(|c| c.launchable())
                        .map(|c| c.agent)
                        .collect();
                    r.pult.consent = Some(agents_pult::consent_modal::ConsentModal::new(
                        vibe_agents::hooks::installer::plan_install(&home, &dir, &selected),
                    ));
                }
                _ => return self.roster_key(k),
            }
            return Some(Control::Changed);
        }
        self.roster_key(k)
    }
    fn roster_key(&mut self, k: KeyEvent) -> Option<Control<AppEvent>> {
        let r = &mut self.roster;
        if r.inbox_active {
            let scope = r.scope();
            let result = r.inbox.handle(
                k,
                false,
                &r.snapshot,
                &mut r.marks,
                scope.as_ref(),
                r.pult.now_ms,
            );
            if result == I::Ignored {
                return None;
            }
            #[cfg(test)]
            let persist = !r.fixture;
            #[cfg(not(test))]
            let persist = true;
            if persist
                && state_dir()
                    .and_then(|d| Ok(r.marks.save(&d.join("marks.json"))?))
                    .is_err()
            {
                self.worktree_notice("Cannot save inbox");
            }
            return Some(match result {
                I::Open(id) => self.focus_agent(id, false),
                I::AnswerInPlace { agent_id, .. } => self.focus_agent(agent_id, true),
                _ => Control::Changed,
            });
        }
        match r.pult.key(k, &r.snapshot.rows) {
            A::Unhandled => return None,
            A::EnterForeground(id) => return Some(self.focus_agent(id, true)),
            A::SetsChanged => {
                if state_dir()
                    .and_then(|d| Ok(r.pult.sets.save(&d.join("sets.json"))?))
                    .is_err()
                {
                    self.worktree_notice("Cannot save sets")
                }
            }
            A::Checked(id) => {
                if !State::open().is_ok_and(|mut s| {
                    let Some(row) = s.engine.get(&id).filter(|row| !row.ended) else {
                        return false;
                    };
                    let receipt = row.received_ms;
                    mark_agent_checked(&mut s.engine, &id, receipt);
                    s.store.flush(&s.engine, s.now)
                }) {
                    self.worktree_notice("Cannot save review")
                }
                self.roster.last = None;
            }
            A::CopyCommand(text) => {
                if clipboard::copy(&text, clipboard::ClipboardMode::current()).is_err() {
                    self.worktree_notice(
                        self.lang
                            .tr("Clipboard unavailable", "Буфер обмена недоступен"),
                    )
                }
            }
            A::Launch { args, .. } => {
                return Some(
                    self.request_foreground(ForegroundRequest::NewSession(self.root.clone(), args)),
                );
            }
            A::ViewChanged | A::None => {}
        }
        Some(Control::Changed)
    }
}
pub(super) fn format_agent_detail(raw: &str, lang: UiLang) -> String {
    let (event, text) = raw.trim().split_once(':').unwrap_or((raw.trim(), ""));
    let text = text.trim();
    if event.eq_ignore_ascii_case("PermissionRequest") {
        let label = lang.tr("permission", "разрешение");
        let command = text.strip_suffix('?').unwrap_or(text).trim_end();
        return if command.is_empty() {
            label.into()
        } else {
            format!("{label}: {command}")
        };
    }
    if [
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "AskUserQuestion",
        "Notification",
        "UserPromptSubmit",
        "SessionStart",
        "SessionEnd",
        "SubagentStart",
        "SubagentStop",
    ]
    .iter()
    .any(|name| event.eq_ignore_ascii_case(name))
    {
        return text.into();
    }
    raw.into()
}

fn glyph(c: char, lang: UiLang) -> Option<&'static str> {
    Some(match c {
        '←' => lang.tr("Left", "Влево"),
        '→' => lang.tr("Right", "Вправо"),
        '↑' => lang.tr("Up", "Вверх"),
        '↓' => lang.tr("Down", "Вниз"),
        '«' | '»' => "\"",
        '…' => "...",
        '⇧' => "Shift+",
        '×' => "x",
        '▾' | '▼' => "v",
        '▸' | '▶' => ">",
        '◀' => "<",
        '▲' => "^",
        '│' | '▌' | '┃' | '▎' | '▏' => "|",
        '·' | '—' | '–' | '─' | '━' => "-",
        '•' | '◆' | '★' | '●' => "*",
        '✓' => "+",
        '○' => "o",
        '⠀'..='⣿' => ">",
        '─'..='◿' => "+",
        _ => return None,
    })
}
pub(super) fn display_text(text: &str, ascii: bool, lang: UiLang) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push(' ')
        } else if ascii && !c.is_ascii() && !matches!(c, 'А'..='я' | 'ё' | 'Ё') {
            out.push_str(glyph(c, lang).unwrap_or(" "))
        } else {
            out.push(c)
        }
    }
    out
}
pub(super) fn ascii_chrome(buf: &mut Buffer) {
    for cell in &mut buf.content {
        if let Some(c) = cell.symbol().chars().next()
            && !matches!(c, '«' | '»')
            && let Some(s) = match c {
                '←' => Some("<"),
                '→' | '▸' => Some(">"),
                '↑' | '⇧' => Some("^"),
                '↓' | '▾' => Some("v"),
                '…' => Some("."),
                _ => glyph(c, UiLang::En),
            }
        {
            cell.set_symbol(s);
        }
    }
}
use agents_search::{self as ag, Placement};
use search_everywhere::{Activation, Category, Match, Target};
#[derive(Default)]
pub(super) struct Provider {
    snapshot: StatusSnapshot,
    live: ag::LiveRows,
    names: Names,
    recent: Vec<SetMember>,
    highlight: bool,
    query: String,
    now: u64,
    lang: Option<UiLang>,
}
mod labels;
use labels::*;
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
    pub(super) fn sync_agent_hits(&mut self) {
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
    pub(super) fn activate_agent(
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
    pub(super) fn agent_action(&mut self, name: &str) -> Control<AppEvent> {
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
