#![deny(unsafe_code)]
use super::super::{
    Screen, WorkspaceApp, return_stack::NavReturnReason, search_everywhere::Target as SearchTarget,
};
use super::*;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use vibe_settings::agents::{Kind, Preset as Slot, PresetScope};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetOutcome {
    Inserted,
    SkippedShell,
    SkippedAgent,
}

fn clamp_cols(text: &str, max_cols: usize) -> String {
    if text.width() <= max_cols {
        return text.to_owned();
    }
    let mut left = max_cols.saturating_sub(1);
    let mut out = String::new();
    for ch in text.chars() {
        let w = ch.width().unwrap_or(0);
        if w > left {
            break;
        }
        left -= w;
        out.push(ch);
    }
    out.push('…');
    out
}

pub fn preset_dispatch_status(ru: bool, title: &str, outcomes: &[(&str, PresetOutcome)]) -> String {
    let parts: Vec<String> = outcomes
        .iter()
        .map(|(pane, outcome)| match (ru, outcome) {
            (true, PresetOutcome::Inserted) => format!("{pane} — вставлено"),
            (true, PresetOutcome::SkippedShell) => format!("{pane} — пропущено (оболочка)"),
            (true, PresetOutcome::SkippedAgent) => format!("{pane} — пропущено (агент)"),
            (false, PresetOutcome::Inserted) => format!("{pane} — inserted"),
            (false, PresetOutcome::SkippedShell) => format!("{pane} — skipped (shell)"),
            (false, PresetOutcome::SkippedAgent) => format!("{pane} — skipped (agent)"),
        })
        .collect();
    let joined = parts.join(" · ");
    let line = if ru {
        format!("Заготовка «{title}»: {joined}")
    } else {
        format!("Preset \"{title}\": {joined}")
    };
    clamp_cols(&line, 102)
}

