#![deny(unsafe_code)]
use super::UiLang;
use crate::commands::tree::tui::{
    theme::{Role, Theme, Tier},
    ui::system::panel::{ChromePanelSpec, Panel},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyEventKind};
use serde_json::{Value, json};
#[cfg(test)]
use vibe_agents::orchestration::{Actor, Engine};
#[derive(Default)]
pub(crate) struct Queue {
    rows: Vec<Value>,
    cursor: usize,
    hidden: bool,
    offline: bool,
    draft: Option<String>,
    comment: String,
    notice: String,
}
pub(crate) fn failed_row(t: &Value) -> Option<Value> {
    let dispatch = t["failed_dispatch"].as_str()?;
    (t["failed"] == true && t["status"] == "in_progress").then(|| {
        json!({
            "type": "failed", "task": t["id"], "run": t["run"],
            "dispatch": dispatch, "task_title": t["title"], "body": t["result"]
        })
    })
}
fn options(v: &Value, l: UiLang) -> Vec<String> {
    if v["type"] == "failed" {
        return vec![
            l.tr("Retry", "Повторить").into(),
            l.tr("Cancel task", "Отменить задачу").into(),
        ];
    }
    if v["type"] == "approval" {
        let mut a = vec![l.tr("Yes", "Да").into()];
        if v["session_offered"] == true {
            a.push(l.tr("Always this session", "Всегда в этом сеансе").into());
        }
        a.push(l.tr("No", "Нет").into());
        return a;
    }
    match &v["options"] {
        Value::String(s) => s.split(',').map(|s| s.trim().into()).collect(),
        Value::Array(a) => a
            .iter()
            .filter_map(|s| s.as_str().map(String::from))
            .collect(),
        _ => vec![],
    }
}
fn decision(
    v: &Value,
    choice: Option<usize>,
    comment: &str,
    l: UiLang,
) -> anyhow::Result<(String, Value)> {
    let mut p = json!({"run":v["run"]});
    let m = if v["type"] == "failed" {
        p["id"] = v["task"].clone();
        p["failed_dispatch"] = v["dispatch"].clone();
        p["status"] = json!(match choice {
            Some(0) => "planned",
            Some(1) => "cancelled",
            _ => anyhow::bail!("choice"),
        });
        "task_update"
    } else if v["type"] == "approval" {
        let i = choice.ok_or_else(|| anyhow::anyhow!("choice"))?;
        anyhow::ensure!(i < options(v, l).len());
        p["dispatch"] = v["dispatch"].clone();
        p["prompt"] = v["prompt"].clone();
        let session = i == 1 && v["session_offered"] == true;
        if session {
            p["session"] = json!(true)
        }
        if !comment.trim().is_empty() {
            p["comment"] = json!(comment)
        } else {
            anyhow::ensure!(v["reason_required"] != true)
        }
        if i != 0 && !session {
            "deny"
        } else {
            "approve"
        }
    } else {
        let opts = options(v, l);
        let text = match choice {
            Some(i) => opts.get(i).map(String::as_str).unwrap_or_default(),
            None => comment,
        };
        anyhow::ensure!(!text.trim().is_empty());
        p["id"] = v["id"].clone();
        if v["type"] == "gate" {
            p["resolution"] = json!(text);
            "gate_resolve"
        } else {
            p["body"] = json!(text);
            "reply"
        }
    };
    p["request"] = json!(format!(
        "tui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    Ok((m.into(), p))
}
#[cfg(test)]
fn resolve(
    e: &Engine,
    v: &Value,
    choice: Option<usize>,
    comment: &str,
    l: UiLang,
) -> anyhow::Result<()> {
    let (m, p) = decision(v, choice, comment, l)?;
    e.call(
        Actor {
            session: "human",
            person: true,
        },
        &m,
        &p,
    )?;
    Ok(())
}
impl Queue {
    pub(crate) fn offline(&mut self) {
        self.replace(vec![]);
        self.offline = true;
    }
    pub(crate) fn replace(&mut self, rows: Vec<Value>) {
        self.offline = false;
        let old = self.rows.get(self.cursor);
        if let Some(i) = rows.iter().position(|v| Some(v) == old) {
            self.cursor = i
        } else {
            self.draft = None;
            self.comment.clear();
            self.notice.clear();
            self.cursor = 0;
            self.hidden = old.is_some() && !rows.is_empty()
        }
        self.rows = rows;
    }
    pub(crate) fn editing(&self) -> bool {
        self.draft.is_some()
    }
    pub(crate) fn key(&mut self, k: KeyEvent, l: UiLang) -> bool {
        self.key_with(k, l, crate::commands::agents::runtime::request)
    }
    pub(super) fn key_with(
        &mut self,
        k: KeyEvent,
        l: UiLang,
        mut request: impl FnMut(&str, Value) -> anyhow::Result<Value>,
    ) -> bool {
        if self.offline || self.rows.is_empty() {
            return false;
        }
        if self.draft.is_none() && matches!(k.code, K::Char('g' | 'G' | 'г' | 'Г')) {
            self.hidden = !self.hidden;
            return true;
        }
        if self.hidden {
            return false;
        }
        if k.kind != KeyEventKind::Press {
            return true;
        }
        let v = &self.rows[self.cursor];
        let approval = v["type"] == "approval";
        let choice = match k.code {
            K::Esc => {
                if self.draft.take().is_none() {
                    self.hidden = true
                }
                return true;
            }
            K::Backspace if self.editing() => {
                self.draft.as_mut().unwrap().pop();
                return true;
            }
            K::Char(c) if self.editing() => {
                self.draft.as_mut().unwrap().push(c);
                return true;
            }
            K::Up => {
                self.cursor = self.cursor.saturating_sub(1);
                self.draft = None;
                self.comment.clear();
                self.notice.clear();
                return true;
            }
            K::Down => {
                self.cursor = (self.cursor + 1).min(self.rows.len() - 1);
                self.draft = None;
                self.comment.clear();
                self.notice.clear();
                return true;
            }
            K::Enter if v["type"] == "failed" => return true,
            K::Enter if self.editing() && !approval => None,
            K::Enter if self.editing() => {
                self.comment = self.draft.take().unwrap_or_default();
                self.notice = l.tr("Choose an option", "Выберите вариант").into();
                return true;
            }
            K::Enter => {
                self.draft = Some(String::new());
                return true;
            }
            K::Char(c @ '1'..='9') if k.modifiers.is_empty() => Some(c as usize - '1' as usize),
            _ => return false,
        };
        if approval && v["reason_required"] == true && self.comment.trim().is_empty() {
            self.draft = Some(String::new());
            return true;
        }
        if !request("service.health", json!({})).is_ok_and(|v| v["running"] == true) {
            self.offline();
            return true;
        }
        let result = decision(v, choice, self.draft.as_deref().unwrap_or(&self.comment), l)
            .and_then(|(method, params)| request(&format!("orch.{method}"), params));
        if result.is_ok() {
            self.rows.remove(self.cursor);
            self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
            self.draft = None;
            self.comment.clear();
            self.notice.clear();
        } else {
            self.notice = l
                .tr(
                    "Not sent; check the request",
                    "Не отправлено; проверьте запрос",
                )
                .into()
        }
        true
    }
    pub(crate) fn draw(&self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        if self.offline && a.height > 0 {
            b.set_stringn(
                a.x,
                a.y,
                l.tr("Host offline", "Хост недоступен"),
                a.width as usize,
                t.danger(),
            );
            return;
        }
        if self.rows.is_empty() || a.width < 30 || a.height < 10 {
            return;
        }
        let title = l.tr("G Decisions", "Г Решения");
        if self.hidden {
            b.set_stringn(
                a.x,
                a.y,
                format!("{title} ({})", self.rows.len()),
                a.width as usize,
                t.section_badge(Role::Gold),
            );
            return;
        }
        let count = self.rows.len();
        for (y, text, style) in [
            (
                a.bottom() - 3,
                format!(
                    "{} {}/{}",
                    l.tr("Inbox: decisions", "Входящие: решения"),
                    self.cursor + 1,
                    count
                ),
                t.role_fg(Role::Iris),
            ),
            (
                a.bottom() - 2,
                format!("{} {count}", l.tr("Need answer:", "Нужен ответ:")),
                t.role_fg(Role::Love),
            ),
        ] {
            b.set_string(a.x, y, " ".repeat(a.width as usize), t.base());
            b.set_stringn(a.x, y, text, a.width as usize, style);
        }
        let w = a.width;
        let r = Rect::new(a.right() - w, a.y + 1, w, a.height - 4);
        for y in r.y..r.bottom() {
            b.set_string(r.x, y, " ".repeat(w as usize), t.base());
        }
        let a = Panel::paint_chrome(
            r,
            ChromePanelSpec {
                left_title: Line::styled(
                    format!(" {title} · {}/{} ", self.cursor + 1, self.rows.len()),
                    t.role_fg_bold(Role::Gold),
                ),
                right_title: None,
                bottom_right: None,
                border_style: t.role_fg(Role::Iris),
                bg: t.base(),
                rounded: true,
                focused: true,
                inset_x: 1,
            },
            t,
            b,
        )
        .inner;
        let mut put = |y: u16, s: String, style| {
            if y < a.height {
                let safe = super::super::agents_bridge::display_text(&s, t.tier() == Tier::T0, l);
                b.set_stringn(a.x, a.y + y, safe, a.width as usize, style);
            }
        };
        let v = &self.rows[self.cursor];
        let (label, key) = match v["type"].as_str() {
            Some("failed") => (l.tr("Attempt failed", "Попытка не удалась"), "task_title"),
            Some("gate") => (l.tr("decision needed", "нужно ваше решение"), "question"),
            Some("approval") => (l.tr("Permission", "Разрешение"), "prompt"),
            _ => (l.tr("Question", "Вопрос"), "subject"),
        };
        put(
            0,
            format!("{label} · {}", v[key].as_str().unwrap_or_default()),
            t.row_selection(),
        );
        let choices = options(v, l);
        if v["type"] == "failed" {
            for (i, s) in choices.iter().enumerate() {
                put(
                    1 + i as u16,
                    format!("{}  {s}", i + 1),
                    t.role_fg_bold(Role::Iris),
                );
            }
            put(3, self.notice.clone(), t.danger());
            put(4, v["body"].as_str().unwrap_or_default().into(), t.text());
            put(
                5,
                l.tr(
                    "Up/Down select · Esc back to Inbox",
                    "↑↓ выбор · Esc к Входящим",
                )
                .into(),
                t.dim(),
            );
            return;
        }
        let end = a.height.saturating_sub(3);
        let start = end
            .saturating_sub(choices.len().min(9) as u16)
            .min(15)
            .max(4);
        let files = v["files"].as_array().map(|paths| {
            paths
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        });
        let mut y = 5;
        for (label, value, style) in [
            (
                l.tr("Waiting:", "Ожидает:"),
                v["task"].as_str().or(v["dispatch"].as_str()),
                t.role_fg(Role::Gold),
            ),
            (l.tr("Task:", "Задача:"), v["task_title"].as_str(), t.text()),
            (l.tr("Context:", "Контекст:"), v["body"].as_str(), t.text()),
            (
                l.tr("Command:", "Команда:"),
                v["command"].as_str().or(v["prompt"].as_str()),
                t.role_fg(Role::Foam),
            ),
            (l.tr("Branch:", "Ветка:"), v["branch"].as_str(), t.text()),
            (
                l.tr("Files:", "Файлы:"),
                files.as_deref().or(v["files"].as_str()),
                t.text(),
            ),
            (
                l.tr("Blocked:", "Причина остановки:"),
                v["reason"].as_str(),
                t.role_fg(Role::Gold),
            ),
        ] {
            if let Some(text) = value.filter(|s| !s.is_empty())
                && y < start
            {
                put(y, format!("{label} {text}"), style);
                y += 1;
            }
        }
        for (i, s) in choices.iter().take(9).enumerate() {
            put(
                start + i as u16,
                format!("{}  {s}", i + 1),
                t.role_fg_bold(Role::Iris),
            );
        }
        let label = if v["type"] == "approval" {
            l.tr("Reason", "Причина")
        } else {
            l.tr("Custom answer", "Свой ответ")
        };
        put(
            a.height.saturating_sub(3),
            format!(
                "Enter {label}: {}",
                self.draft.as_deref().unwrap_or(&self.comment)
            ),
            t.text(),
        );
        put(a.height.saturating_sub(2), self.notice.clone(), t.danger());
        put(
            a.height.saturating_sub(1),
            l.tr(
                "Up/Down select · Esc back to Inbox",
                "↑↓ выбор · Esc к Входящим",
            )
            .into(),
            t.dim(),
        );
    }
}
#[test]
fn gate_replay_and_question_reply() -> anyhow::Result<()> {
    let e = Engine::memory()?;
    let a = Actor {
        session: "owner",
        person: true,
    };
    let l = UiLang::En;
    let run = e.call(
        a,
        "run_create",
        &json!({"objective":"test","request":"run"}),
    )?;
    let task = e.call(a, "task_create", &json!({"brief":"one","request":"one"}))?;
    let mut gate = e.call(
        a,
        "gate_create",
        &json!({"question":"ready?","task":task["id"],"options":["yes","no"],"request":"gate"}),
    )?;
    gate["run"] = run["id"].clone();
    gate["type"] = json!("gate");
    resolve(&e, &gate, Some(0), "", l)?;
    resolve(&e, &gate, Some(0), "", l)?;
    assert!(resolve(&e, &gate, Some(1), "", l).is_err());
    let q = e.call(
        a,
        "ask",
        &json!({"question":"Which?","request":"ask","options":["A","B"]}),
    )?;
    resolve(&e, &q, None, "C", l)?;
    assert_eq!(e.call(a, "inbox", &json!({}))?["items"][0]["answer"], "C");
    Ok(())
}
#[test]
fn approval_scope_is_explicit() {
    let l = UiLang::En;
    let mut v = json!({"type":"approval"});
    assert_eq!(options(&v, l), ["Yes", "No"]);
    v["session_offered"] = json!(true);
    assert_eq!(options(&v, l), ["Yes", "Always this session", "No"]);
}
