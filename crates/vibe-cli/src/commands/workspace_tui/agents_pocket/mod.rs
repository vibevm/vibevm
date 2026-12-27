#![deny(unsafe_code)]
use super::{UiLang, agents_stage::Stage};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use vibe_agents::transfer::{Fragment, SourceKind};
use vibe_settings::agents::{Kind, Origin, Preset, PresetScope};
mod render;
pub(super) use render::draw;
#[cfg(test)]
mod vis1c_pocket_frames;

#[derive(Default)]
pub(super) struct PocketView {
    cursor: usize,
    chip: usize,
    query: String,
    searching: bool,
    preview: bool,
    pinning: bool,
    prefix: bool,
    agent: Option<String>,
    expanded: bool,
}
#[derive(PartialEq, Eq)]
pub(super) enum Action {
    Ignored,
    Changed,
    Desk,
}
struct Entry {
    slot: Option<char>,
    id: Option<String>,
    title: String,
    fragment: Fragment,
    shell: bool,
}
impl PocketView {
    pub fn editing(&self) -> bool {
        self.searching || self.pinning || self.prefix
    }
    fn kind(&self) -> Option<SourceKind> {
        [
            None,
            Some(SourceKind::Code),
            Some(SourceKind::Output),
            Some(SourceKind::Reply),
            Some(SourceKind::Path),
            Some(SourceKind::Link),
            Some(SourceKind::Commit),
        ][self.chip]
    }
    fn entries(&self, st: &Stage) -> Vec<Entry> {
        let mut out = Vec::new();
        for (&key, p) in &st.slots {
            let f = st
                .pocket
                .search(None, None, "")
                .find(|f| f.text == p.text)
                .cloned()
                .unwrap_or_else(|| Fragment {
                    text: p.text.clone(),
                    provenance: vibe_agents::transfer::Provenance {
                        source_kind: if p.kind == Kind::ShellCommand {
                            SourceKind::Output
                        } else if p.text.starts_with("https://") || p.text.starts_with("http://") {
                            SourceKind::Link
                        } else if p
                            .label
                            .split(':')
                            .next()
                            .is_some_and(|s| s.ends_with(".rs"))
                        {
                            SourceKind::Code
                        } else {
                            SourceKind::Reply
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                });
            if self
                .agent
                .as_ref()
                .is_some_and(|id| Some(id) != f.provenance.agent_id.as_ref())
                || self.kind().is_some_and(|k| k != f.provenance.source_kind)
                || !format!("{} {}", p.label, p.text)
                    .to_lowercase()
                    .contains(&self.query.to_lowercase())
            {
                continue;
            }
            out.push(Entry {
                slot: Some(key),
                id: None,
                title: p.label.clone(),
                fragment: f,
                shell: p.kind == Kind::ShellCommand,
            });
        }
        for f in st
            .pocket
            .search(self.kind(), self.agent.as_deref(), &self.query)
            .take(st.settings.ring)
        {
            let id = st
                .pocket
                .entries()
                .iter()
                .find(|e| std::ptr::eq(&e.fragment, f))
                .map(|e| e.id.clone());
            out.push(Entry {
                slot: None,
                id,
                title: title(f),
                fragment: f.clone(),
                shell: st
                    .slots
                    .values()
                    .any(|p| p.kind == Kind::ShellCommand && p.text == f.text),
            });
        }
        out
    }
    pub fn key(&mut self, k: KeyEvent, st: &mut Stage, l: UiLang) -> Action {
        if k.kind == KeyEventKind::Release {
            return Action::Changed;
        }
        st.ru = l == UiLang::Ru;
        if !self.pinning {
            st.status.clear();
        }
        if self.searching {
            match k.code {
                K::Esc | K::Enter => self.searching = false,
                K::Backspace => {
                    self.query.pop();
                    self.cursor = 0;
                }
                K::Char(c) if (k.modifiers - M::SHIFT).is_empty() && self.query.len() < 1024 => {
                    self.query.push(c);
                    self.cursor = 0;
                }
                _ => (),
            }
            return Action::Changed;
        }
        let entries = self.entries(st);
        self.cursor = self.cursor.min(entries.len().saturating_sub(1));
        let selected = entries.get(self.cursor);
        if self.pinning {
            self.pinning = false;
            if let K::Char(c) = k.code
                && let Some(slot) = slot_key(c, st, l)
                && let Some(e) = selected
            {
                if st.slots.contains_key(&slot) {
                    st.status = l
                        .tr(
                            "Slot occupied; choose an empty slot",
                            "Ячейка занята; выберите свободную",
                        )
                        .into();
                } else {
                    let preset = Preset {
                        slot,
                        id: format!("pocket-{slot}"),
                        label: e.title.chars().take(80).collect(),
                        text: e.fragment.text.clone(),
                        kind: Kind::AgentPrompt,
                        scope: PresetScope::Global,
                        enter: Some(false),
                        origin: Origin::User,
                    };
                    if let Some(id) = &e.id {
                        st.requests
                            .push_back(super::agents_stage::Request::Pin(id.clone(), preset));
                    }
                }
            }
            return Action::Changed;
        }
        if std::mem::take(&mut self.prefix) {
            let K::Char(c) = k.code else {
                return Action::Changed;
            };
            if let Some(slot) = slot_key(c, st, l).filter(|c| st.slots.contains_key(c)) {
                st.perform(super::agents_stage::menu::Item::Slot(slot));
                return Action::Desk;
            }
            return Action::Changed;
        }
        if k.modifiers == M::CONTROL && k.code == K::Enter
            || k.modifiers.is_empty() && k.code == K::F(5)
        {
            if let Some(e) = selected {
                let mut d = super::agents_stage::menu::Dialog::new(
                    l.tr("Send to agent…", "Отправить агенту…"),
                );
                for id in &st.order {
                    if st.live(id) && !st.sessions[id].shell {
                        d.add(
                            st.title(id),
                            super::agents_stage::menu::Item::Recipient(
                                st.target(id),
                                e.title.clone(),
                                e.fragment.text.clone(),
                            ),
                        );
                    }
                }
                if d.rows.is_empty() {
                    st.status = l.tr("No available agents", "Нет доступных агентов").into();
                    return Action::Changed;
                }
                st.dialog = Some(d);
                return Action::Desk;
            }
            return Action::Changed;
        }
        if !(k.modifiers - M::SHIFT).is_empty() {
            return Action::Ignored;
        }
        match k.code {
            K::Up | K::Left => {
                self.cursor = self.cursor.saturating_sub(
                    if k.code == K::Up && selected.is_some_and(|e| e.slot.is_some()) {
                        3
                    } else {
                        1
                    },
                )
            }
            K::Down | K::Right => {
                self.cursor = (self.cursor
                    + if k.code == K::Down && selected.is_some_and(|e| e.slot.is_some()) {
                        3
                    } else {
                        1
                    })
                .min(entries.len().saturating_sub(1))
            }
            K::Tab => {
                self.chip = (self.chip + 1) % 7;
                self.cursor = 0;
            }
            K::Char('/') | K::F(7) => self.searching = true,
            K::Esc => {
                self.preview = false;
                self.query.clear();
                self.cursor = 0;
            }
            K::Enter => self.preview = !self.preview,
            K::F(9) => self.expanded = !self.expanded,
            K::Char('Q' | 'q' | 'Ц' | 'ц') => {
                if let Some(e) = selected {
                    quote(st, e);
                    return Action::Desk;
                }
            }
            K::Char('\"') => {
                self.prefix = true;
                st.status = l.tr("Slot letter", "Буква ячейки").into();
            }
            K::Char('@') => {
                let agents = st
                    .pocket
                    .entries()
                    .iter()
                    .filter_map(|e| e.fragment.provenance.agent_id.clone())
                    .collect::<std::collections::BTreeSet<_>>();
                self.agent = agents
                    .into_iter()
                    .find(|id| self.agent.as_ref().is_none_or(|a| id > a));
                self.cursor = 0;
            }
            K::F(4) => {
                if let Some(e) = selected {
                    if let Some(slot) = e.slot {
                        st.edit_preset(Some(slot));
                    } else {
                        st.compose(None);
                        if let Some(m) = &mut st.message {
                            m.draft = e.fragment.text.clone();
                        }
                    }
                    return Action::Desk;
                }
            }
            K::Char('C' | 'c' | 'С' | 'с') => {
                if let Some(e) = selected {
                    st.copy_text(e.fragment.text.clone());
                    #[cfg(not(test))]
                    if let Some(text) = st.clipboard.take() {
                        st.status = match super::clipboard::write_with_lang(&text, l) {
                            Ok(route) => route.label(l),
                            Err(()) => l
                                .tr("Clipboard unavailable", "Буфер обмена недоступен")
                                .into(),
                        };
                    }
                }
            }
            K::Delete | K::Backspace => {
                if let Some(slot) = selected.and_then(|e| e.slot) {
                    st.slots.remove(&slot);
                    st.requests
                        .push_back(super::agents_stage::Request::SaveSettings);
                    self.cursor = self.cursor.min(entries.len().saturating_sub(2));
                } else if let Some(id) = selected.and_then(|e| e.id.as_deref()) {
                    #[cfg(test)]
                    let removed = true;
                    #[cfg(not(test))]
                    let removed = super::agents_host::Host::karman_delete(id).unwrap_or(false);
                    if removed {
                        let _ = st.pocket.remove_by_id(id);
                    } else {
                        st.status = l
                            .tr("Could not remove fragment", "Не удалось удалить фрагмент")
                            .into();
                    }
                    self.cursor = self.cursor.min(entries.len().saturating_sub(2));
                }
            }
            K::Char('P' | 'p' | 'П' | 'п') => {
                if selected.is_some_and(|e| e.slot.is_none()) {
                    self.pinning = true;
                    st.status = l
                        .tr(
                            "Pin: choose an empty letter slot; Esc cancels",
                            "Закрепить: буква свободной ячейки; Esc — отмена",
                        )
                        .into();
                }
            }
            K::Char('O' | 'o' | 'О' | 'о') => {
                if let Some(e) = selected {
                    let p = &e.fragment.provenance;
                    let source = p.path.as_deref().or(p.url.as_deref());
                    if let Some(raw) = p.url.as_deref().or_else(|| {
                        (p.source_kind == SourceKind::Link).then_some(e.fragment.text.as_str())
                    }) {
                        let cwd = std::path::Path::new(".");
                        if let Some(target @ super::agents_stage::links::Target::Browser(_)) =
                            super::agents_stage::links::resolve(raw, cwd, cwd, st.layout.view.focus)
                        {
                            st.requests
                                .push_back(super::agents_stage::Request::Navigate(target));
                            return Action::Desk;
                        }
                    }
                    let session = st.sessions.iter().find(|(id, _)| {
                        p.agent_id.as_deref() == Some(id.key().id.as_str())
                            && p.host.as_deref().is_none_or(|h| h == id.key().host.0)
                    });
                    if let (Some(raw), Some((_, s))) = (source, session) {
                        let raw = if p.path.is_some() {
                            format!("{raw}:{}", p.line_range.map_or(1, |r| r.0))
                        } else {
                            raw.into()
                        };
                        if let Some(target) = super::agents_stage::links::resolve(
                            &raw,
                            &s.cwd,
                            &s.root,
                            st.layout.view.focus,
                        ) {
                            st.requests
                                .push_back(super::agents_stage::Request::Navigate(target));
                            return Action::Desk;
                        }
                    } else {
                        st.status = l.tr("Source unavailable", "Источник недоступен").into();
                    }
                }
            }
            K::Char(c) => {
                if let Some(slot) = slot_key(c, st, l)
                    && let Some(i) = entries.iter().position(|e| e.slot == Some(slot))
                {
                    self.cursor = i;
                }
            }
            _ => return Action::Ignored,
        }
        Action::Changed
    }
}
fn quote(st: &mut Stage, e: &Entry) {
    st.compose(Some((e.title.clone(), e.fragment.text.clone())));
}
fn clipboard_label(l: UiLang) -> &'static str {
    use super::clipboard::ClipboardMode;
    #[cfg(test)]
    let mode = ClipboardMode::Osc52;
    #[cfg(not(test))]
    let mode = ClipboardMode::current();
    match mode {
        ClipboardMode::Local => l.tr("clipboard: system", "буфер: система"),
        ClipboardMode::Osc52 => l.tr(
            "clipboard: terminal (OSC 52)",
            "буфер: через терминал (OSC 52)",
        ),
        ClipboardMode::Unavailable => l.tr("clipboard: file fallback", "буфер: резервный файл"),
    }
}
fn slot_key(c: char, st: &Stage, l: UiLang) -> Option<char> {
    if st.slots.contains_key(&c) {
        return Some(c);
    }
    if l == UiLang::En && c.is_ascii_lowercase() {
        return "абвгдежзийклмнопрстуфхцчшщъыьэюя"
            .chars()
            .nth(c as usize - 'a' as usize);
    }
    vibe_agents::transfer::presets::slot_key(c)
}
fn slot_label(c: char, l: UiLang) -> char {
    if l == UiLang::En {
        "абвгдежзийклмнопрстуфхцчшщъыьэюя"
            .chars()
            .position(|v| v == c)
            .filter(|n| *n < 26)
            .map_or(c, |n| char::from(b'a' + n as u8))
    } else {
        c
    }
}
fn title(f: &Fragment) -> String {
    if let Some(p) = &f.provenance.path {
        return match f.provenance.line_range {
            Some((a, b)) if a != b => format!("{p}:{a}–{b}"),
            Some((a, _)) => format!("{p}:{a}"),
            None => p.clone(),
        };
    }
    f.text.lines().next().unwrap_or("").into()
}

use crate::commands::tree::tui::theme::Role;
fn kind(k: SourceKind, l: UiLang) -> &'static str {
    match k {
        SourceKind::Code => l.tr("code", "код"),
        SourceKind::Output => l.tr("output", "вывод"),
        SourceKind::Reply => l.tr("reply", "ответ"),
        SourceKind::Path => l.tr("path", "путь"),
        SourceKind::Link => l.tr("link", "ссылка"),
        SourceKind::Commit => l.tr("commit", "коммит"),
    }
}
fn icon(e: &Entry, ascii: bool) -> (&'static str, Role) {
    if e.shell {
        return ("$", Role::Success);
    }
    match e.fragment.provenance.source_kind {
        SourceKind::Code => ("{}", Role::Gold),
        SourceKind::Output => (if ascii { "x" } else { "✕" }, Role::Love),
        SourceKind::Reply => (if ascii { "\"" } else { "❝" }, Role::Iris),
        SourceKind::Commit => (if ascii { "@" } else { "⎇" }, Role::Foam),
        SourceKind::Link => (if ascii { ">" } else { "↗" }, Role::Foam),
        SourceKind::Path => (if ascii { "#" } else { "▤" }, Role::Subtext),
    }
}
fn clock(ms: u64) -> String {
    if ms == 0 {
        return String::new();
    }
    format!("{:02}:{:02}", (ms / 3_600_000) % 24, (ms / 60_000) % 60)
}

