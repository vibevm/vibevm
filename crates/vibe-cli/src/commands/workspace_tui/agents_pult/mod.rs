#![deny(unsafe_code)]
//! Workspace tab content. The shell owns status snapshots, persistence and handoff.
#![allow(dead_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#rail");
pub(super) mod bot_chat;
pub mod consent_modal;
pub mod conversation;
mod crew;
mod desk;
mod filter;
pub mod new_dialog;
pub(super) mod overlays;
mod panels;
mod popups;
mod rail;
mod sets_ui;
mod snapshot;
mod stage;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Role, Theme, Tier},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use std::collections::BTreeMap;
use vibe_agents::{sets::*, *};
#[derive(Clone, Default)]
pub struct CardInfo {
    pub name: String,
    pub repo: String,
    pub branch: String,
    pub status: String,
    pub pr: String,
    pub pr_state: String,
    pub changes: String,
    pub extra: String,
}
#[derive(Default)]
pub struct Pult {
    pub(super) bot: Option<bot_chat::Chat>,
    pub stage: super::agents_stage::Stage,
    pub(super) browser: super::agents_browser::Preview,
    pub sets: SetStore,
    pub crew: crew::Crew,
    pub conversations: BTreeMap<SetMember, conversation::ViewState>,
    pub view: View,
    desk_snapshot: snapshot::Snapshot,
    pub info: BTreeMap<SetMember, CardInfo>,
    pub query: String,
    pub now_ms: u64,
    search: bool,
    finished: bool,
    unknown_collapsed: bool,
    pub depth: u32,
    selection: Option<SetMember>,
    cursor: usize,
    pub new_dialog: Option<new_dialog::NewDialog>,
    pub consent: Option<consent_modal::ConsentModal>,
    pub review: Option<consent_modal::Review>,
    pub review_result: Option<Option<String>>,
    manager: Option<sets_ui::Manager>,
}
#[derive(Debug, PartialEq)]
pub enum PultAction {
    None,
    Unhandled,
    CopyCommand(String),
    Launch { args: Vec<String>, enter: bool },
    EnterForeground(AgentId),
    Checked(AgentId),
    SetsChanged,
    ViewChanged,
}
struct Paint<'a> {
    buf: &'a mut Buffer,
    theme: &'a Theme,
    lang: UiLang,
    ascii: bool,
}
impl Paint<'_> {
    fn tr<'a>(&self, en: &'a str, ru: &'a str) -> &'a str {
        self.lang.tr(en, ru)
    }
    fn glyph<'a>(&self, ascii: &'a str, rich: &'a str) -> &'a str {
        if self.ascii { ascii } else { rich }
    }
    fn style(&self, r: Role) -> Style {
        self.theme.text().patch(self.theme.role_fg(r))
    }
    fn line(&mut self, a: Rect, y: usize, text: impl AsRef<str>, style: Style) {
        if y >= a.height as usize || a.width == 0 {
            return;
        }
        let text = text.as_ref();
        let clean = super::agents_bridge::display_text(text, self.ascii, self.lang);
        use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
        let mut clean = clean;
        let width = a.width as usize;
        if clean.width() > width {
            let end = if self.ascii { "..." } else { "…" };
            let mut left = width.saturating_sub(end.chars().count());
            if let Some((i, _)) = clean.char_indices().find(|(_, c)| {
                let n = c.width().unwrap_or(0);
                if n > left {
                    true
                } else {
                    left -= n;
                    false
                }
            }) {
                clean.truncate(i);
            }
            clean.push_str(end);
        }
        self.buf
            .set_stringn(a.x, a.y + y as u16, clean, a.width as usize, style);
    }
    fn dim_backdrop(&mut self, a: Rect) {
        crate::commands::tree::tui::ui::scrim::dim_ink(a, self.buf, self.theme);
    }
    fn clear(&mut self, a: Rect) {
        for y in 0..a.height {
            self.line(
                a,
                y as usize,
                " ".repeat(a.width as usize),
                self.theme.panel(),
            )
        }
    }
}
impl Pult {
    pub fn select(&mut self, m: SetMember) {
        self.stage.acknowledge(&m);
        self.selection = Some(m);
        self.cursor = 0;
    }
    pub fn selected(&self) -> Option<&SetMember> {
        self.selection.as_ref()
    }
    pub fn captures(&self) -> bool {
        self.bot.is_some() || self.stage.captures() || self.other_modal()
    }
    pub fn other_modal(&self) -> bool {
        (!self.stage.captures()
            && self
                .stage
                .layout
                .current()
                .and_then(|id| self.conversations.get(id))
                .is_some_and(|v| v.open))
            || self.overlay_open()
    }
    pub(super) fn overlay_open(&self) -> bool {
        self.bot.is_some()
            || self.search
            || self.manager.is_some()
            || self.new_dialog.is_some()
            || self.consent.is_some()
            || self.review.is_some()
    }
    fn project(&self, rows: &[AgentStatusRecord]) -> VisibleGroups<'_> {
        let matches = filter::matches(&self.query, rows, &self.desk_snapshot.facets);
        let visible = bot_chat::roster_filter(rows);
        let mut v = self
            .sets
            .resolve_visible_groups(&self.view, rows, |m| matches(m) && visible(m));
        // Keep cards in pane order while the stage owns focus. Navigation and
        // rendering consume the same projection, including the mini-rail.
        if self.stage.activated && !self.stage.layout.rail {
            for group in v.groups.values_mut() {
                group.sort_by_key(|m| {
                    self.stage
                        .layout
                        .view
                        .slots
                        .iter()
                        .find_map(|(&slot, id)| (id == m).then_some(slot))
                        .unwrap_or(u32::MAX)
                });
            }
        }
        v
    }
    fn sync(&mut self, rows: &[AgentStatusRecord]) -> Vec<SetMember> {
        let v = self.project(rows);
        let (working, unknown) = split_working_unknown(
            v.groups.get(&RailGroup::Working).map_or(&[], Vec::as_slice),
            rows,
        );
        let mut items: Vec<_> = v
            .bands
            .iter()
            .filter(|b| !b.set.collapsed)
            .flat_map(|b| b.rows.iter())
            .cloned()
            .collect();
        for g in [RailGroup::WaitingForYou, RailGroup::ReadyForReview] {
            if let Some(m) = v.groups.get(&g) {
                items.extend(m.iter().cloned());
            }
        }
        items.extend(working);
        if !self.unknown_collapsed || !self.query.is_empty() {
            items.extend(unknown);
        }
        if (self.finished || !self.query.is_empty())
            && let Some(m) = v.groups.get(&RailGroup::Finished)
        {
            items.extend(m.iter().cloned());
        }
        if self.selection.as_ref() != items.get(self.cursor) {
            self.cursor = self
                .selection
                .as_ref()
                .and_then(|m| items.iter().position(|x| x == m))
                .unwrap_or(0)
        }
        self.selection = items.get(self.cursor).cloned();
        items
    }
    pub fn render(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        theme: &Theme,
        lang: UiLang,
        rows: &[AgentStatusRecord],
    ) {
        let ascii = theme.tier() == Tier::T0;
        let mut p = Paint {
            buf,
            theme,
            ascii,
            lang: lang,
        };
        let a = area.intersection(p.buf.area);
        if a.is_empty() {
            return;
        }
        p.clear(a);
        let full = a;
        let admitted = self.admit(rows);
        let rows = admitted.as_slice();
        self.stage.ru = lang == UiLang::Ru;
        if (self.stage.agent || !self.stage.layout.rail)
            && !self.other_modal()
            && let Some(id) = self.stage.layout.current()
        {
            self.selection = Some(id.clone());
        }
        self.sync(rows);

        if self.bot.is_some() {
            bot_chat::draw(self, &mut p, a, rows);
            return;
        }
        if desk::browser(self, &mut p, a, rows) {
            return;
        }
        let live = desk::active(self, a);
        let grid = live && desk::grid(self);
        let a = if live {
            desk::chrome(self, &mut p, a, rows)
        } else {
            a
        };
        let a = overlays::workspace(&mut self.stage, a, p.buf, theme, lang);
        let a = sets_ui::strip(self, &mut p, a, rows);
        let wide = a.width >= 100;
        let w = if grid {
            6
        } else if a.width < 75 {
            a.width.saturating_sub(40)
        } else if live && wide {
            32
        } else if wide {
            35
        } else {
            30
        };
        let right = Rect::new(a.x + w, a.y, a.width - w, a.height);
        let left = Rect::new(a.x, a.y, w.saturating_sub(u16::from(!live)), a.height);
        if live
            && !grid
            && self.stage.dialog.is_none()
            && self
                .stage
                .layout
                .current()
                .and_then(|id| self.conversations.get(id))
                .is_some_and(|v| v.open)
        {
            self.stage.rail_height = a.height;
            conversation::draw(self, &mut p, right, a, rows);
        } else {
            panels::draw(self, &mut p, right, a, rows, live);
        }
        if self.stage.page.is_none() && self.stage.recovery.is_none() {
            let left = Rect {
                height: self.stage.rail_height,
                ..left
            };
            if !live && w > 0 {
                let divider = p.style(if self.stage.agent {
                    Role::Gold
                } else {
                    Role::Iris
                });
                for y in a.y..left.bottom() {
                    p.buf
                        .set_string(left.right(), y, p.glyph("|", "│"), divider);
                }
            }
            if grid {
                desk::mini(self, &mut p, left, rows)
            } else {
                rail::draw(self, &mut p, left, rows, wide, live);
            }
            if !live
                && left.width < 36
                && a.width >= 36
                && self.view == View::All
                && (self.stage.activated || self.stage.message.is_some())
                && left.height > 2
            {
                let line = Rect::new(a.x, left.bottom() - 1, a.width, 1);
                p.clear(line);
                p.line(
                    line,
                    0,
                    rail::all_footer(&p, line.width),
                    p.style(Role::Iris),
                );
            }
            overlays::draw_popups(self, &mut p, right, a);
        }
        self.crew.draw(&mut p, a);
        if let Some(review) = &self.review {
            review.draw(a, p.buf, theme, lang);
            return;
        }
        if let Some(d) = &self.new_dialog {
            d.draw(
                &mut p,
                if live {
                    Rect {
                        height: full.height - 3,
                        ..full
                    }
                } else {
                    a
                },
            )
        }
        if let Some(c) = &self.consent {
            c.draw(&mut p, a)
        }
        if let Some(m) = &self.manager {
            m.draw(self, &mut p, a)
        }
        overlays::confirmations(self, full, p.buf, theme, lang, rows);
    }
    fn cycle(&mut self, back: bool) {
        let sets = self.sets.sets();
        let i = sets
            .iter()
            .position(|s| self.view == View::OnlySet(s.id.clone()))
            .map_or(0, |i| i + 1);
        let n = sets.len() + 1;
        let i = (i + if back { n - 1 } else { 1 }) % n;
        self.view = if i == 0 {
            View::All
        } else {
            View::OnlySet(sets[i - 1].id.clone())
        };
        self.selection = None;
        self.cursor = 0;
    }
    pub fn key(&mut self, k: KeyEvent, rows: &[AgentStatusRecord]) -> PultAction {
        use PultAction as A;
        if k.kind == KeyEventKind::Release {
            return A::None;
        }
        let admitted = self.admit(rows);
        let rows = admitted.as_slice();
        if let Some(chat) = &mut self.bot {
            if !chat.key(k) {
                self.bot = None;
            }
            return A::None;
        }
        if k.modifiers.contains(M::CONTROL) && matches!(k.code, K::Char('k' | 'K')) {
            return A::Unhandled;
        }
        if let Some(review) = &mut self.review {
            self.review_result = review.key(k);
            if self.review_result.is_some() {
                self.review = None
            }
            return A::None;
        }
        if let Some(mut m) = self.manager.take() {
            let (keep, action) = m.key(self, k);
            if keep {
                self.manager = Some(m)
            }
            return action;
        }
        if let Some(c) = &mut self.consent {
            if !c.key(k) {
                self.consent = None
            }
            return A::None;
        }
        if let Some(d) = &mut self.new_dialog {
            let (keep, action) = d.key(k);
            if !keep {
                self.new_dialog = None
            }
            return action;
        }
        if k.code == K::F(2) {
            self.new_dialog = Some(Default::default());
            return A::None;
        }
        if self.search {
            match k.code {
                K::Esc => {
                    self.search = false;
                    self.query.clear()
                }
                K::Enter => self.search = false,
                K::Tab => filter::complete(&mut self.query, &self.desk_snapshot.facets),
                K::Backspace => {
                    self.query.pop();
                }
                K::Char(c) => self.query.push(c),
                _ => {}
            }
            self.sync(rows);
            return A::None;
        }
        if conversation::key(self, k, rows) {
            return A::None;
        }
        let items = self.sync(rows);
        match k.code {
            K::Esc => self.query.clear(),
            K::Char('/') => self.search = true,
            K::Char('[' | ']') | K::Tab => {
                self.cycle(k.code == K::Char('['));
                return A::ViewChanged;
            }
            K::Char('a') if self.view != View::All => {
                self.view = View::All;
                self.query.clear();
                return A::ViewChanged;
            }
            K::Char('f') => {
                self.finished = !self.finished;
                self.sync(rows);
            }
            K::Char('u' | 'г') if k.modifiers.is_empty() => {
                self.unknown_collapsed = !self.unknown_collapsed;
                self.sync(rows);
            }
            K::Char('s') | K::F(10) if k.code == K::Char('s') || k.modifiers.contains(M::SHIFT) => {
                self.manager = Some(sets_ui::Manager::new(self))
            }
            K::Char('*') => {
                let id = match &self.view {
                    View::All => PINNED.to_string(),
                    View::OnlySet(id) => id.clone(),
                };
                return sets_ui::toggle(self, &id);
            }
            K::Up | K::Down | K::Home | K::End => {
                let last = items.len().saturating_sub(1);
                self.cursor = match k.code {
                    K::Home => 0,
                    K::End => last,
                    K::Up => self.cursor.saturating_sub(1),
                    _ => (self.cursor + 1).min(last),
                };
                self.selection = items.get(self.cursor).cloned();
                if let Some(id) = &self.selection {
                    self.stage.acknowledge(id);
                }
            }
            K::Char('j' | 'k') if k.modifiers.is_empty() => {
                let last = items.len().saturating_sub(1);
                self.cursor = if k.code == K::Char('k') {
                    self.cursor.saturating_sub(1)
                } else {
                    (self.cursor + 1).min(last)
                };
                self.selection = items.get(self.cursor).cloned();
                if let Some(id) = &self.selection {
                    self.stage.acknowledge(id);
                }
            }
            K::Enter | K::Char('п' | 'П' | 'p') => {
                if let Some(SetMember::Agent(m)) = &self.selection {
                    let id = AgentId(m.id.clone());
                    return if k.code == K::Enter {
                        A::EnterForeground(id)
                    } else {
                        A::Checked(id)
                    };
                }
            }
            _ => return A::Unhandled,
        }
        A::None
    }
}

