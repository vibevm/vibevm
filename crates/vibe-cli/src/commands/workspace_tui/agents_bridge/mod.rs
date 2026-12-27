#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
pub(super) mod automations;
mod history;
mod stream;
mod tasks;
#[cfg(test)]
mod vis1c_screens_frames;
#[derive(Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Other,
    History,
    Automation,
}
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
    pub pocket_active: bool,
    pub tasks_active: bool,
    tasks: tasks::ViewState,
    tab: Tab,
    stream: stream::Consumer,
    history: history::ViewState,
    automation: automations::StateView,
    decisions: agents_inbox::decisions::Queue,
    pub pocket_view: agents_pocket::PocketView,
    pub snapshot: StatusSnapshot,
    pub marks: ActivityMarksStore,
    pending_launch: Option<(Vec<String>, bool, Tier1Agent)>,
    pub(super) last: Option<Instant>,
    #[cfg(test)]
    pub fixture: bool,
    #[cfg(test)]
    fixture_counts: Option<[usize; 6]>,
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
        self.poll_stream();
        tasks::refresh(self, &path);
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
            if self.tab == Tab::History {
                self.history.refresh(&self.snapshot, &path);
            }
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
        if self.tab == Tab::Automation && self.pult.stage.page.is_none() {
            let stage = &mut self.pult.stage;
            stage.ru = lang == UiLang::Ru;
            automations::draw(
                area,
                buf,
                &self.automation,
                theme,
                lang,
                stage.paused.as_ref().map(|_| {
                    (
                        stage.pause_reason(),
                        stage.paused_since.as_deref(),
                        stage.paused_pending,
                    )
                }),
            );
            return;
        }
        if self.tab == Tab::History && self.pult.stage.page.is_none() {
            history::draw(area, buf, &self.history, theme, lang);
            return;
        }
        if self.tasks_active
            && !self.inbox_active
            && !self.pocket_active
            && self.pult.stage.page.is_none()
        {
            self.tasks.program = self
                .pult
                .stage
                .settings
                .providers()
                .first()
                .map(|i| Tier1Agent::ALL[*i]);
            tasks::draw(area, buf, &self.tasks, theme, lang);
            return;
        }
        if self.pocket_active && self.pult.stage.page.is_none() {
            self.pult.stage.ru = lang == UiLang::Ru;
            let body =
                agents_pult::overlays::workspace(&mut self.pult.stage, area, buf, theme, lang);
            agents_pocket::draw(body, buf, &self.pocket_view, &self.pult.stage, theme, lang);
            agents_pult::overlays::confirmations(
                &self.pult,
                area,
                buf,
                theme,
                lang,
                &self.snapshot.rows,
            );
            return;
        }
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
                if let Some(s) = i.summary.as_deref() {
                    return Some((&i.event_id, s));
                }
                let row = self.snapshot.rows.iter().find(|r| {
                    r.owner.id == i.agent_id
                        && r.owner.workspace.host == i.host_id
                        && r.turn_id == i.turn_id
                        && r.attention_state == i.attention_state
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
            let body = agents_pult::overlays::workspace(st, area, buf, theme, lang);
            agents_inbox::draw(body, buf, &self.inbox, theme, lang, preview);
            self.decisions.draw(body, buf, theme, lang);
            if st.confirm_resume || st.pause_details {
                agents_pult::overlays::confirmations(
                    &self.pult,
                    area,
                    buf,
                    theme,
                    lang,
                    &self.snapshot.rows,
                );
            }
        } else {
            self.observe_focus();
            self.pult
                .render(buf, area, theme, lang, &self.snapshot.rows)
        }
    }
}
mod input;
mod search;
mod tabs;
pub(super) fn format_agent_detail(raw: &str, lang: UiLang) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with(['{', '[']) {
        return format_json_detail(trimmed, lang);
    }
    let (event, rest) = trimmed.split_once(':').unwrap_or((trimmed, ""));
    let text = rest.trim();
    if event.eq_ignore_ascii_case("PermissionRequest") {
        if text.starts_with(['{', '[']) {
            return format_json_detail(text, lang);
        }
        let label = lang.tr("Asks permission", "Просит разрешение");
        let command = strip_inline_json(text.strip_suffix('?').unwrap_or(text).trim_end(), lang);
        return if command.is_empty() {
            label.into()
        } else {
            format!("{label}: {command}")
        };
    }
    if event.eq_ignore_ascii_case("AskUserQuestion") {
        if text.starts_with(['{', '[']) {
            return format_json_detail(text, lang);
        }
        let label = lang.tr("Asks a question", "Задаёт вопрос");
        let first = first_clean_line(&strip_inline_json(text, lang));
        return if first.is_empty() {
            label.into()
        } else {
            format!("{label}: {first}")
        };
    }
    if [
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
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
        return if text.starts_with(['{', '[']) {
            format_json_detail(text, lang)
        } else {
            strip_inline_json(text, lang)
        };
    }
    strip_inline_json(raw, lang)
}
fn first_clean_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}
fn pick_str<'a>(v: &'a serde_json::Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .filter_map(|k| v.get(*k).and_then(serde_json::Value::as_str))
        .map(str::trim)
        .find(|s| !s.is_empty())
}

