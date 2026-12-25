#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::*;
use ratatui_crossterm::crossterm::event::{
    KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers as Mods,
};
use vibe_agents::attention::DEFAULT_SNOOZE_MS;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum InboxAction {
    Ignored,
    Changed,
    Open(AgentId),
    SuggestionPrimary { id: EventId },
    SuggestionOption { id: EventId, choice: u8 },
    AnswerInPlace { agent_id: AgentId, choice: u8 },
}
impl Inbox {
    pub fn handle(
        &mut self,
        key: KeyEvent,
        editing: bool,
        snapshot: &StatusSnapshot,
        marks: &mut ActivityMarksStore,
        scope: Option<&SetScope>,
        now: u64,
    ) -> InboxAction {
        use InboxAction::*;
        if editing || key.kind == KeyEventKind::Release || !(key.modifiers - Mods::SHIFT).is_empty()
        {
            return Ignored;
        }
        let shift = key.modifiers.contains(Mods::SHIFT);
        let code = match key.code {
            Char(_) => {
                use crate::commands::tree::tui::keymap_bridge::event_to_key;
                use ratatui_crossterm::crossterm::event::Event;
                let event = Event::Key(KeyEvent::new(key.code, key.modifiers));
                match event_to_key(&event).map(|k| k.code) {
                    Some(vibe_actions::KeyCode::Char(c)) => Char(c.to_ascii_lowercase()),
                    _ => key.code,
                }
            }
            other => other,
        };
        if shift && !matches!(code, Char('u' | 'j' | 'k')) {
            return Ignored;
        }
        let prior = self.selected().cloned();
        self.refresh(snapshot, marks, scope, now);
        if prior.as_ref().map(|i| &i.event_id) != self.selected().map(|i| &i.event_id) {
            return Changed;
        }
        if self.suggestion_focused() && matches!(code, Enter | Char(' ' | '0'..='9')) {
            if key.kind != KeyEventKind::Press {
                return Changed;
            }
            let item = &self.rows[self.cursor].item;
            let id = item.event_id.clone();
            let result = match code {
                Enter => {
                    marks.mark_all_visible_read(std::slice::from_ref(&id), now);
                    SuggestionPrimary { id }
                }
                Char(c @ '1'..='3') => {
                    match c {
                        '1' => {
                            self.opened.remove(&(id.clone(), item.created_ms));
                            marks.mark_read(&id, false, now, now, item.revision);
                        }
                        '2' => {
                            marks.snooze_item(&id, DEFAULT_SNOOZE_MS, now);
                        }
                        _ => {
                            marks.clear_item(&id, now);
                        }
                    }
                    SuggestionOption {
                        id,
                        choice: c as u8 - b'0',
                    }
                }
                _ => return Changed,
            };
            self.refresh(snapshot, marks, scope, now);
            return result;
        }
        match code {
            Down | Char('j') => {
                self.cursor = (self.cursor + 1).min(self.rows.len().saturating_sub(1));
                return Changed;
            }
            Up | Char('k') => {
                self.cursor = self.cursor.saturating_sub(1);
                return Changed;
            }
            Right | Left => self.filter.expand_read = code == Right,
            Char('u') if shift => {
                self.opened.clear();
                marks.mark_all_visible_read(
                    &self
                        .rows
                        .iter()
                        .map(|r| r.item.event_id.clone())
                        .collect::<Vec<_>>(),
                    now,
                );
            }
            _ => {
                let Some(row) = self.rows.get(self.cursor) else {
                    return Ignored;
                };
                let i = &row.item;
                let id = &i.event_id;
                match code {
                    Enter => {
                        let agent = i.agent_id.clone();
                        self.opened.insert((id.clone(), i.created_ms));
                        marks.mark_all_visible_read(std::slice::from_ref(id), now);
                        self.refresh(snapshot, marks, scope, now);
                        return Open(agent);
                    }
                    Char(c @ '1'..='3') if row.asking() && key.kind == KeyEventKind::Press => {
                        return AnswerInPlace {
                            agent_id: i.agent_id.clone(),
                            choice: c as u8 - b'0',
                        };
                    }
                    Char('u') => {
                        self.opened.remove(&(id.clone(), i.created_ms));
                        marks.toggle_read(id, now);
                    }
                    Char('e') | Backspace => {
                        marks.clear_item(id, now);
                    }
                    Char('z') => {
                        marks.snooze_item(id, DEFAULT_SNOOZE_MS, now);
                    }
                    _ => return Ignored,
                }
            }
        }
        self.refresh(snapshot, marks, scope, now);
        Changed
    }
}
