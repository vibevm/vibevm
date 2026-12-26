#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::render::{View, line};
use super::*;
use crate::commands::tree::tui::ui::editor_chrome::*;
use ratatui_crossterm::crossterm::event::{
    KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers as Mods,
};
use vibe_agents::attention::DEFAULT_SNOOZE_MS;

// Keep the physical bindings and their on-screen labels together.
impl View<'_> {
    pub fn ribbon(&mut self, a: Rect) {
        let l = self.l;
        let tabs = [
            (l.tr("A", "А"), l.tr("Agent", "Агент")),
            (l.tr("T", "Т"), l.tr("Text", "Текст")),
            (l.tr("V", "В"), l.tr("View", "Вид")),
            (l.tr("R", "П"), l.tr("Review", "Проверка")),
        ]
        .into_iter()
        .map(|(key, label)| AgentsRibbonTab {
            key: key.chars().next().unwrap(),
            label: label.into(),
        })
        .collect();
        draw_agents_ribbon(
            a,
            &AgentsRibbonSpec {
                tabs,
                active_tab: 0,
                expanded: false,
                right_context: l.tr("show: all ▾", "показать: все ▾").into(),
                groups: vec![],
                all_commands_label: l.tr("All commands", "Все команды").into(),
            },
            self.t,
            self.b,
        );
    }
    pub fn footer(&mut self, a: Rect) {
        let l = self.l;
        let i = self.i;
        let t = self.t;
        let zero = i.rows.is_empty();
        let label = l.tr("Inbox: ", "Входящие: ");
        self.put(a, 0, 0, label, t.role_fg(Role::Iris));
        let compact = a.width < 90;
        let mut hint = if compact && zero {
            l.tr("empty · Right — history · Enter — agent", "пусто · → — история · Enter — к агенту")
        } else if zero {
            l.tr("empty · ▸ Read today opens history · Enter — open agent","пусто · ▸ «Прочитано сегодня» раскрывает историю · Enter — к агенту")
        } else if i.suggestion_focused() {
            l.tr("1 Mark read · 2 Snooze 15m · 3 Clear · Enter Open","1 Прочитано · 2 Отложить 15 мин · 3 Убрать · Enter Открыть")
        } else if compact && i.rows[i.cursor].asking(){
            l.tr("1–3 Answer · U Read · Z Snooze · E Clear · Enter Open", "1–3 Ответ · Г Прочитано · Я Отложить · У Убрать · Enter")
        } else if i.rows[i.cursor].asking() {
            l.tr("↑↓ — event · 1 2 3 — answer here · U — read · Z — snooze · E — clear · Enter — open agent", "↑↓ — событие · 1 2 3 — ответить на месте · Г — прочитано · Я — отложить · У — убрать · Enter — к агенту")
        } else {
            l.tr("↑↓ — event · U — read · Z — snooze · E — clear · Enter — open agent","↑↓ — событие · Г — прочитано · Я — отложить · У — убрать · Enter — к агенту")
        }.to_owned();
        if let Some((id, n, sent)) = &i.answer
            && i.selected().is_some_and(|v| &v.event_id == id)
        {
            hint = if !sent {
                l.tr("Answer not sent", "Не удалось отправить ответ").into()
            } else if l == UiLang::En {
                format!("Sent answer {n}")
            } else {
                format!("ответ {n} отправлен")
            };
        }
        if i.undo_clear.is_some() {
            hint = l
                .tr(
                    "Mark cleared · Ctrl+Z — undo",
                    "Метка снята · Ctrl+Z — вернуть",
                )
                .into();
        }
        self.put(
            a,
            label.chars().count() as u16,
            0,
            &hint,
            t.role_fg(Role::Subtext),
        );
        let mut segments = Vec::new();
        let mut add = |text: String, role| {
            segments.push(StatusSegmentStyled {
                text,
                role: Some(role),
                bold: false,
            })
        };
        let waiting = i.rows.iter().filter(|v| v.asking()).count();
        add(
            format!("{waiting} {}", l.tr("need answer", "нужен ответ")),
            if waiting == 0 {
                Role::Success
            } else {
                Role::Love
            },
        );
        if zero {
            add(
                format!("{} {}", i.day.runners.len(), l.tr("working", "работают")),
                Role::Foam,
            );
        } else {
            let failed = i
                .rows
                .iter()
                .filter(|v| v.section == Section::Failed)
                .count();
            let done = i
                .rows
                .iter()
                .filter(|v| v.section == Section::Review)
                .count();
            add(format!("{failed} {}", l.tr("failed", "сбой")), Role::Love);
            add(format!("{done} {}", l.tr("done", "готово")), Role::Success);
        }
        add(
            format!("{} {}", i.day.recent.len(), l.tr("read", "прочитано")),
            Role::Subtext,
        );
        add(
            l.tr("alert: waiting > 2 min", "звать: ждёт > 2 мин").into(),
            Role::Muted,
        );
        if compact {
            segments.pop();
        }
        draw_agents_status(
            line(a, 1),
            &segments,
            Some(&ModeToggle {
                left: l.tr("Desk", "Пульт").into(),
                right: l.tr("Agent", "Агент").into(),
                right_active: false,
            }),
            t,
            self.b,
        );
        draw_agents_fkeys(
            line(a, 2),
            &[
                ("F1", l.tr("Search", "Поиск")),
                ("F2", l.tr("New", "Новый")),
                ("F3", l.tr("Changes", "Изменения")),
                ("F4", l.tr("Inspector", "Инспектор")),
                ("F5", l.tr("Answer", "Ответить")),
                ("F6", l.tr("Pocket", "Карман")),
                ("F7", l.tr("Find", "Найти")),
                ("F8", l.tr("Snooze", "Отложить")),
                ("F9", l.tr("Ribbon", "Лента")),
                ("F10", l.tr("Exit", "Выход")),
            ],
            t,
            self.b,
        );
    }
}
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
    pub(crate) fn quote(&self) -> Option<(AgentId, (String, String))> {
        let row = self.rows.get(self.cursor)?;
        let id = row.item.agent_id.clone();
        Some((id.clone(), (id.0, detail(row).to_owned())))
    }
    pub(super) fn sent(&self, id: &EventId, l: UiLang) -> Option<String> {
        self.answer
            .as_ref()
            .filter(|(event, _, sent)| event == id && *sent)
            .map(|(_, n, _)| {
                if l == UiLang::En {
                    format!("Sent answer {n}")
                } else {
                    format!("ответ {n} отправлен")
                }
            })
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
        if shift && !matches!(code, Down | Char('u' | 'j' | 'k')) {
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
            Down if shift => {
                if let Some(current) = self.selected()
                    && let Some(n) = (self.cursor + 1..self.rows.len())
                        .chain(0..self.cursor)
                        .find(|&n| {
                            let other = &self.rows[n].item;
                            other.agent_id == current.agent_id && other.host_id == current.host_id
                        })
                {
                    self.cursor = n;
                }
                return Changed;
            }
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
                if choice == 3 {
                    assert!(!a.roster.inbox_active);
                    assert!(a.roster.pult.stage.message.take().is_some());
                    a.roster.inbox_active = true;
                } else {
                    assert!(a.roster.inbox_active);
                    assert_eq!(a.roster.pult.selected(), selected.as_ref());
                }
                let expected = if lang == En {
                    format!("Sent answer {choice}")
                } else {
                    format!("ответ {choice} отправлен")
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