fn extract_target(v: &serde_json::Value, lang: UiLang) -> String {
    if let Some(s) = pick_str(
        v,
        &[
            "summary",
            "file_path",
            "filepath",
            "path",
            "command",
            "cmd",
            "CommandLine",
            "url",
            "pattern",
            "target",
        ],
    ) {
        return clean_scalar(s, lang);
    }
    for key in ["input", "tool_input", "args"] {
        if let Some(sub) = v.get(key) {
            if let Some(s) = sub.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return clean_scalar(s, lang);
            }
            if sub.is_object() {
                let nested = extract_target(sub, lang);
                if !nested.is_empty() {
                    return nested;
                }
            }
        }
    }
    String::new()
}

fn clean_scalar(s: &str, lang: UiLang) -> String {
    let t = s.trim();
    if t.starts_with(['{', '[']) {
        first_clean_line(&format_json_detail(t, lang))
    } else {
        first_clean_line(&strip_inline_json(t, lang))
    }
}

fn format_permission_line(tool: &str, target: &str, lang: UiLang) -> String {
    let prefix = lang.tr("Asks permission", "Просит разрешение");
    match (tool.is_empty(), target.is_empty() || target == tool) {
        (true, true) => prefix.into(),
        (false, true) => format!("{prefix}: {tool}"),
        (true, false) => format!("{prefix}: {target}"),
        (false, false) => format!("{prefix}: {tool} {target}"),
    }
}

fn any_json_string(v: &serde_json::Value, depth: usize) -> Option<String> {
    if depth > 2 {
        return None;
    }
    match v {
        serde_json::Value::String(s) => {
            let t = s.trim();
            (!t.is_empty() && !t.starts_with(['{', '['])).then(|| first_clean_line(t))
        }
        serde_json::Value::Array(items) => items.iter().find_map(|i| any_json_string(i, depth + 1)),
        serde_json::Value::Object(map) => map.values().find_map(|i| any_json_string(i, depth + 1)),
        _ => None,
    }
}

fn partial_json_field(s: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let rest = s.get(s.find(&needle)? + needle.len()..)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for c in rest.chars() {
        if esc {
            out.push(if matches!(c, 'n' | 'r' | 't') { ' ' } else { c });
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            break;
        } else if !matches!(c, '{' | '}' | '[' | ']') {
            out.push(c);
        }
    }
    let line = first_clean_line(out.trim_end_matches('…'));
    (!line.is_empty()).then_some(line)
}

