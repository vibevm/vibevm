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
        if self.active == Screen::Agents
            && self.roster.inbox_active
            && self.roster.pult.stage.paused.is_some()
            && !self.navigation_open()
            && !self.is_selector()
            && matches!(event,Event::Key(k) if matches!(k.code,K::Char('r'|'R'|'к'|'К')) && (k.modifiers-M::SHIFT).is_empty() && k.kind==KeyEventKind::Press)
        {
            self.roster
                .pult
                .stage
                .requests
                .push_back(Request::ResumeAutomation);
            return Some(Control::Changed);
        }
        if self.active != Screen::Agents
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
        let selected = p.selected().cloned();
        let stage = &mut p.stage;
        stage.ru = matches!(self.lang, super::super::UiLang::Ru);
        stage.sync(&self.roster.snapshot.rows);
        let opening = stage.dialog.is_none();
        let handled = match event {
            Event::Key(k) => stage.key(*k, self.user_keymap.effective_keymap(), selected),
            Event::Mouse(m) => stage.mouse(*m),
            Event::Paste(text) => {
                if stage.dialog.is_none() && stage.page.is_none() && stage.recovery.is_none() {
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
        if let Some(text) = stage.clipboard.take()
            && match clipboard::ClipboardMode::current() {
                clipboard::ClipboardMode::Local => arboard::Clipboard::new()
                    .and_then(|mut c| c.set_text(text))
                    .is_err(),
                mode => clipboard::copy(&text, mode).is_err(),
            }
        {
            stage.status = stage.clipboard_error()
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
