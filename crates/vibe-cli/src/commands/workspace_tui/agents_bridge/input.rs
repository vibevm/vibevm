#![deny(unsafe_code)]
use super::*;
impl WorkspaceApp {
    pub(in super::super) fn focus_agent(&mut self, id: AgentId, enter: bool) -> Control<AppEvent> {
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
    pub(in super::super) fn open_new_agent(&mut self, provider: usize) {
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
    pub(in super::super) fn waiting(&mut self, step: agents_nav::Direction) -> Control<AppEvent> {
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
    pub(in super::super) fn agent_input(
        &mut self,
        k: KeyEvent,
        captures: bool,
    ) -> Option<Control<AppEvent>> {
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