impl Stage {
    fn slot_in_scope(&self, p: &Slot, s: &Session) -> bool {
        match &p.scope {
            PresetScope::Global => true,
            PresetScope::Project {
                repo_id,
                folder_name,
            } => {
                s.project == *repo_id
                    || s.root.file_name().and_then(|n| n.to_str()) == Some(folder_name.as_str())
            }
        }
    }
    pub(super) fn slot_allowed(&self, p: &Slot, s: &Session) -> bool {
        s.shell == (p.kind == Kind::ShellCommand) && self.slot_in_scope(p, s)
    }
    pub(super) fn run_slot(&mut self, key: char) {
        let Some(id) = self.layout.current().cloned() else {
            return;
        };
        let Some(s) = self.sessions.get(&id) else {
            return;
        };
        let Some(p) = self.slots.get(&key).filter(|p| self.slot_in_scope(p, s)) else {
            return;
        };
        let label = p.label.clone();
        let pane_name = self.title(&id).to_owned();
        if s.shell != (p.kind == Kind::ShellCommand) {
            let outcome = if s.shell {
                PresetOutcome::SkippedShell
            } else {
                PresetOutcome::SkippedAgent
            };
            self.status = preset_dispatch_status(self.ru, &label, &[(&pane_name, outcome)]);
            return;
        }
        if s.shell {
            let q = menu::Quick {
                id: p.id.clone(),
                project: None,
                label: p.label.clone(),
                text: p.text.clone(),
                enter: p.enter(),
            };
            if let Some(bytes) = q.bytes(s) {
                self.write(&id, vec![bytes]);
            }
        } else {
            let text = p.text.clone();
            let submit = p.enter();
            let state = s.attention;
            if state.is_none_or(|a| a == vibe_agents::AttentionState::Unknown) {
                self.compose(None);
                if let Some(m) = &mut self.message {
                    m.draft = text;
                    m.mode = usize::from(submit);
                    m.confirm = true;
                }
            } else {
                self.requests.push_back(Request::Delivery(self.target(&id),"delivery.send",serde_json::json!({"text":text,"state":state,"human":true,"submit":submit,"threshold":self.settings.threshold})));
            }
        }
        self.status =
            preset_dispatch_status(self.ru, &label, &[(&pane_name, PresetOutcome::Inserted)]);
    }
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn sync_stage_search(&mut self) {
        if self.active != Screen::Agents {
            return;
        }
        let search = &mut self.omni.search;
        let stage = &mut self.roster.pult.stage;
        if let Some(item) = search.content.message.take() {
            stage.compose(Some((item.subtitle, item.title)));
        }
        let Some(item) = search.content.jump.take() else {
            return;
        };
        let SearchTarget::Agent(target) = item.target else {
            return;
        };
        let row = item
            .subtitle
            .rsplit_once(':')
            .and_then(|(_, n)| n.parse::<usize>().ok())
            .unwrap_or(1)
            .saturating_sub(1);
        for (id, s) in &mut stage.sessions {
            let key = id.key();
            let chosen = key.id == target.agent.0 && key.host == target.host;
            if !chosen && !stage.layout.view.slots.values().any(|m| m == id) {
                continue;
            }
            let Some(term) = s.terminal.as_ref() else {
                continue;
            };
            let Ok(t) = term.lock() else { continue };
            let mut found = vibe_agents::term::PaneSearch::default();
            if found.update(t.grid(), &search.query, false, false).is_ok() {
                s.display.global = Some(found);
            }
            if chosen {
                s.display.scroll = t.grid().history.len().saturating_sub(row);
            }
        }
    }
    pub(in crate::commands::workspace_tui) fn draw_adjacent_log(
        &self,
        area: Rect,
        b: &mut ratatui_core::buffer::Buffer,
    ) -> Rect {
        let st = &self.roster.pult.stage;
        let Some(target) = &st.adjacent else {
            return area;
        };
        if area.width < 90
            || !st.valid(target)
            || !self
                .return_stack
                .peek()
                .is_some_and(|f| matches!(f.reason, NavReturnReason::Pane(_)))
        {
            return area;
        }
        let s = &st.sessions[&target.0];
        let Some(term) = &s.terminal else { return area };
        let Ok(t) = term.lock() else { return area };
        let width = area.width / 3;
        let left = Rect { width, ..area };
        s.display.draw(
            &t,
            b,
            left,
            &st.settings.appearance,
            false,
            self.theme.tier() == crate::commands::tree::tui::theme::Tier::T0,
            st.ru,
        );
        Rect {
            x: area.x + width,
            width: area.width - width,
            ..area
        }
    }
    pub(in crate::commands::workspace_tui) fn draw_pane_origin(
        &self,
        area: Rect,
        b: &mut ratatui_core::buffer::Buffer,
    ) {
        let Some(NavReturnReason::Pane(slot)) = self.return_stack.peek().map(|f| &f.reason) else {
            return;
        };
        if area.height < 2 {
            return;
        }
        let st = &self.roster.pult.stage;
        let Some(id) = st.layout.view.slots.get(slot) else {
            return;
        };
        let Some(s) = st.sessions.get(id) else { return };
        let name = st.title(id);
        let branch = &s.branch;
        let ascii = self.theme.tier() == crate::commands::tree::tui::theme::Tier::T0;
        let line = match (ascii, st.ru) {
            (true, true) => format!("! {name} | дерево агента {branch} | Alt+Left к агенту"),
            (true, false) => format!("! {name} | agent tree {branch} | Alt+Left to agent"),
            (false, true) => format!("◆ {name} · дерево агента ⎇ {branch} | Alt+← к агенту"),
            (false, false) => format!("◆ {name} · agent tree ⎇ {branch} | Alt+← to agent"),
        };
        b.set_stringn(
            area.x,
            area.y + 1,
            format!("{line:<width$}", width = area.width as usize),
            area.width as usize,
            self.theme.panel(),
        );
    }
}
