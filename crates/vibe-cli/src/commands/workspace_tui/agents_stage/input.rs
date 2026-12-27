#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::keymap_bridge::event_to_key;
use ratatui_crossterm::crossterm::event::{MouseButton as B, MouseEvent, MouseEventKind as Mouse};
impl Stage {
    pub fn key(&mut self, k: KeyEvent, km: &vibe_actions::Keymap, selected: Option<Id>) -> bool {
        if self.browser_key(k) {
            return true;
        }
        if self.unc {
            self.link_key(k);
            return true;
        }
        if self.message.is_some() {
            self.compose_key(k);
            return true;
        }
        if k.kind == KeyEventKind::Press && !(self.prefix && matches!(k.code, K::Modifier(_))) {
            self.status.clear();
        }
        if k.kind == KeyEventKind::Release
            && matches!(
                k.code,
                K::Modifier(
                    ratatui_crossterm::crossterm::event::ModifierKeyCode::LeftControl
                        | ratatui_crossterm::crossterm::event::ModifierKeyCode::RightControl
                )
            )
            && self
                .dialog
                .as_ref()
                .is_some_and(|d| matches!(d.rows.first(), Some((_, Item::Pick(_)))))
        {
            self.modal(KeyEvent::new(K::Enter, M::NONE), false);
            return true;
        }
        if k.kind == KeyEventKind::Release && (!self.agent || self.dialog.is_some()) {
            return self.captures();
        }
        if let Some(r) = &mut self.recovery {
            match r.key(k.code) {
                recovery::Decision::Stay => (),
                recovery::Decision::Copy(s) => self.copy_text(s),
                a => self.requests.push_back(Request::Recovery(a)),
            }
            return true;
        }
        if let Some(page) = &mut self.page {
            if !page.key(k.code, &mut self.settings) {
                self.page = None;
                self.requests.push_back(Request::SaveSettings)
            }
            return true;
        }
        let id = self.layout.current().cloned();
        if self.dialog.is_none()
            && k.code == K::F(12)
            && k.modifiers.is_empty()
            && (self.agent || !self.layout.rail)
        {
            if k.kind == KeyEventKind::Press {
                if !self.agent {
                    self.enter();
                    self.pass_all = self.agent;
                } else {
                    self.pass_all = !self.pass_all;
                }
            }
            return true;
        }
        if !self.agent
            && !self.layout.rail
            && self.dialog.is_none()
            && let Some(id) = &id
            && let Some((serial, _, _)) = &self.sessions[id].consent
            && k.modifiers.is_empty()
        {
            match k.code {
                K::Enter | K::Esc => {
                    if k.kind == KeyEventKind::Press {
                        self.consent_choice = Some((
                            self.target(id),
                            *serial,
                            if k.code == K::Enter { "yes" } else { "no" },
                        ));
                    }
                    return true;
                }
                K::Right => {
                    let mut d = Dialog::new(if self.ru {
                        "Буфер обмена"
                    } else {
                        "Clipboard"
                    });
                    d.add(if self.ru { "Отмена" } else { "Cancel" }, Item::Cancel);
                    d.add(
                        if self.ru {
                            "Всегда для этого агента"
                        } else {
                            "Always for this provider"
                        },
                        Item::Consent(self.target(id), *serial, "always"),
                    );
                    d.add(
                        if self.ru {
                            "Всегда запрещать"
                        } else {
                            "Always deny"
                        },
                        Item::Consent(self.target(id), *serial, "never"),
                    );
                    self.dialog = Some(d);
                    return true;
                }
                _ => (),
            }
        }
        if !self.agent && self.dialog.is_none() && self.mapped_find_key(k, km) {
            return true;
        }
        if !self.agent && self.dialog.is_none() && (self.hint_key(k) || self.link_key(k)) {
            return true;
        }
        if !self.agent && self.dialog.is_none() && !self.layout.rail {
            if self.prefix {
                if matches!(k.code, K::Modifier(_)) {
                    return true;
                }
                self.prefix = false;
                if let K::Char(c) = k.code
                    && (k.modifiers - M::SHIFT).is_empty()
                    && let Some(slot) = vibe_agents::transfer::presets::slot_key(c)
                {
                    self.run_slot(slot);
                }
                return true;
            }
            if (matches!(k.code, K::Char('"' | 'Э')) && (k.modifiers - M::SHIFT).is_empty())
                || (matches!(k.code, K::Char('\u{27}' | 'э')) && k.modifiers == M::SHIFT)
            {
                self.prefix = true;
                self.status = if self.ru {
                    "Заготовки · буква · Esc отмена"
                } else {
                    "Presets · letter · Esc cancel"
                }
                .into();
                return true;
            }
        }
        let selected_text = id
            .as_ref()
            .and_then(|i| self.sessions.get(i))
            .is_some_and(|s| s.display.selection.is_some());
        if !self.agent && self.dialog.is_none() && selected_text && self.selection_key(k) {
            return true;
        }
        let mut press = k;
        press.kind = KeyEventKind::Press;
        if !self.agent
            && selected_text
            && matches!(press.code, K::Char('C' | 'c'))
            && (press.modifiers == M::SHIFT
                || press.code == K::Char('C') && press.modifiers == M::NONE)
        {
            press.code = K::Char('C');
            press.modifiers = M::SHIFT
        }
        // Legacy Unix terminals encode Ctrl+] as 0x1d, decoded as Ctrl+5.
        // Normalize only for lookup: a rebound exit forwards the original key.
        #[cfg(unix)]
        if self.agent
            && press.code == K::Char('5')
            && press.modifiers == M::CONTROL
            && !km.bindings().iter().any(|b| {
                b.addr.name() == "agents.mode.exit"
                    && b.chord.as_slice() == event_to_key(&Event::Key(press)).as_slice()
            })
        {
            press.code = K::Char(']');
        }
        let action = event_to_key(&Event::Key(press)).and_then(|key| {
            km.scoped_stroke(key, "vibe.agents", |name| match name {
                "agents.mode.exit" => self.agent,
                "stage.pane.remove" => !self.layout.view.slots.is_empty(),
                "pane.copy.clean" | "pane.copy.screen" => selected_text,
                _ => true,
            })
        });
        let name = action.as_ref().map(|a| a.name());
        if self.dialog.is_some() {
            self.modal(k, name == Some("agents.recent"));
            return true;
        }
        if self.agent {
            if !self.pass_all && name == Some("agents.mode.exit") {
                self.agent = false;
                return true;
            }
            if !self.pass_all
                && selected_text
                && k.modifiers.contains(M::CONTROL)
                && matches!(k.code, K::Char('c' | 'C'))
            {
                self.action("pane.copy.clean", None);
                return true;
            }
            if let Some(id) = id
                && let Some(t) = self.sessions.get(&id).and_then(|s| s.terminal.clone())
                && let Ok(t) = t.lock()
            {
                let input =
                    if self.pass_all && press.modifiers == M::CONTROL && press.code == K::Char(']')
                    {
                        if k.kind == KeyEventKind::Release {
                            String::new()
                        } else {
                            "\u{1d}".into()
                        }
                    } else {
                        pane::encode(&t, k)
                    };
                self.write(&id, vec![input.into_bytes()])
            }
            return true;
        }
        if k.code == K::F(10) && k.modifiers == M::NONE {
            let mut d = Dialog::new(if self.ru { "Выход" } else { "Exit" });
            d.add(if self.ru { "Выйти" } else { "Quit" }, Item::Quit(vec![]));
            d.add(
                if self.ru {
                    "Выйти и остановить агентов…"
                } else {
                    "Quit and stop agents…"
                },
                Item::Action("quit.stop"),
            );
            self.dialog = Some(d);
            return true;
        }
        if let Some(name) = name {
            if name == "pane.menu" && self.layout.rail {
                let Some(id) = selected else {
                    return false;
                };
                let mut d = Dialog::new(if self.ru { "Состав" } else { "Roster" });

                for (name, en, ru) in [
                    ("stage.pane.place", "Place in pane…", "Поставить в панель…"),
                    ("agents.stop", "Stop…", "Остановить…"),
                ] {
                    d.add(
                        if self.ru { ru } else { en },
                        Item::Rail(name, self.target(&id)),
                    )
                }
                self.dialog = Some(d)
            } else {
                self.action(name, selected);
            }

            return true;
        }
        match (k.code, k.modifiers) {
            (K::Enter, M::NONE | M::ALT) if self.layout.rail => {
                let Some(i) = selected else { return false };
                self.place(i, self.layout.view.focus, k.modifiers == M::ALT)
            }
            (K::Enter, M::NONE) => self.enter(),
            (K::Esc, M::NONE) if self.layout.zoomed() => self.layout.zoom(true),
            (K::Left | K::Right | K::Up | K::Down, M::NONE) if !self.layout.rail => self.action(
                match k.code {
                    K::Left => "stage.focus.left",
                    K::Right => "stage.focus.right",
                    K::Up => "stage.focus.up",
                    _ => "stage.focus.down",
                },
                None,
            ),
            _ => return false,
        }
        true
    }
    pub fn mouse(&mut self, m: MouseEvent) -> bool {
        if self.message.is_some()
            || self.dialog.is_some()
            || self.page.is_some()
            || self.recovery.is_some()
        {
            return true;
        }
        if matches!(m.kind, Mouse::Down(_)) {
            self.status.clear();
        }
        let locked = self.agent && self.pass_all;
        let (x, y) = (m.column, m.row);
        match m.kind {
            Mouse::Down(B::Left)
                if !locked
                    && !self.agent
                    && self
                        .presets_hit_rect()
                        .is_some_and(|r| r.contains((x, y).into())) =>
            {
                self.action("agents.presets.open", None);
                return true;
            }
            Mouse::Down(B::Left) if !locked && self.layout.toggle.contains((x, y).into()) => {
                if self.agent {
                    self.agent = false;
                } else {
                    self.enter();
                }
                return true;
            }
            Mouse::Down(B::Left) if !self.agent && self.layout.grab(x, y) => return true,
            Mouse::Drag(B::Left) if self.layout.drag(x, y) => return true,
            Mouse::Up(B::Left) if self.layout.release() => return true,
            _ => (),
        }
        let Some((slot, r)) = self
            .layout
            .geometry()
            .into_iter()
            .find(|(_, r)| r.contains((m.column, m.row).into()))
        else {
            return false;
        };
        let Some(id) = self.layout.view.slots.get(&slot).cloned() else {
            if m.kind == Mouse::Down(B::Left) && !self.agent {
                self.layout.focus(slot)
            }
            return true;
        };
        let Some(s) = self.sessions.get(&id) else {
            return true;
        };
        let ctrl = !locked && m.modifiers.contains(M::CONTROL);
        let x = m.column - r.x;
        let y = m.row - r.y;
        if self.agent && self.layout.current() != Some(&id) {
            return true;
        }
        if m.kind == Mouse::Down(B::Right) && ctrl {
            self.layout.focus(slot);
            self.action("pane.menu", None);
            return true;
        }
        if !locked && y == 1 && s.display.cropped && m.kind == Mouse::Down(B::Left) {
            self.take_size(&id);
            return true;
        }
        let Some(term) = s.terminal.clone() else {
            return true;
        };
        let Ok(t) = term.lock() else { return true };
        let scroll = s.display.scroll.min(t.grid().history.len());
        let y = y.saturating_sub(
            1 + u16::from(s.display.cropped || !matches!(s.display.notice, pane::Notice::None)),
        );
        if m.kind == Mouse::Down(B::Left)
            && !locked
            && let Some((left, top, _, _)) = s.display.images.iter().find(|(left, top, _, _)| {
                *top + scroll as i32 == i32::from(y) && x >= *left && x < left.saturating_add(32)
            })
        {
            self.requests
                .push_back(Request::OpenImage(self.target(&id), *left, *top));
            return true;
        }
        if (m.kind == Mouse::Down(B::Left) && (ctrl || !self.agent && m.modifiers.is_empty())
            || m.kind == Mouse::Down(B::Middle) && !self.agent)
            && let Some(raw) = links::at_in(
                &t.grid().viewport(scroll),
                x as usize,
                y as usize,
                &s.cwd,
                &s.root,
            )
        {
            if let Some(link) = links::resolve(&raw, &s.cwd, &s.root, slot) {
                if m.kind == Mouse::Down(B::Middle) && !matches!(link, links::Target::Browser(_)) {
                    return false;
                }
                let mode = super::link_menu::click_mode(
                    &s.root,
                    m.kind == Mouse::Down(B::Middle),
                    ctrl && m.kind == Mouse::Down(B::Left),
                    self.settings.click,
                );
                if mode == 2 {
                    return false;
                }
                drop(t);
                self.layout.focus(slot);
                let hit = hint_mode::Hit {
                    target: self.target(&id),
                    raw,
                    slot,
                    x: m.column,
                    y: m.row,
                    label: String::new(),
                    picked: false,
                };
                if mode == 1 {
                    self.adjacent = None;
                    self.open_modified(hit, false, ctrl);
                } else {
                    self.link = Some(hit);
                    self.menu_link();
                }
                return true;
            } else if links::is_mail(&raw) {
                self.status = if self.ru {
                    "Ссылка mailto не открыта: недопустимый адрес"
                } else {
                    "Cannot open mail link: invalid address"
                }
                .into();
                return true;
            }
        }
        if t.modes().mouse != 0 && self.agent && self.layout.current() == Some(&id) {
            let button = match m.kind {
                Mouse::Down(b) | Mouse::Up(b) | Mouse::Drag(b) => {
                    (match b {
                        B::Left => 0,
                        B::Middle => 1,
                        B::Right => 2,
                    }) + if matches!(m.kind, Mouse::Drag(_)) {
                        32
                    } else {
                        0
                    }
                }
                Mouse::Moved if t.modes().mouse == 1003 => 35,
                Mouse::ScrollUp => 64,
                Mouse::ScrollDown => 65,
                _ => return true,
            };
            let button = button
                + 4 * u8::from(m.modifiers.contains(M::SHIFT))
                + 8 * u8::from(m.modifiers.contains(M::ALT))
                + 16 * u8::from(m.modifiers.contains(M::CONTROL));
            if let Some(bytes) = t.mouse(button, x, y, matches!(m.kind, Mouse::Up(_))) {
                let count = if matches!(m.kind, Mouse::ScrollUp | Mouse::ScrollDown) {
                    self.settings.terminal.scroll_speed_tui
                } else {
                    1
                };
                self.write(&id, vec![bytes.into_bytes(); count])
            }
            return true;
        }
        if locked {
            return true;
        }
        match m.kind {
            Mouse::Moved if self.settings.follow && !self.agent => self.layout.focus(slot),
            Mouse::Down(B::Right) if !self.settings.right => {
                self.layout.focus(slot);
                self.action("pane.menu", None)
            }
            Mouse::Down(B::Middle) if !self.settings.middle => return false,
            Mouse::Down(B::Middle | B::Right) => {
                if !self.agent || self.layout.current() != Some(&id) {
                    self.paste_hint()
                } else if m.kind == Mouse::Down(B::Middle) {
                    if cfg!(target_os = "linux") && s.local && self.settings.middle {
                        drop(t);
                        self.read_clipboard(true)
                    } else if !cfg!(target_os = "linux") || !s.local {
                        drop(t);
                        self.paste(&self.last_selection.clone(), false)
                    }
                } else {
                    drop(t);
                    self.read_clipboard(false)
                }
            }
            Mouse::Down(B::Left) => {
                if !self.agent && !m.modifiers.contains(M::SHIFT) {
                    self.layout.focus(slot)
                }
                let pos = (y as usize, x as usize);
                let d = &mut self.sessions.get_mut(&id).unwrap().display;
                d.click(&t.grid().viewport(scroll), pos, &self.settings.separators);
            }
            Mouse::Drag(B::Left) | Mouse::Up(B::Left) => {
                let d = &mut self.sessions.get_mut(&id).unwrap().display;
                if matches!(m.kind, Mouse::Drag(_)) {
                    d.word_selected = false;
                    d.last_click = None;
                }
                if let Some(sel) = &mut d.selection {
                    if !d.word_selected {
                        sel.1 = (y as usize, x as usize);
                    }
                    if m.kind == Mouse::Up(B::Left)
                        && let Some(text) = sel.text(&t.grid().viewport(scroll), false, false)
                    {
                        if text.chars().count() <= 65536 {
                            self.last_selection = text.clone()
                        }
                        if self.settings.copy_on_select {
                            self.copy_text(text)
                        }
                    }
                }
            }
            Mouse::ScrollUp | Mouse::ScrollDown => {
                let d = &mut self.sessions.get_mut(&id).unwrap().display;
                let speed = if m.modifiers.contains(M::SHIFT) {
                    let sign = if m.kind == Mouse::ScrollUp { 1.0 } else { -1.0 };
                    let rows = sign * self.settings.terminal.scroll_speed_fast + d.fast_remainder;
                    d.fast_remainder = rows.fract();
                    rows.abs() as usize
                } else if t.alternate() {
                    self.settings.terminal.scroll_speed_tui
                } else {
                    let sign = if m.kind == Mouse::ScrollUp { 1.0 } else { -1.0 };
                    let rows = sign * self.settings.speed + d.normal_remainder;
                    d.normal_remainder = rows.fract();
                    rows.abs() as usize
                };
                d.scroll = if m.kind == Mouse::ScrollUp {
                    d.scroll.saturating_add(speed).min(t.grid().history.len())
                } else {
                    d.scroll.saturating_sub(speed)
                }
            }
            _ => (),
        }
        true
    }
    pub fn presets_hit_rect(&self) -> Option<Rect> {
        if self.agent || (!self.activated && self.layout.view.slots.is_empty()) {
            return None;
        }
        if let Some(r) = self.presets_rect {
            return (!r.is_empty()).then_some(r);
        }
        let area = self.layout.area;
        if area.y == 0 || area.width == 0 {
            return None;
        }
        let tr = |en: &'static str, ru: &'static str| if self.ru { ru } else { en };
        let label = match self.layout.view.preset {
            Preset::Focus => tr("Focus", "Фокус"),
            Preset::Pair(axis) => {
                if axis.map_or(area.width >= 160, |a| a == layout::Axis::Across) {
                    tr("Pair · [side] / stack", "Пара · [рядом] / стопкой")
                } else {
                    tr("Pair · side / [stack]", "Пара · рядом / [стопкой]")
                }
            }
            Preset::Main(_) => tr("Main", "Главный"),
            Preset::Grid(_) => tr("Grid", "Сетка"),
            Preset::Custom => tr("Custom layout", "Своя раскладка"),
        };
        let prefix = if self.layout.zoomed() {
            format!(
                "{} · {label} · ",
                tr("Zoomed · Z — restore", "Развёрнуто · Z — вернуть")
            )
        } else {
            format!(
                "{label} · {} · Ctrl+E · Z · Shift+F10 · ",
                tr("Desk · V View", "Пульт · V Вид")
            )
        };
        let offset = prefix.chars().count() as u16;
        if offset >= area.width {
            return None;
        }
        let item_len = tr("Presets", "Заготовки").chars().count() as u16;
        let slack = if !self.ru && !self.layout.zoomed() {
            3
        } else {
            0
        };
        let w = (item_len + slack).min(area.width - offset);
        Some(Rect::new(area.x + offset, area.y - 1, w, 1))
    }
    pub fn paste_hint(&mut self) {
        self.status = if self.ru {
            "Чтобы вставить в агента, войдите в него: Enter"
        } else {
            "Press Enter to enter the agent before pasting"
        }
        .into()
    }
}
