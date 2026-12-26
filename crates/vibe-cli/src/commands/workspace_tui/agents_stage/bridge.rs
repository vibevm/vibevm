#![deny(unsafe_code)]
use super::super::{AppEvent, Control, NavIntent, Screen, WorkspaceApp, clipboard};
use super::*;
impl WorkspaceApp {
    pub(crate) fn open_agent_settings(&mut self) {
        if self.navigate(Screen::Agents, NavIntent::Plain) {
            self.roster.inbox_active = false;
            let s = &mut self.roster.pult.stage;
            s.agent = false;
            s.page = Some(settings::Page {
                resume: s.settings_resume.clone(),
                ..Default::default()
            })
        }
    }
    pub(in crate::commands::workspace_tui) fn stage_event(
        &mut self,
        event: &Event,
    ) -> Option<Control<AppEvent>> {
        if self.active == Screen::Agents && self.roster.pult.stage.pause_details {
            if matches!(event,Event::Key(k) if k.kind==KeyEventKind::Press && matches!(k.code,K::Esc|K::Enter))
            {
                self.roster.pult.stage.pause_details = false;
            }
            return Some(Control::Changed);
        }
        if self.active == Screen::Agents && self.roster.pult.stage.confirm_resume {
            let stage = &mut self.roster.pult.stage;
            if let Event::Key(k) = event
                && k.kind == KeyEventKind::Press
            {
                let result = match k.code {
                    K::Char('т' | 'Т') => DangerOutcome::Cancelled,
                    K::Enter if !k.modifiers.is_empty() => DangerOutcome::Pending,
                    _ => stage
                        .normal_focus
                        .get_or_insert_with(DangerModalState::normal)
                        .handle_key(*k),
                };
                if result != DangerOutcome::Pending {
                    stage.confirm_resume = false;
                    if result == DangerOutcome::Confirmed && stage.paused.is_some() {
                        stage.requests.push_back(Request::ResumeAutomation);
                    }
                }
            }
            return Some(Control::Changed);
        }
        if self.active == Screen::Agents
            && self.roster.pocket_active
            && self.roster.pocket_view.editing()
        {
            return None;
        }
        if self.active == Screen::Agents
            && (self.roster.inbox_active
                || (!self.roster.pult.captures()
                    && !self.roster.pult.stage.link_popup
                    && self.roster.pult.stage.hints.is_none()
                    && self.roster.pult.stage.link.is_none()))
            && self.roster.pult.stage.paused.is_some()
            && !self.navigation_open()
            && !self.jobs_open()
            && !self.cache_open()
            && !self.composer_open()
            && self.project_picker.is_none()
            && !self.is_selector()
            && matches!(event,Event::Key(k) if matches!(k.code,K::Char('r'|'R'|'к'|'К'|'a'|'A'|'ф'|'Ф')) && (k.modifiers-M::SHIFT).is_empty() && k.kind==KeyEventKind::Press)
        {
            if matches!(event,Event::Key(k) if matches!(k.code,K::Char('a'|'A'|'ф'|'Ф'))) {
                self.roster.pult.stage.pause_details = true;
            } else {
                self.roster.pult.stage.action("resume", None);
            }
            return Some(Control::Changed);
        }
        if self.active != Screen::Agents
            || self.roster.pocket_active
            || self.roster.inbox_active
            || self.navigation_open()
            || self.jobs_open()
            || self.cache_open()
            || self.composer_open()
            || self.project_picker.is_some()
            || self.is_selector()
        {
            return None;
        }
        let p = &mut self.roster.pult;
        if p.other_modal() {
            return None;
        }
        if p.browser_active() && p.mapped_browser_event(event, self.user_keymap.effective_keymap())
        {
            return Some(Control::Changed);
        }
        let selected = p.selected().cloned();
        let stage = &mut p.stage;
        stage.ru = matches!(self.lang, super::super::UiLang::Ru);
        stage.sync(&self.roster.snapshot.rows);
        if matches!(event,Event::Key(k) if k.code==K::Esc)
            && !stage.captures()
            && !stage.link_popup
            && stage.hints.is_none()
            && !self.omni.search.content.highlights.is_empty()
        {
            self.omni.search.content.clear();
            for session in stage.sessions.values_mut() {
                session.display.global = None;
            }
            return Some(Control::Changed);
        }
        if stage.unc && !matches!(event, Event::Key(_)) {
            return Some(Control::Changed);
        }
        let opening = stage.dialog.is_none();
        let handled = match event {
            Event::Key(k) => stage.key(*k, self.user_keymap.effective_keymap(), selected),
            Event::Mouse(m) => stage.mouse(*m),
            Event::Paste(text) => {
                if let Some(m) = &mut stage.message {
                    if m.draft.len() + text.len() <= 262144 {
                        m.draft.push_str(text);
                    }
                } else if stage.dialog.is_none() && stage.page.is_none() && stage.recovery.is_none()
                {
                    stage.paste(text, false)
                }
                true
            }
            Event::FocusGained => {
                stage.requests.push_back(Request::Refresh);
                true
            }
            _ => false,
        };
        if opening
            && let Some(d) = &mut stage.dialog
            && d.rows
                .iter()
                .any(|(_, i)| matches!(i, Item::Action("pane.copy.clean")))
        {
            d.shortcuts(self.user_keymap.effective_keymap());
        }
        if !handled {
            return None;
        }
        let content = &mut self.omni.search.content;
        if let Some(text) = stage.clipboard.take() {
            stage.remember(text.clone(), false);
            stage.status = match clipboard::write(&text) {
                Ok(route) => route.label(self.lang),
                Err(()) => stage.clipboard_error(),
            };
        }
        if let Some((text, quote)) = stage.captured.take() {
            let item = super::super::search_clip::clip(None, None, text);
            if quote {
                stage.compose(Some((
                    stage
                        .layout
                        .current()
                        .map(|id| stage.title(id).to_owned())
                        .unwrap_or_default(),
                    item.title,
                )));
            } else {
                content.clips.insert(0, item);
                content.clips.truncate(100);
            }
        }
        if let Some((cli, branch, context)) = stage.fork.take()
            && let Some(i) = Tier1Agent::ALL.iter().position(|a| *a == cli)
        {
            self.open_new_agent(i);
            if let Some(d) = &mut self.roster.pult.new_dialog {
                d.branch = branch;
                d.task = context
            }
        }
        Some(Control::Changed)
    }
}

#[test]
fn desk_f6_opens_pocket_and_pause_details_are_read_only() {
    use super::super::{Screen, WorkspaceApp};
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    app.roster.pult.stage.paused = Some("pressure".into());
    for code in [K::F(6), K::Char('Ф')] {
        let _ = app
            .agent_input(KeyEvent::new(code, M::NONE), false)
            .unwrap();
    }
    assert!(app.roster.pocket_active);
    assert!(app.roster.pult.stage.pause_details);
    let _ = app
        .agent_input(KeyEvent::new(K::Esc, M::NONE), true)
        .unwrap();
    assert!(!app.roster.pult.stage.pause_details);
    assert!(app.roster.pult.stage.requests.is_empty());
}
