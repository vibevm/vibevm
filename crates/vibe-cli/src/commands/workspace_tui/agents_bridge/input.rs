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
        self.roster.pocket_active = false;
        self.roster.tasks_active = false;
        self.roster.tab = Tab::Other;
        if self.roster.scope().is_some_and(|s| !s.contains(&id)) {
            self.roster.pult.view = View::All;
        }
        self.roster.pult.query.clear();
        self.roster.pult.select(member.clone());
        let st = &mut self.roster.pult.stage;
        st.sync(&self.roster.snapshot.rows);
        st.place(member, st.layout.view.focus, enter);
        self.roster.acknowledge_focus(&id);
        if enter
            && self
                .roster
                .pult
                .stage
                .layout
                .current()
                .and_then(|i| self.roster.pult.stage.sessions.get(i))
                .is_some_and(|s| !s.hosted && s.terminal.is_none() && !s.sleeping)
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
        self.roster.pocket_active = false;
        self.roster.tasks_active = false;
        self.roster.tab = Tab::Other;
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
        if step == agents_nav::Direction::Forward
            && let Some(id) = self.roster.take_waiting_target()
        {
            return self.focus_agent(id, false);
        }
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
        if self.active == Screen::Agents && self.roster.pult.bot.is_some() {
            return self.roster_key(k);
        }
        if self.active == Screen::Agents
            && !captures
            && self.roster.tab == Tab::Other
            && !self.roster.tasks_active
            && !self.roster.inbox_active
            && !self.roster.pocket_active
            && k.code == K::Char('b')
            && k.modifiers == M::ALT
            && let Ok(dir) = state_dir()
            && let Some(chat) = agents_pult::bot_chat::Chat::open(&self.root, &dir)
        {
            self.roster.pult.bot = Some(chat);
            return Some(Control::Changed);
        }
        // Resolve ambiguous terminal punctuation before the stage's quote prefix.
        if self.active == Screen::Agents && !captures {
            use crate::commands::tree::tui::settings::physical_input::shifted_digit;
            if self.roster.tab == Tab::Other
                && !self.roster.tasks_active
                && !self.roster.inbox_active
                && !self.roster.pocket_active
                && self.roster.pult.crew_key(k)
            {
                self.roster.last = None;
                return Some(Control::Changed);
            }
            if self.roster.tab == Tab::History
                && self.roster.pult.stage.page.is_none()
                && matches!(k.code, K::Char('Ж' | 'ж' | 'О' | 'о' | 'П' | 'п'))
            {
                return history::input(self, k);
            }
            if let Some(d @ 1..=6) = shifted_digit(k)
                .or_else(|| (k.code == K::Char('6') && k.modifiers == M::SHIFT).then_some(6))
                && !(self.roster.inbox_active && self.roster.decisions.editing())
                && !(self.roster.tab == Tab::History && self.roster.history.editing)
                && !(self.roster.tasks_active && self.roster.tasks.search)
                && !(self.roster.pocket_active && self.roster.pocket_view.editing())
            {
                self.roster.last = None;
                self.roster.tasks_active = d == 3;
                self.roster.inbox_active = d == 2;
                self.roster.pocket_active = d == 4;
                self.roster.tab = match d {
                    5 => {
                        self.roster.history.workspace = self.root.clone();
                        Tab::History
                    }
                    6 => {
                        self.roster.automation.load(&self.root, self.lang);
                        Tab::Automation
                    }
                    _ => Tab::Other,
                };
                if d >= 3 {
                    self.roster.pult.stage.agent = false;
                }
                return Some(Control::Changed);
            }
            if self.roster.tab == Tab::Automation && self.roster.pult.stage.page.is_none() {
                return automations::input(self, k);
            }
            if self.roster.tab == Tab::History && self.roster.pult.stage.page.is_none() {
                return history::input(self, k);
            }
            if self.roster.inbox_active && self.roster.decisions.key(k, self.lang) {
                return Some(Control::Changed);
            }
            if self.roster.tasks_active
                && !self.roster.inbox_active
                && !self.roster.pocket_active
                && self.roster.pult.stage.page.is_none()
            {
                return tasks::input(self, k);
            }
            if self.roster.inbox_active && self.roster.inbox.undo_key(k, self.roster.pult.now_ms) {
                return self.roster_key(k);
            }
            if self.roster.inbox_active
                && (self.roster.inbox.suggestion_focused()
                    || self
                        .roster
                        .inbox
                        .selected()
                        .is_some_and(|i| i.attention_state == vibe_agents::AttentionState::Asking)
                        && matches!(k.code, K::Enter | K::Char('1'..='3')))
                && k.modifiers.is_empty()
                && matches!(k.code, K::Enter | K::Char(' ' | '0'..='9'))
            {
                return self.roster_key(k);
            }
        }
        if self.active == Screen::Agents
            && self.roster.pocket_active
            && self.roster.pult.stage.page.is_none()
            && !captures
        {
            let r = &mut self.roster;
            if !r.pocket_view.editing() && k.modifiers.is_empty() {
                match k.code {
                    K::F(2) => {
                        self.open_new_agent(0);
                        return Some(Control::Changed);
                    }
                    K::F(6) => {
                        r.pocket_active = false;
                        return Some(Control::Changed);
                    }
                    K::F(8) => {
                        let selected = r.pult.selected().cloned();
                        r.pult.stage.action("agents.interrupt", selected);
                        return Some(Control::Changed);
                    }
                    _ => {}
                }
            }
            if r.pult.stage.paused.is_some()
                && !r.pocket_view.editing()
                && matches!(
                    k.code,
                    K::Char('a' | 'A' | 'ф' | 'Ф' | 'r' | 'R' | 'к' | 'К')
                        | K::Esc
                        | K::Enter
                        | K::Tab
                )
                && let Some(result) =
                    self.stage_event(&ratatui_crossterm::crossterm::event::Event::Key(k))
            {
                return Some(result);
            }
            let r = &mut self.roster;
            let result = r.pocket_view.key(k, &mut r.pult.stage, self.lang);
            if result == agents_pocket::Action::Desk {
                r.pocket_active = false;
            }
            return (result != agents_pocket::Action::Ignored).then_some(Control::Changed);
        }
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
                (K::F(6), M::NONE) => {
                    r.pocket_active = true;
                    r.inbox_active = false;
                    r.tasks_active = false;
                    r.pult.stage.agent = false;
                }
                (K::F(6), M::SHIFT) if !r.inbox_active => {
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
            if matches!(k.code, K::Char('w' | 'W' | 'ц' | 'Ц'))
                && (k.modifiers - M::SHIFT).is_empty()
                && let Some((id, quote)) = r.inbox.quote()
            {
                let _ = self.focus_agent(id, false);
                if !self.roster.inbox_active {
                    self.roster.pult.stage.compose(Some(quote));
                }
                return Some(Control::Changed);
            }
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
            if let I::AnswerInPlace { agent_id, choice } = result {
                let sent = !persist || crate::commands::agents::runtime::request(
                    "pty.send",
                    serde_json::json!({"id": agent_id.0, "text": format!("{choice}\r"), "en": self.lang == UiLang::En}),
                ).is_ok_and(|reply| reply["written"] == 2);
                r.inbox.record_answer(choice, sent);
                if sent && choice == 3 {
                    let _ = self.focus_agent(agent_id, false);
                    if !self.roster.inbox_active {
                        self.roster.pult.stage.compose(None);
                    }
                }
                return Some(Control::Changed);
            }
            if persist
                && state_dir()
                    .and_then(|d| Ok(r.marks.save(&d.join("marks.json"))?))
                    .is_err()
            {
                self.worktree_notice("Cannot save inbox");
            }
            return Some(match result {
                I::Open(id) => self.focus_agent(id, false),
                I::SuggestionOption { .. } | I::Changed => Control::Changed,
                I::Ignored | I::AnswerInPlace { .. } => unreachable!(),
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
            A::Launch { args, enter } => {
                if let Err(e) = self.new_hosted(args, enter) {
                    self.worktree_notice(&e.to_string());
                }
                return Some(Control::Changed);
            }
            A::ViewChanged | A::None => {}
        }
        if self.roster.pult.consent.is_none()
            && let Some((args, enter, provider)) = self.roster.pending_launch.take()
        {
            use crate::commands::agents::runtime;
            let result = runtime::installed(provider)
                .and_then(|accepted| runtime::hooks(provider, Some(accepted)))
                .and_then(|_| self.new_hosted(args, enter));
            if let Err(e) = result {
                self.worktree_notice(&e.to_string());
            }
        }
        Some(Control::Changed)
    }
    pub(super) fn new_hosted(&mut self, args: Vec<String>, enter: bool) -> anyhow::Result<()> {
        use crate::commands::agents::runtime;
        let stage = &self.roster.pult.stage;
        let destination = launch_destination(
            &stage.settings.launch_host,
            &crate::commands::tree::tui::settings::TreeSettings::new().load(),
        );
        if !destination.is_empty() {
            anyhow::bail!(
                "{}: {destination}",
                self.lang
                    .tr("Remote launch unavailable", "Удалённый запуск недоступен")
            );
        }
        let provider = args
            .windows(2)
            .find(|a| a[0] == "--agent")
            .and_then(|a| Tier1Agent::from_app(&a[1]))
            .ok_or_else(|| anyhow::anyhow!("Unknown agent"))?;
        if runtime::hooks(provider, None)?.is_none() && !runtime::installed(provider)? {
            let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Missing home directory"))?;
            self.roster.pult.consent = Some(agents_pult::consent_modal::ConsentModal::new(
                vibe_agents::hooks::installer::plan_install(&home, &state_dir()?, &[provider]),
            ));
            self.roster.pending_launch = Some((args, enter, provider));
            return Ok(());
        }
        let row = runtime::launch_dialog(&self.root, args)?;
        self.roster.last = None;
        self.roster.refresh();
        let id = agents_host::Host::register(self, &row)
            .ok_or_else(|| anyhow::anyhow!("Agent status unavailable"))?;
        self.roster.pult.stage.agent = false;
        let _ = self.focus_agent(id.key().id.as_str().into(), enter);
        Ok(())
    }
}

fn launch_destination(explicit: &str, prefs: &vibe_settings::resolver::ResolvedPrefs) -> String {
    let host = if explicit.is_empty() {
        prefs
            .get("agents.hosts.default_host")
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
    } else {
        explicit
    };
    if host == "local" {
        String::new()
    } else {
        host.to_owned()
    }
}
#[test]
// effect-witness: SET-GENERAL-DEFAULT-WORKTREE-HOST
fn shell_default_host() {
    let target = |host: &str| {
        launch_destination(
            "",
            &vibe_settings::resolver::resolve(
                vibe_settings::loader::LayeredRaw {
                    l1: toml::from_str(&format!("agents.hosts.default_host='{host}'")).unwrap(),
                    ..Default::default()
                },
                &crate::commands::tree::tui::settings::build_schema(),
                Default::default(),
                Default::default(),
            ),
        )
    };
    assert_eq!(target("local"), "");
    assert_eq!(target("remote"), "remote");
}
