#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use super::*;
use crate::commands::agents::{state_dir, status::State};
use agents_inbox::{Inbox, InboxAction as I};
use agents_pult::{
    Pult, PultAction as A,
    new_dialog::{NewDialog, Preflight},
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::time::Instant;
use vibe_agents::{
    AgentId, StatusSnapshot, Tier1Agent,
    attention::{ActivityMarksStore, BadgeSummary, SetScope, mark_agent_checked},
    catalog::preflight::Search,
    launch_seam::LocalProcessExecutor,
    sets::{SetMember, SetStore, View},
};
#[derive(Default)]
pub(super) struct Roster {
    pub pult: Pult,
    pub inbox: Inbox,
    pub inbox_active: bool,
    pub snapshot: StatusSnapshot,
    pub marks: ActivityMarksStore,
    pending_launch: Option<(Vec<String>, bool, Tier1Agent)>,
    pub(super) last: Option<Instant>,
    #[cfg(test)]
    pub fixture: bool,
}
impl Roster {
    pub fn refresh(&mut self) {
        #[cfg(test)]
        if self.fixture || std::env::var_os("VIBE_AGENTS_STATE_DIR").is_none() {
            return;
        }
        if self.last.is_some_and(|t| t.elapsed().as_millis() < 500) {
            return;
        }
        self.last = Some(Instant::now());
        let Ok(path) = state_dir() else { return };
        if !path.is_dir() {
            return;
        }
        if let Ok(s) = State::open() {
            let mut snapshot = s.engine.snapshot();
            let ids: std::collections::BTreeSet<_> =
                snapshot.rows.iter().map(SetMember::agent).collect();
            snapshot.rows.extend(
                self.snapshot
                    .rows
                    .iter()
                    .filter(|r| {
                        self.pult
                            .stage
                            .sessions
                            .get(&SetMember::agent(r))
                            .is_some_and(|s| s.hosted && s.shell)
                            && !ids.contains(&SetMember::agent(r))
                    })
                    .cloned(),
            );
            self.snapshot = snapshot;
            self.marks = s.marks;
            self.pult.now_ms = s.now;
        }
        if !self.pult.captures()
            && let Ok(sets) = SetStore::load(&path.join("sets.json"))
        {
            self.pult.sets = sets;
        }
    }
    fn scope(&self) -> Option<SetScope> {
        let View::OnlySet(id) = &self.pult.view else {
            return None;
        };
        let set = self.pult.sets.sets().iter().find(|s| s.id == *id);
        Some(
            self.snapshot
                .rows
                .iter()
                .filter(|r| set.is_some_and(|s| s.members.contains(&SetMember::agent(r))))
                .map(|r| r.owner.id.clone())
                .collect(),
        )
    }
    pub fn badges(&self) -> BadgeSummary {
        BadgeSummary::compute(
            &self.snapshot,
            &self.marks,
            self.scope().as_ref(),
            self.pult.now_ms,
        )
    }
    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        if self.inbox_active {
            self.inbox.refresh(
                &self.snapshot,
                &self.marks,
                self.scope().as_ref(),
                self.pult.now_ms,
            );
            let st = &self.pult.stage;
            self.inbox.titles = st
                .sessions
                .keys()
                .map(|id| (id.clone(), st.title(id).to_owned()))
                .collect();
            let preview = self.inbox.selected().and_then(|i| {
                let row =
                    self.snapshot.rows.iter().find(|r| {
                        r.owner.id == i.agent_id && r.owner.workspace.host == i.host_id
                    })?;
                let d = &row.lead.details;
                Some((
                    &i.event_id,
                    d.interactive_prompt
                        .as_deref()
                        .or(d.last_assistant_message.as_deref())
                        .or(d.prompt.as_deref())
                        .unwrap_or(""),
                ))
            });
            let st = &mut self.pult.stage;
            st.ru = matches!(lang, UiLang::Ru);
            let paused = st.paused.is_some() && area.height >= 6;
            let body = Rect {
                height: area.height - u16::from(paused),
                ..area
            };
            agents_inbox::draw(body, buf, &self.inbox, theme, lang, preview);
            if paused {
                for y in (area.bottom() - 3..area.bottom() - 1).rev() {
                    for x in area.x..area.right() {
                        buf[(x, y + 1)] = buf[(x, y)].clone();
                        buf[(x, y)].reset();
                    }
                }
                buf.set_stringn(
                    area.x,
                    area.bottom() - 3,
                    display_text(
                        &format!("R · {}", st.status_line()),
                        theme.tier() == crate::commands::tree::tui::theme::Tier::T0,
                        lang,
                    ),
                    area.width as usize,
                    theme.text(),
                );
            }
        } else {
            self.pult
                .render(buf, area, theme, lang, &self.snapshot.rows)
        }
    }
}
mod input;
mod search;
pub(super) fn format_agent_detail(raw: &str, lang: UiLang) -> String {
    let (event, text) = raw.trim().split_once(':').unwrap_or((raw.trim(), ""));
    let text = text.trim();
    if event.eq_ignore_ascii_case("PermissionRequest") {
        let label = lang.tr("permission", "разрешение");
        let command = text.strip_suffix('?').unwrap_or(text).trim_end();
        return if command.is_empty() {
            label.into()
        } else {
            format!("{label}: {command}")
        };
    }
    if [
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "AskUserQuestion",
        "Notification",
        "UserPromptSubmit",
        "SessionStart",
        "SessionEnd",
        "SubagentStart",
        "SubagentStop",
    ]
    .iter()
    .any(|name| event.eq_ignore_ascii_case(name))
    {
        return text.into();
    }
    raw.into()
}

