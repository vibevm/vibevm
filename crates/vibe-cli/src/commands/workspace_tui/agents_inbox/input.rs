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
    SuggestionOption { id: EventId, choice: u8 },
    AnswerInPlace { agent_id: AgentId, choice: u8 },
}
impl Inbox {
    pub(super) fn expire_undo(&mut self, now: u64) {
        if self
            .undo_clear
            .as_ref()
            .is_some_and(|(_, until)| now > *until)
        {
            self.undo_clear = None;
        }
    }
    pub(crate) fn undo_key(&mut self, key: KeyEvent, now: u64) -> bool {
        self.expire_undo(now);
        self.undo_clear.is_some()
            && key.kind == KeyEventKind::Press
            && key.modifiers == Mods::CONTROL
            && matches!(key.code, Char('z' | 'Z' | 'я' | 'Я'))
    }
    fn clear(&mut self, marks: &mut ActivityMarksStore, id: &EventId, now: u64) {
        if marks.clear_item(id, now) {
            self.undo_clear = Some((id.clone(), now.saturating_add(10_000)));
        }
    }
    pub(crate) fn record_answer(&mut self, choice: u8, sent: bool) {
        self.answer = self.selected().map(|i| (i.event_id.clone(), choice, sent));
    }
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
        if !editing
            && self.undo_key(key, now)
            && let Some((id, _)) = self.undo_clear.take()
        {
            marks.undo_clear(&id);
            self.refresh(snapshot, marks, scope, now);
            return Changed;
        }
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
        if self.suggestion_focused() && code == Enter && key.kind != KeyEventKind::Press {
            return Changed;
        }
        if self.suggestion_focused() && matches!(code, Char(' ' | '0'..='9')) {
            if key.kind != KeyEventKind::Press {
                return Changed;
            }
            let item = &self.rows[self.cursor].item;
            let id = item.event_id.clone();
            let result = match code {
                Char(c @ '1'..='3') => {
                    match c {
                        '1' => {
                            marks.mark_read(&id, true, now, now, item.revision);
                        }
                        '2' => {
                            marks.snooze_item(&id, DEFAULT_SNOOZE_MS, now);
                        }
                        _ => {
                            self.clear(marks, &id, now);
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
                        self.clear(marks, &id.clone(), now);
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

#[cfg(test)]
mod interaction {
    use super::super::super::{Screen, WorkspaceApp};
    use super::super::tests::{export_frame, row, store};
    use super::*;
    use UiLang::{En, Ru};
    fn app(lang: UiLang) -> WorkspaceApp {
        let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
        app.lang = lang;
        let r = &mut app.roster;
        r.fixture = true;
        r.inbox_active = true;
        r.pult.now_ms = 100;
        let mut ask = row("build", State::Asking, 10);
        ask.lead.details.interactive_prompt = Some("Запустить тесты?  1 Да  2 Нет  3 Позже".into());
        let mut review = row("review", State::Review, 20);
        review.lead.details.prompt = Some("Проверьте изменения в отчёте о сборке.".into());
        r.snapshot.rows = vec![ask, review];
        for (row, title) in r.snapshot.rows.iter().zip(["Сборка", "Отчёт"]) {
            r.inbox
                .titles
                .insert(vibe_agents::sets::SetMember::agent(row), title.into());
        }
        r.marks = store(&r.snapshot);
        r.inbox.refresh(&r.snapshot, &r.marks, None, 100);
        app
    }
    #[test]
    fn undo_deadline_and_physical_keys() {
        for (lang, clear, z, notice) in [
            (En, Char('e'), 'z', "Mark cleared · Ctrl+Z — undo"),
            (Ru, Char('у'), 'я', "Метка снята · Ctrl+Z — вернуть"),
        ] {
            let mut a = app(lang);
            let undo = KeyEvent::new(Char(z), Mods::CONTROL);
            let _ = a
                .agent_input(KeyEvent::new(clear, Mods::NONE), false)
                .unwrap();
            assert_eq!(a.roster.inbox.rows.len(), 1);
            feedback_frame(&a.roster.inbox, lang, notice, Some("03-mark-cleared-undo"));
            a.roster.pult.now_ms = 10100;
            let _ = a.agent_input(undo, false).unwrap();
            assert_eq!(a.roster.inbox.rows.len(), 2);
            assert!(a.roster.inbox.undo_clear.is_none());
            feedback_frame(&a.roster.inbox, lang, lang.tr("Inbox", "Входящие"), None);
            let _ = a
                .agent_input(KeyEvent::new(Backspace, Mods::NONE), false)
                .unwrap();
            let r = &mut a.roster;
            r.pult.now_ms += 10001;
            r.inbox.refresh(&r.snapshot, &r.marks, None, r.pult.now_ms);
            assert!(r.inbox.undo_clear.is_none());
            feedback_frame(&r.inbox, lang, lang.tr("Inbox", "Входящие"), None);
            let _ = a.agent_input(undo, false);
            assert_eq!(a.roster.inbox.rows.len(), 1);
        }
    }
    #[test]
    fn digits_stay_in_inbox_enter_opens() {
        for lang in [En, Ru] {
            let mut a = app(lang);
            let selected = a.roster.pult.selected().cloned();
            for choice in 1..=3 {
                let _ = a
                    .agent_input(
                        KeyEvent::new(Char(char::from(b'0' + choice)), Mods::NONE),
                        false,
                    )
                    .unwrap();
                assert!(a.roster.inbox_active);
                assert_eq!(a.roster.pult.selected(), selected.as_ref());
                let expected = if lang == En {
                    format!("Sent answer {choice}")
                } else {
                    format!("Ответ {choice} отправлен")
                };
                feedback_frame(
                    &a.roster.inbox,
                    lang,
                    &expected,
                    (choice == 1).then_some("04-asking-answered-in-place"),
                );
            }
            a.roster.inbox.record_answer(2, false);
            feedback_frame(
                &a.roster.inbox,
                lang,
                lang.tr("Answer not sent", "Не удалось отправить ответ"),
                None,
            );
            let _ = a
                .agent_input(KeyEvent::new(Enter, Mods::NONE), false)
                .unwrap();
            assert!(!a.roster.inbox_active);
            assert!(a.roster.marks.get(&EventId("build".into())).unwrap().read);
        }
    }
    #[test]
    fn review_digits_only_triage() {
        for digit in ['1', '2', '3'] {
            let mut a = app(Ru);
            a.roster.inbox.cursor = 1;
            assert!(a.roster.inbox.suggestion_focused());
            let _ = a
                .agent_input(KeyEvent::new(Char(digit), Mods::NONE), false)
                .unwrap();
            let r = &a.roster;
            let i = r.marks.get(&EventId("review".into())).unwrap();
            assert!(r.inbox_active && r.inbox.answer.is_none());
            assert_eq!(i.read, digit == '1');
            assert_eq!(
                i.snoozed_until_ms,
                (digit == '2').then_some(100 + DEFAULT_SNOOZE_MS)
            );
            assert_eq!(i.cleared, digit == '3');
            assert_eq!(r.inbox.undo_clear.is_some(), i.cleared);
        }
    }

    fn feedback_frame(inbox: &Inbox, lang: UiLang, expected: &str, capture: Option<&str>) {
        use crate::commands::tree::tui::theme::{PaletteName, Tier};
        use ratatui_core::{buffer::Buffer, layout::Rect};
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let area = Rect::new(0, 0, 120, 36);
        let mut buf = Buffer::empty(area);
        draw(area, &mut buf, inbox, &theme, lang, None);
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(expected), "{expected}: {text}");
        assert_eq!(text.contains("Ctrl+Z"), inbox.undo_clear.is_some());
        if lang == Ru
            && let Some(name) = capture
        {
            export_frame(&buf, name);
        }
    }
}
