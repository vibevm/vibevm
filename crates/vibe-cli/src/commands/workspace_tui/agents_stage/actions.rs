#![deny(unsafe_code)]
use super::*;
impl Stage {
    pub fn copy_text(&mut self, text: String) {
        if text.len() > copy::MAX {
            self.status = super::sentence("text-too-large", self.ru)
        } else if !text.is_empty() {
            self.clipboard = Some(text)
        }
    }
    pub fn action(&mut self, name: &str, selected: Option<Id>) {
        self.status.clear();
        use Preset::*;
        use layout::Axis::*;
        let russian = self.ru;
        let tr = |en: &'static str, ru: &'static str| if russian { ru } else { en };
        let current = self.layout.current().cloned();
        let target = if self.layout.rail {
            selected.or(current.clone())
        } else {
            current.clone()
        };
        match name {
            "stage.layout.cycle" => {
                self.activated = true;
                self.layout.cycle()
            }
            "stage.layout.choose" => {
                let mut d = Dialog::new(tr("View", "Вид"));
                for (label, p) in [
                    (tr("Focus", "Фокус"), Focus),
                    (tr("Pair · beside", "Пара · рядом"), Pair(Some(Across))),
                    (tr("Pair · stacked", "Пара · стопкой"), Pair(Some(Down))),
                    (tr("Main", "Главный"), Main(3)),
                    (tr("Grid 2×2", "Сетка 2×2"), Grid(2)),
                    (tr("Grid 3×3", "Сетка 3×3"), Grid(3)),
                ] {
                    if p.compile(self.layout.area).is_some() {
                        d.add(label, Item::Layout(p))
                    }
                }
                d.add(tr("Equalize", "Выровнять"), Item::Action("stage.equalize"));
                if self.paused.is_some() {
                    d.add(tr("Resume", "Возобновить"), Item::Action("resume"))
                } else {
                    d.add(
                        tr("Pause automations", "Приостановить автоматизации"),
                        Item::Action("pause"),
                    )
                }
                self.dialog = Some(d);
                self.activated = true
            }
            "quit.stop" => self.quit_prompt(),
            "resume" => {
                self.confirm_resume = self.paused.is_some();
                self.normal_focus = Some(DangerModalState::normal());
            }
            "pause" => self
                .requests
                .push_back(Request::PauseAutomation("manual".into())),
            "stage.pane.shrink" => self.layout.resize(-0.02),
            "stage.pane.grow" => self.layout.resize(0.02),
            "stage.equalize" => self.layout.equalize(),
            "stage.pane.zoom" => self.layout.zoom(false),
            "stage.undo" | "stage.redo" => self.layout.history(name == "stage.redo"),
            "stage.pane.remove" => {
                let order = &self.order;
                let sessions = &self.sessions;
                self.layout.remove(|i| {
                    order.contains(i) && sessions.get(i).is_some_and(|s| !s.ended && !s.sleeping)
                })
            }
            "stage.focus.next" | "stage.focus.prev" => {
                let cells = self.layout.geometry();
                let n = cells.len();
                let i = cells
                    .iter()
                    .position(|(i, _)| *i == self.layout.view.focus)
                    .unwrap_or(0);
                self.layout
                    .focus(cells[(i + if name.ends_with("prev") { n - 1 } else { 1 }) % n].0)
            }
            "stage.focus.left" => self.layout.direction(-1, 0),
            "stage.focus.right" if self.layout.rail => self.layout.focus(self.layout.view.focus),
            "stage.focus.right" => self.layout.direction(1, 0),
            "stage.focus.up" => self.layout.direction(0, -1),
            "stage.focus.down" => self.layout.direction(0, 1),
            "agents.recent" => self.recent(1),
            "agents.stop" | "agents.sleep" => {
                if let Some(id) = target {
                    self.confirm(&id, name == "agents.sleep")
                }
            }
            "stage.pane.place" => {
                if let Some(id) = target {
                    let mut d = Dialog::new(tr("Place in pane…", "Поставить в панель…"));
                    for (i, (slot, _)) in self.layout.geometry().into_iter().take(9).enumerate() {
                        let label = self
                            .layout
                            .view
                            .slots
                            .get(&slot)
                            .map_or("—", |m| self.title(m));
                        d.add(
                            format!("{} · {label}", i + 1),
                            Item::Place(id.clone(), slot),
                        )
                    }
                    self.dialog = Some(d)
                }
            }
            "agents.shell.new" => {
                let id = target.unwrap_or_else(|| {
                    Id::Worktree(vibe_agents::sets::HostQualifiedId {
                        host: "local".into(),
                        id: String::new(),
                    })
                });
                let limit = self.settings.limit().count;
                if self.used >= limit {
                    self.status = format!(
                        "Нельзя запустить: занято {} из {limit} терминалов. Предел — 0 Настройки ▸ Агенты ▸ Лимиты",
                        self.used
                    );
                    if !self.ru {
                        self.status = format!(
                            "Cannot launch: {} of {limit} terminals in use. Limit: 0 Settings ▸ Agents ▸ Limits",
                            self.used
                        );
                    }
                    return;
                }
                let free = |l: &Layout| {
                    l.geometry()
                        .into_iter()
                        .find(|(i, _)| !l.view.slots.contains_key(i))
                };
                if free(&self.layout).is_none() && self.layout.view.preset == Focus {
                    self.layout.preset(Pair(None));
                }
                if let Some((slot, _)) = free(&self.layout) {
                    self.requests
                        .push_back(Request::Shell(self.target(&id), slot))
                } else {
                    self.status = tr("No free pane", "Нет свободной панели").into()
                }
            }
            "agents.interrupt" => {
                if let Some(id) = target
                    && let Some(s) = self.sessions.get(&id)
                {
                    let bytes = if s.interrupt.is_empty() {
                        vec![3]
                    } else {
                        s.interrupt.clone()
                    };
                    let n = self.requests.len();
                    self.write(&id, vec![bytes]);
                    if self.requests.len() > n {
                        self.status =
                            format!("{}: {}", tr("Interrupted", "Прервано"), self.title(&id));
                    }
                }
            }
            "pocket" | "agents.karman.open" => {
                let mut d = Dialog::new(tr("Pocket · Recent", "Карман · Недавние"));
                for (index, f) in self.pocket.search(None, None, "").enumerate() {
                    let source = f.provenance.terminal_title.as_deref().unwrap_or_default();
                    let preview: String = f
                        .text
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(48)
                        .collect();
                    d.add(format!("{source} · {preview}"), Item::Pocket(index));
                }
                if d.rows.is_empty() {
                    d.add(tr("Empty", "Пусто"), Item::Cancel);
                }
                self.dialog = Some(d);
            }
            "quick" | "agents.presets.open" => {
                let mut d = Dialog::new(tr("Presets", "Заготовки"));
                if let Some(id) = current.or(target)
                    && let Some(s) = self.sessions.get(&id)
                {
                    let target = self.target(&id);
                    for (&key, preset) in &self.slots {
                        if self.slot_allowed(preset, s) {
                            let source = if preset.origin == vibe_settings::agents::Origin::Project
                            {
                                tr("project", "проект")
                            } else {
                                tr("user", "личная")
                            };
                            d.add(
                                format!(
                                    "[{}] {} · {source}",
                                    if self.ru {
                                        key
                                    } else {
                                        "qwertyuiop[]asdfghjkl;\u{27}zxcvbnm,."
                                            .chars()
                                            .find(|c| {
                                                vibe_agents::transfer::presets::slot_key(*c)
                                                    == Some(key)
                                            })
                                            .unwrap_or(key)
                                    },
                                    preset.label
                                ),
                                Item::Slot(key),
                            );
                        }
                    }
                    for q in &self.commands {
                        if q.bytes(s).is_some() {
                            d.add(q.label.clone(), Item::Run(target.clone(), q.clone()))
                        }
                    }
                }
                if d.rows.is_empty() {
                    d.add(tr("Empty", "Пусто"), Item::Cancel);
                }
                self.dialog = Some(d)
            }
            "message" | "agents.composer.open" => {
                if let Some(id) = current.or(target)
                    && self.sessions.contains_key(&id)
                {
                    let recipient = self.target(&id);
                    self.compose(None);
                    if let Some(m) = &mut self.message
                        && m.recipient.is_none()
                    {
                        m.recipient = Some(recipient);
                    }
                }
            }
            _ => {
                let Some(id) = current else { return };
                let Some(s) = self.sessions.get(&id) else {
                    return;
                };
                let target = self.target(&id);
                match name {
                    "restart" if s.hosted && s.local => {
                        let mut d = Dialog::new(&format!(
                            "{} · {}",
                            tr(
                                "Stop and restart terminal",
                                "Остановить и перезапустить терминал"
                            ),
                            self.title(&id)
                        ));
                        d.add(tr("Cancel", "Отмена"), Item::Cancel);
                        d.add(tr("Restart", "Перезапустить"), Item::Restart(target, false));
                        self.dialog = Some(d);
                    }
                    "send-exit" => self.write(&id, vec![vec![29]]),
                    "pane.menu" => {
                        let mut d = Dialog::pane(s, self.ru);
                        if s.title.is_empty() {
                            d.title.push_str(self.title(&id));
                        }
                        self.dialog = Some(d);
                    }
                    "agent" => self.copy_text(id.key().id.clone()),
                    "session" => self.copy_text(s.session_id.clone()),
                    "slot" => self.copy_text(self.layout.view.focus.to_string()),
                    "paste" => {
                        if self.agent {
                            self.read_clipboard(false)
                        } else {
                            self.paste_hint()
                        }
                    }
                    "rename" => {
                        let mut d = Dialog::new(tr("Rename", "Переименовать"));
                        d.rename = Some(s.title.clone());
                        d.add("", Item::Rename(target));
                        self.dialog = Some(d)
                    }
                    _ => {
                        let Some(term) = s.terminal.clone() else {
                            return;
                        };
                        let Ok(mut t) = term.lock() else { return };
                        match name {
                            "pane.clear" => t.replay(b"\x1b[2J\x1b[H"),
                            "reset" => {
                                let g = t.grid();
                                *t = Terminal::new(g.cols, g.rows.len(), self.settings.scrollback)
                            }
                            "context" | "fork" => {
                                let text = t.grid().clean_copy();
                                if text.trim().is_empty() {
                                    self.status = tr("No context", "Нет контекста").into()
                                } else if name == "fork" {
                                    if let Some(cli) = s.provider {
                                        let slug = id
                                            .key()
                                            .id
                                            .chars()
                                            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                                            .take(60)
                                            .collect::<String>();
                                        self.fork = Some((cli, format!("{slug}-fork"), text))
                                    }
                                } else {
                                    self.copy_text(text)
                                }
                            }
                            "pane.copy.clean" | "pane.copy.screen" => {
                                if let Some(sel) =
                                    self.sessions.get_mut(&id).unwrap().display.selection.take()
                                {
                                    if let Some(text) = sel.text(
                                        &t.grid().viewport(self.sessions[&id].display.scroll),
                                        name == "pane.copy.screen",
                                        self.settings.trim,
                                    ) {
                                        self.copy_text(text)
                                    } else {
                                        self.status = super::sentence("text-too-large", self.ru)
                                    }
                                }
                            }
                            _ => (),
                        }
                    }
                }
            }
        }
    }
}