fn glyph(c: char, _lang: UiLang) -> Option<&'static str> {
    Some(match c {
        '←' => "<",
        '→' => ">",
        '↑' => "^",
        '↓' => "v",
        '«' | '»' => "\"",
        '…' => "...",
        '⇧' => "Shift+",
        '×' => "x",
        '▾' | '▼' => "v",
        '▸' | '▶' => ">",
        '◀' => "<",
        '▲' => "^",
        '│' | '▌' | '┃' | '▎' | '▏' => "|",
        '·' | '—' | '–' | '─' | '━' => "-",
        '•' | '◆' | '★' | '●' => "*",
        '✓' => "+",
        '○' => "o",
        '⠀'..='⣿' => ">",
        '─'..='◿' => "+",
        _ => return None,
    })
}
pub(super) fn display_text(text: &str, ascii: bool, lang: UiLang) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push(' ')
        } else if ascii && !c.is_ascii() && !matches!(c, 'А'..='я' | 'ё' | 'Ё') {
            out.push_str(glyph(c, lang).unwrap_or(" "))
        } else {
            out.push(c)
        }
    }
    out
}
pub(super) fn ascii_chrome(buf: &mut Buffer) {
    for cell in &mut buf.content {
        if let Some(c) = cell.symbol().chars().next()
            && !matches!(c, '«' | '»')
            && let Some(s) = match c {
                '←' => Some("<"),
                '→' | '▸' => Some(">"),
                '↑' | '⇧' => Some("^"),
                '↓' | '▾' => Some("v"),
                '…' => Some("."),
                _ => glyph(c, UiLang::En),
            }
        {
            cell.set_symbol(s);
        }
    }
}
use agents_search::{self as ag, Placement};
use search_everywhere::{Activation, Category, Match, Target};
#[derive(Default)]
pub(super) struct Provider {
    snapshot: StatusSnapshot,
    live: ag::LiveRows,
    names: Names,
    recent: Vec<SetMember>,
    highlight: bool,
    query: String,
    now: u64,
    lang: Option<UiLang>,
}
mod labels;
use labels::*;
