#![deny(unsafe_code)]
use super::*;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Quick {
    pub id: String,
    pub project: Option<String>,
    pub label: String,
    pub text: String,
    pub enter: bool,
}
impl Quick {
    pub fn bytes(&self, session: &Session) -> Option<Vec<u8>> {
        if !session.shell
            || session.terminal.is_none()
            || self.project.as_ref().is_some_and(|p| p != &session.project)
            || self.text.trim().is_empty()
            || self.text.encode_utf16().count() > 4000
        {
            return None;
        }
        let mut s = self
            .text
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("; ");
        if self.enter {
            s.push('\r')
        }
        Some(s.into_bytes())
    }
}
#[derive(Clone, Debug)]
pub enum Item {
    Cancel,
    Batch(Vec<Target>, bool),
    Quit(Vec<Target>),
    Consent(Target, u64, &'static str),
    Slot(char),
    Recipient(Target, String, String),
    EditPreset(char),
    Pocket(usize),
    Pick(Id),
    Rail(&'static str, Target),
    Place(Id, SlotId),
    Stop(Vec<Target>, bool),
    Wake(Target),
    Restart(Target, bool),
    Run(Target, Quick),
    Action(&'static str),
    Layout(Preset),
    Rename(Target),
}
pub struct Dialog {
    pub focus: DangerModalState,
    pub guard: Option<Target>,
    pub title: String,
    pub rows: Vec<(String, Item)>,
    pub index: usize,
    pub rename: Option<String>,
}
impl Dialog {
    pub fn destructive(&self) -> Option<&Item> {
        self.rows
            .get(1)
            .map(|r| &r.1)
            .filter(|i| matches!(i, Item::Stop(..) | Item::Quit(..) | Item::Batch(..)))
    }

    pub fn new(title: &str) -> Self {
        Self {
            title: title.into(),
            guard: None,
            focus: DangerModalState::new(),
            rows: vec![],
            index: 0,
            rename: None,
        }
    }
    pub fn add(&mut self, label: impl Into<String>, item: Item) {
        self.rows.push((label.into(), item))
    }
    pub fn wake(title: &str, t: Target, ru: bool) -> Self {
        let mut d = Self::new(if ru {
            "Агент спит · Enter — разбудить и продолжить сессию"
        } else {
            "Sleeping · Enter to wake and resume"
        });
        d.add(title, Item::Wake(t));
        d
    }
    pub fn exit(title: &str, t: Target, resume: bool, ru: bool) -> Self {
        let mut d = Self::new(title);
        d.add(
            if ru {
                "Перезапустить"
            } else {
                "Restart"
            },
            Item::Restart(t.clone(), false),
        );
        if resume {
            d.add(
                if ru {
                    "Продолжить сессию"
                } else {
                    "Resume session"
                },
                Item::Restart(t, true),
            )
        }
        d
    }
    pub fn recent(ids: Vec<Id>, index: usize, stage: &Stage) -> Self {
        let ru = stage.ru;
        let mut d = Self::new(if ru {
            "Недавние агенты"
        } else {
            "Recent agents"
        });
        d.index = index;
        for id in ids {
            let s = &stage.sessions[&id];
            let kind = if s.shell {
                if ru { "оболочка" } else { "shell" }
            } else {
                s.provider
                    .map_or(if ru { "агент" } else { "agent" }, Tier1Agent::slug)
            };
            let mut label = format!("{} · {kind} · {}", stage.title(&id), stage.worktree(&id));
            if !s.local && !matches!(id.key().host.0.as_str(), "local" | "") {
                label.push_str(&format!(" · {}", id.key().host.0));
            }
            d.add(label, Item::Pick(id));
        }
        d
    }
    pub fn shortcuts(&mut self, km: &vibe_actions::Keymap) {
        for (label, item) in &mut self.rows {
            if let Item::Action(id) = item
                && let Some(b) = km
                    .bindings()
                    .iter()
                    .find(|b| b.addr.group() == "vibe.agents" && b.addr.name() == *id)
            {
                let key = vibe_actions::format_chord(&b.chord);
                label.push_str("  ");
                label.push_str(&if key.len() == 1 {
                    key.to_ascii_uppercase()
                } else {
                    key
                });
            }
        }
    }
    pub fn pane(s: &Session, ru: bool) -> Self {
        let name = if ru { "Окно" } else { "Pane" };
        let mut d = Self::new(&format!("{name} · {}", s.title));
        for (id, en, label) in [
            ("pane.copy.clean", "Copy selection", "Копировать выделенное"),
            ("paste", "Paste", "Вставить"),
            ("selection.pocket", "Save to Pocket", "Взять в Карман"),
            ("pane.find", "Find in pane", "Найти в окне"),
            ("stage.pane.zoom", "Zoom pane", "Развернуть окно"),
            ("stage.pane.side", "Open beside", "Открыть рядом"),
            ("stage.pane.place", "Move to grid", "Переместить в сетку"),
            ("rename", "Rename…", "Переименовать…"),
            ("pane.clear", "Clear screen", "Очистить экран"),
            ("reset", "Reset terminal", "Сбросить терминал"),
            ("restart", "Restart terminal…", "Перезапустить терминал…"),
            ("agents.interrupt", "Interrupt", "Прервать"),
            ("agents.stop", "Stop agent…", "Остановить агента…"),
            (
                "pane.copy.screen",
                "Copy as displayed",
                "Копировать как на экране",
            ),
            ("message", "Message", "Сообщение"),
            (
                "send-exit",
                "Send Ctrl+] to pane",
                "Передать Ctrl+] в панель",
            ),
            ("quick", "Presets", "Заготовки"),
            ("context", "Copy context", "Копировать контекст"),
            ("fork", "Fork to new worktree…", "Ответвить в новое дерево…"),
            ("stage.pane.remove", "Remove from stage", "Убрать с панели"),
            ("session", "Copy session ID", "Копировать ID сессии"),
            ("agent", "Copy agent ID", "Копировать ID агента"),
            ("slot", "Copy pane ID", "Копировать ID панели"),
        ] {
            if id == "restart" && !(s.local && s.hosted)
                || id == "fork" && s.provider.is_none()
                || id == "session" && s.session_id.is_empty()
                || id == "agent" && s.shell
            {
                continue;
            }
            d.add(if ru { label } else { en }, Item::Action(id))
        }
        d
    }
}
impl Stage {
    pub fn batch_labels(restart: bool, ru: bool, n: usize) -> (String, String) {
        match (restart, ru) {
            (true, true) => (
                format!("Перезапустить демон — остановит {n} агентов?"),
                format!("Перезапустить и остановить {n}"),
            ),
            (true, false) => (
                format!("Restart daemon — stops {n} agents?"),
                format!("Restart and stop {n}"),
            ),
            (false, true) => (
                "Остановить всех локальных агентов?".into(),
                format!("Остановить {n}"),
            ),
            (false, false) => ("Stop all local agents?".into(), format!("Stop {n}")),
        }
    }
    pub fn batch_prompt(&mut self, restart: bool) {
        let targets: Vec<_> = self
            .order
            .iter()
            .filter(|id| {
                self.live(id)
                    && self.sessions[*id].hosted
                    && self.sessions[*id].local
                    && (restart || !self.sessions[*id].shell)
            })
            .map(|id| self.target(id))
            .collect();
        let n = targets.len();
        // Keep the command menu count and daemon defer semantics independent of modal chrome.
        use vibe_agents::daemon::service::{restart_choices, restart_choices_en};
        let (mut title, mut action) = Self::batch_labels(restart, self.ru, n);
        let cancel = if restart {
            let [restart_action, defer] = if self.ru {
                restart_choices(n)
            } else {
                restart_choices_en(n)
            };
            action = restart_action;
            defer
        } else {
            title = format!("{title} ({n})");
            if self.ru {
                "Отмена".into()
            } else {
                "Cancel".into()
            }
        };
        let mut d = Dialog::new(&title);
        d.add(cancel, Item::Cancel);
        d.add(action, Item::Batch(targets, restart));
        self.dialog = Some(d);
    }
    pub fn quit_prompt(&mut self) {
        let targets: Vec<_> = self
            .order
            .iter()
            .filter(|id| {
                self.live(id)
                    && self.sessions[*id].hosted
                    && self.sessions[*id].local
                    && !self.sessions[*id].shell
            })
            .map(|id| self.target(id))
            .collect();
        let mut d = Dialog::new(if self.ru {
            "Выйти и остановить агентов?"
        } else {
            "Quit and stop agents?"
        });
        d.add(if self.ru { "Отмена" } else { "Cancel" }, Item::Cancel);
        d.add(
            if self.ru {
                "Выйти и остановить агентов"
            } else {
                "Quit and stop agents"
            },
            Item::Quit(targets),
        );
        self.dialog = Some(d);
    }
    pub fn confirm(&mut self, id: &Id, sleep: bool) {
        let Some(session) = self.sessions.get(id) else {
            return;
        };
        if !self.live(id) {
            return;
        }
        if !sleep && session.shell && (!self.settings.guard || session.running.is_none()) {
            self.requests.push_back(Request::Stop(self.target(id)));
            return;
        }
        if session.shell
            && !sleep
            && let Some(process) = &session.running
        {
            let mut d = Dialog::new(&vibe_agents::daemon::shell::close_prompt(process, self.ru));
            d.guard = Some(self.target(id));
            d.add(if self.ru { "Отмена" } else { "Cancel" }, Item::Cancel);
            d.add(
                if self.ru {
                    "Остановить"
                } else {
                    "Stop"
                },
                Item::Stop(vec![self.target(id)], false),
            );
            self.dialog = Some(d);
            return;
        }
        let targets: Vec<_> = self
            .order
            .iter()
            .filter(|m| {
                self.live(m)
                    && if sleep {
                        m.key().host == id.key().host
                            && self.sessions[*m].root == session.root
                            && (self.sessions[*m].shell || self.sessions[*m].resumable)
                    } else {
                        *m == id
                    }
            })
            .map(|m| self.target(m))
            .collect();
        if targets.is_empty() {
            return;
        }
        let label = match (sleep, self.ru) {
            (true, true) => "Усыпить дерево…",
            (true, false) => "Sleep worktree…",
            (false, true) => "Остановить…",
            _ => "Stop…",
        };
        let mut d = Dialog::new(label);
        d.add(if self.ru { "Отмена" } else { "Cancel" }, Item::Cancel);
        d.add(label, Item::Stop(targets, sleep));
        self.dialog = Some(d)
    }
    pub fn perform(&mut self, item: Item) {
        match item {
            Item::Cancel => (),
            Item::Recipient(target, title, text) if self.valid(&target) => {
                self.compose(Some((title, text)));
                if let Some(m) = &mut self.message {
                    m.recipient = Some(target);
                    m.mode = 1;
                }
            }
            Item::Consent(t, n, key) => self.consent_choice = Some((t, n, key)),
            Item::Slot(slot) => self.run_slot(slot),
            Item::Pocket(index) => {
                let text = self
                    .pocket
                    .search(None, None, "")
                    .nth(index)
                    .map(|f| f.text.clone());
                if let Some(text) = text {
                    self.captured = Some((text, true));
                }
            }
            Item::Batch(targets, restart) => {
                self.requests.push_back(Request::Batch(targets, restart))
            }
            Item::Quit(mut targets) => {
                targets.retain(|t| self.valid(t));
                self.requests.push_back(Request::Quit(targets));
            }
            Item::Rail(action, t) if self.valid(&t) => self.action(action, Some(t.0)),
            Item::Pick(id) if self.live(&id) => self.place(id, self.layout.view.focus, false),
            Item::Place(id, slot) => self.place(id, slot, false),
            Item::Layout(p) => {
                self.layout.preset(p);
            }
            Item::Stop(mut targets, sleep) => {
                let n = targets.len();
                targets.retain(|t| {
                    self.valid(t)
                        && (!sleep || self.sessions[&t.0].shell || self.sessions[&t.0].resumable)
                });
                if n != targets.len() {
                    self.status = format!(
                        "{}: {}",
                        if self.ru {
                            "Уже завершились или недоступны"
                        } else {
                            "Already exited or unavailable"
                        },
                        n - targets.len()
                    )
                }
                if !targets.is_empty() {
                    if sleep {
                        self.requests.push_back(Request::Sleep(targets))
                    } else {
                        for t in targets {
                            self.requests.push_back(Request::Stop(t))
                        }
                    }
                }
            }
            Item::Wake(t)
                if self.target(&t.0) == t
                    && self.sessions.get(&t.0).is_some_and(|s| s.sleeping) =>
            {
                self.requests.push_back(Request::Wake(t))
            }
            Item::Restart(t, resume)
                if self.target(&t.0) == t
                    && self.sessions.get(&t.0).is_some_and(|s| {
                        if resume {
                            s.ended && s.resumable
                        } else {
                            s.hosted && s.local
                        }
                    }) =>
            {
                self.requests.push_back(Request::Restart(t, resume))
            }
            Item::Run(t, q) if self.valid(&t) => {
                if let Some(bytes) = q.bytes(&self.sessions[&t.0]) {
                    self.write(&t.0, vec![bytes]);
                    self.layout.rail = false
                }
            }
            Item::Action("pane.find") => {
                self.find_key(KeyEvent::new(K::F(7), M::NONE));
            }
            Item::Action("selection.pocket") => {
                self.selection_key(KeyEvent::new(K::Char('d'), M::NONE));
            }
            Item::Action("stage.pane.side") => {
                if self.layout.view.preset == Preset::Focus {
                    self.layout.preset(Preset::Pair(Some(layout::Axis::Across)));
                }
                self.action("stage.pane.place", None);
            }
            Item::Action(name) => self.action(name, None),
            _ => (),
        }
    }
    pub fn modal(&mut self, k: KeyEvent, recent: bool) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        if k.code == K::Esc {
            return;
        }
        if let Some(action) = d.destructive().cloned() {
            let result = match k.code {
                K::Char('1')
                    if d.guard.is_some()
                        && k.modifiers.is_empty()
                        && k.kind == KeyEventKind::Press =>
                {
                    DangerOutcome::Confirmed
                }
                K::Char('3') if d.guard.is_some() => DangerOutcome::Cancelled,
                K::Char('в' | 'В')
                    if self.ru
                        && matches!(action, Item::Quit(_))
                        && k.kind == KeyEventKind::Press
                        && (k.modifiers - M::SHIFT) == M::ALT =>
                {
                    DangerOutcome::Confirmed
                }
                K::Down | K::Up => {
                    d.focus
                        .handle_key(KeyEvent::new_with_kind(K::Tab, M::NONE, k.kind))
                }
                _ => d.focus.handle_key(k),
            };
            match result {
                DangerOutcome::Confirmed => self.perform(action),
                DangerOutcome::Cancelled => (),
                DangerOutcome::Pending => {
                    d.index = usize::from(d.focus.confirmed_selected);
                    self.dialog = Some(d)
                }
            }
            return;
        }
        if self.preset_key(&mut d, k) {
            return;
        }
        if let Some(text) = &mut d.rename {
            match k.code {
                K::Char(c) if !c.is_control() && text.len() < 256 => text.push(c),
                K::Backspace => {
                    text.pop();
                }
                K::Enter => {
                    if let Some((_, Item::Rename(t))) = d.rows.first()
                        && self.valid(t)
                    {
                        self.sessions.get_mut(&t.0).unwrap().title = text.clone();
                        self.requests
                            .push_back(Request::Rename(t.clone(), text.clone()))
                    }
                    return;
                }
                _ => (),
            }
        } else if !d.rows.is_empty() {
            let n = d.rows.len();
            match k.code {
                K::Left if matches!(d.rows[d.index].1, Item::Layout(_)) => {
                    d.index = d.index.saturating_sub(1)
                }
                K::Right if matches!(d.rows[d.index].1, Item::Layout(_)) => {
                    d.index = (d.index + 1).min(n - 1)
                }
                K::Up => d.index = (d.index + n - 1) % n,
                K::Down => d.index = (d.index + 1) % n,
                K::Char(c) if matches!(d.rows[d.index].1, Item::Slot(_)) => {
                    if let Some(key) = vibe_agents::transfer::presets::slot_key(c)
                        && let Some(i) = d
                            .rows
                            .iter()
                            .position(|(_, it)| matches!(it,Item::Slot(k) if *k==key))
                    {
                        d.index = i;
                    }
                }
                _ if recent => d.index = (d.index + 1) % n,
                K::Enter => {
                    self.perform(d.rows[d.index].1.clone());
                    return;
                }
                K::Char(c @ '1'..='9') => {
                    if let Some((_, Item::Layout(_))) = d.rows.get(c as usize - '1' as usize) {
                        d.index = c as usize - '1' as usize;
                    }
                    if let Some((_, item @ Item::Place(..))) = d.rows.get(c as usize - '1' as usize)
                    {
                        self.perform(item.clone());
                        return;
                    }
                }
                _ => (),
            }
        }
        self.dialog = Some(d)
    }
}

#[test]
fn multiline_quick() {
    let session = Session {
        shell: true,
        terminal: Some(Arc::new(Mutex::new(Terminal::new(40, 8, 1)))),
        ..Default::default()
    };
    let q = Quick {
        id: String::new(),
        project: None,
        label: String::new(),
        text: "  a \r\n \n\t\rb   \n".into(),
        enter: true,
    };
    assert_eq!(q.bytes(&session).unwrap(), b"a; b\r");
}