use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::editor_chrome::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
fn ribbon(a: Rect, rh: u16, view: &PocketView, t: &Theme, l: UiLang, b: &mut Buffer) {
    if rh > 0 {
        draw_agents_ribbon(
            Rect::new(a.x, a.y, a.width, rh),
            &AgentsRibbonSpec {
                tabs: vec![
                    AgentsRibbonTab {
                        key: if l == UiLang::Ru { 'К' } else { 'P' },
                        label: l.tr("Pocket", "Карман").into(),
                    },
                    AgentsRibbonTab {
                        key: if l == UiLang::Ru { 'Т' } else { 'T' },
                        label: l.tr("Text", "Текст").into(),
                    },
                ],
                active_tab: 0,
                expanded: view.expanded,
                right_context: l.tr("F9 — expand ribbon", "F9 — развернуть ленту").into(),
                groups: vec![AgentsRibbonGroup {
                    label: l.tr("Fragment", "Фрагмент").into(),
                    row1: vec![
                        l.tr(
                            "Q Quote  C Copy  O Source",
                            "Ц Цитировать  С Копировать  О Источник",
                        )
                        .into(),
                    ],
                    row2: vec![
                        l.tr(
                            "P Pin  Del Remove  / Search",
                            "П Закрепить  Del Убрать  / Найти",
                        )
                        .into(),
                    ],
                    width: 65,
                }],
                all_commands_label: l.tr("All commands", "Все команды").into(),
            },
            t,
            b,
        );
    }
}

#[test]
fn russian_copy_key() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let a = Rect::new(0, 0, 120, 6);
    let mut b = Buffer::empty(a);
    ribbon(
        a,
        6,
        &PocketView {
            expanded: true,
            ..Default::default()
        },
        &t,
        UiLang::Ru,
        &mut b,
    );
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    assert!(text.contains("С Копировать"), "{text}");
}