fn format_json_detail(s: &str, lang: UiLang) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(s) {
        if let Some(a) = v.get("approval") {
            let tool = pick_str(a, &["tool", "tool_name", "toolName", "permission", "name"])
                .or_else(|| pick_str(&v, &["tool", "tool_name", "toolName", "permission"]))
                .map(|t| clean_scalar(t, lang))
                .unwrap_or_default();
            let mut target = extract_target(a, lang);
            if target.is_empty() {
                target = extract_target(&v, lang);
            }
            return format_permission_line(&tool, &target, lang);
        }
        if v.get("questions").is_some() || v.get("question").is_some() {
            let q = v["questions"]
                .as_array()
                .and_then(|arr| {
                    arr.iter().find_map(|item| {
                        pick_str(item, &["question", "title", "label", "text"])
                            .or_else(|| item.as_str().map(str::trim).filter(|x| !x.is_empty()))
                    })
                })
                .or_else(|| {
                    pick_str(
                        &v,
                        &["question", "summary", "prompt", "title", "message", "text"],
                    )
                })
                .map(|q| clean_scalar(q, lang))
                .unwrap_or_default();
            let prefix = lang.tr("Asks a question", "Задаёт вопрос");
            return if q.is_empty() {
                prefix.into()
            } else {
                format!("{prefix}: {q}")
            };
        }
        if let Some(raw_tool) = pick_str(&v, &["tool", "tool_name", "toolName", "permission"]) {
            let tool = clean_scalar(raw_tool, lang);
            let target = extract_target(&v, lang);
            return format_permission_line(&tool, &target, lang);
        }
        if let Some(msg) = pick_str(
            &v,
            &[
                "summary",
                "message",
                "text",
                "prompt",
                "title",
                "detail",
                "description",
                "reason",
                "status",
            ],
        )
        .or_else(|| pick_str(&v, &["error"]).filter(|e| !e.eq_ignore_ascii_case("error")))
        {
            let clean = clean_scalar(msg, lang);
            if !clean.is_empty() {
                return clean;
            }
        }
        if let Some(found) = any_json_string(&v, 0) {
            return found;
        }
        return lang
            .tr("Details unavailable", "Подробности недоступны")
            .into();
    }
    if s.contains("\"approval\"") || s.contains("\"tool\"") || s.contains("\"tool_name\"") {
        let tool = partial_json_field(s, "tool")
            .or_else(|| partial_json_field(s, "tool_name"))
            .unwrap_or_default();
        let target = partial_json_field(s, "summary")
            .or_else(|| partial_json_field(s, "file_path"))
            .or_else(|| partial_json_field(s, "command"))
            .unwrap_or_default();
        return format_permission_line(&tool, &target, lang);
    }
    if s.contains("\"questions\"") || s.contains("\"question\"") {
        let q = partial_json_field(s, "question")
            .or_else(|| partial_json_field(s, "summary"))
            .unwrap_or_default();
        let prefix = lang.tr("Asks a question", "Задаёт вопрос");
        return if q.is_empty() {
            prefix.into()
        } else {
            format!("{prefix}: {q}")
        };
    }
    for key in ["summary", "message", "text", "prompt", "title", "reason"] {
        if let Some(val) = partial_json_field(s, key) {
            return val;
        }
    }
    lang.tr("Details unavailable", "Подробности недоступны")
        .into()
}

fn strip_inline_json(s: &str, lang: UiLang) -> String {
    if !s.contains('{') {
        return s.into();
    }
    s.split('\n')
        .map(|line| {
            let t = line.trim();
            if t.starts_with('{') {
                return format_json_detail(t, lang);
            }
            if let Some(idx) = line.find('{') {
                let tail = line[idx..].trim();
                if serde_json::from_str::<serde_json::Value>(tail).is_ok_and(|v| v.is_object())
                    || tail.contains("\":")
                {
                    let head = line[..idx].trim_end();
                    let summary = format_json_detail(tail, lang);
                    return if head.is_empty() {
                        summary
                    } else {
                        format!("{head} {summary}")
                    };
                }
            }
            line.into()
        })
        .collect::<Vec<_>>()
        .join("\n")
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

#[cfg(test)]
#[path = "../w10_c1_frames_a.rs"]
mod w10_c1_frames_a;