pub(super) fn split_working_unknown(
    working: &[SetMember],
    rows: &[AgentStatusRecord],
) -> (Vec<SetMember>, Vec<SetMember>) {
    let unknown_ids: std::collections::BTreeSet<_> = rows
        .iter()
        .filter(|r| r.attention_state == AttentionState::Unknown)
        .map(SetMember::agent)
        .collect();
    let mut active = Vec::new();
    let mut unknown = Vec::new();
    for m in working {
        if unknown_ids.contains(m) {
            unknown.push(m.clone());
        } else {
            active.push(m.clone());
        }
    }
    (active, unknown)
}

pub(super) fn is_vibe_cmd(s: &str) -> bool {
    s.split_whitespace()
        .next()
        .and_then(|tok| tok.rsplit(['/', '\\']).next())
        .map(|name| name.strip_suffix(".exe").unwrap_or(name))
        .is_some_and(|name| name.eq_ignore_ascii_case("vibe"))
}

pub(super) fn session_runs_vibe(session: &super::agents_stage::Session) -> bool {
    if is_vibe_cmd(&session.title) || session.running.as_deref().is_some_and(is_vibe_cmd) {
        return true;
    }
    session
        .terminal
        .as_ref()
        .and_then(|t| t.lock().ok())
        .is_some_and(|t| {
            if !t.alternate() {
                return false;
            }
            let copy = t.grid().clean_copy();
            (copy.contains("F1 Search") && copy.contains("? Help"))
                || (copy.contains("F1 Поиск") && copy.contains("? Справка"))
                || (copy.contains("1 Agents") && copy.contains("4 Log"))
                || (copy.contains("1 Агенты") && copy.contains("4 Журнал"))
                || copy.contains("1 |2 3 4 5 |")
                || copy.contains("1 │2 3 4 5 │")
                || copy.contains("[1] |2 3 4 5 |")
        })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_chrome;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod vis1a_ext_frames;
#[cfg(test)]
mod vis1a_frames;

#[cfg(test)]
mod vis1b_pult_frames;
#[cfg(test)]
pub(super) fn seed_browser(app: &mut super::WorkspaceApp) {
    vis1b_pult_frames::populate(app, false, false);
}

#[cfg(test)]
pub(super) fn export_ansi(b: &Buffer) -> String {
    vis1a_frames::ansi(b)
}
