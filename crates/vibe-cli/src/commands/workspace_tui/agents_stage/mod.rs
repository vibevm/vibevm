#![deny(unsafe_code)]
//! Client-side stage. Host messages carry stable identities, never transient row indices.
#![allow(dead_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A16-pane-interaction#input"
);
mod actions;
mod bridge;
mod clipboard;
pub mod compose;
pub mod copy;
mod find;
pub mod hint_mode;
mod input;
mod karman;
pub mod layout;
mod link_menu;
pub mod links;
pub mod menu;
pub mod pane;
mod quick;
pub mod recovery;
mod search;
pub mod settings;
use layout::{Layout, Preset, SlotId};
use menu::{Dialog, Item};
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
pub use search::{PresetOutcome, preset_dispatch_status};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
};
use vibe_agents::{AgentStatusRecord, Tier1Agent, sets::SetMember as Id, term::Terminal};
#[derive(Default)]
pub struct Session {
    pub attention: Option<vibe_agents::AttentionState>,
    pub last_delivery_state: Option<vibe_agents::AttentionState>,
    pub queue: Vec<String>,
    pub delivery_notice: String,
    pub delivery_pending: bool,
    pub terminal: Option<Arc<Mutex<Terminal>>>,
    pub display: pane::Display,
    pub consent: Option<(u64, String, String)>,
    pub hosted: bool,
    pub shell: bool,
    pub running: Option<String>,
    pub sleeping: bool,
    pub resumable: bool,
    pub ended: bool,
    pub generation: String,
    pub session_id: String,
    pub title: String,
    pub branch: String,
    pub cwd: PathBuf,
    pub root: PathBuf,
    pub project: String,
    pub interrupt: Vec<u8>,
    pub provider: Option<Tier1Agent>,
    pub queued: bool,
    pub new: bool,
    pub local: bool,
    pub wsl: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Target(pub Id, pub String);
#[derive(Debug)]
pub enum Request {
    Delivery(Target, &'static str, serde_json::Value),
    Acknowledge(Target),
    Attach(Target),
    Write(Target, Vec<Vec<u8>>),
    TakeSize(Target, Rect),
    Shell(Target, SlotId),
    Stop(Target),
    Sleep(Vec<Target>),
    Wake(Target),
    Restart(Target, bool),
    Rename(Target, String),
    Navigate(links::Target),
    Reveal(PathBuf),
    LineHistory(PathBuf, PathBuf, usize),
    OpenImage(Target, u16, i32),
    Refresh,
    SaveSettings,
    PauseAutomation(String),
    ResumeAutomation,
    Batch(Vec<Target>, bool),
    Quit(Vec<Target>),
    Recovery(recovery::Decision),
}
#[derive(Default)]
pub struct Stage {
    pub slots: BTreeMap<char, vibe_settings::agents::Preset>,
    pub presets_rect: Option<Rect>,
    pub prefix: bool,
    pub hints: Option<hint_mode::Hints>,
    pub link: Option<hint_mode::Hit>,
    pub link_popup: bool,
    pub adjacent: Option<Target>,
    pub log_anchor: Option<(Target, usize)>,
    pub unc: bool,
    pub preview: Option<Arc<Mutex<Option<String>>>>,
    pub message: Option<compose::Message>,
    pub attach_id: Option<String>,
    pub pocket: vibe_agents::transfer::KarmanStore,
    pub captured: Option<(String, bool)>,
    pub clipboard: Option<String>,
    pub fork: Option<(Tier1Agent, String, String)>,
    pub layout: Layout,
    pub sessions: BTreeMap<Id, Session>,
    pub order: Vec<Id>,
    pub agent: bool,
    pub pass_all: bool,
    pub consent_choice: Option<(Target, u64, &'static str)>,
    pub activated: bool,
    pub requests: VecDeque<Request>,
    pub dialog: Option<Dialog>,
    pub settings: settings::Settings,
    pub page: Option<settings::Page>,
    pub recovery: Option<recovery::Recovery>,
    pub commands: Vec<menu::Quick>,
    pub status: String,
    pub rail_height: u16,
    pub paused: Option<String>,
    pub paused_pending: usize,
    pub confirm_resume: bool,
    pub notices: Vec<String>,
    pub used: usize,
    pub settings_resume: Vec<String>,
    pub last_selection: String,

    pub sizes: BTreeMap<Id, Rect>,
    pub ru: bool,
}
impl Stage {
    pub fn sync(&mut self, rows: &[AgentStatusRecord]) {
        self.order.clear();
        for row in rows {
            let id = Id::agent(row);
            self.order.push(id.clone());
            let p = self.sessions.entry(id).or_default();
            if !p.generation.is_empty() && p.generation != row.owner.launch_token {
                *p = Session::default()
            }
            p.generation = row.owner.launch_token.clone();
            p.session_id = row
                .owner
                .session_id
                .as_ref()
                .map(|s| s.0.clone())
                .unwrap_or_default();
            p.local = row.owner.local;
            p.provider = row.owner.provider;
            p.attention = Some(row.attention_state);
            p.ended = row.ended;
            p.resumable = !p.hosted && row.resume_kept && row.resume_retired != Some(true);
            if p.cwd.as_os_str().is_empty() {
                p.cwd = row.owner.workspace.worktree_id.clone().into();
                p.root = p.cwd.clone()
            }
        }
        let more: Vec<_> = (self
            .sessions
            .iter()
            .filter(|(i, s)| s.shell && !self.order.contains(i))
            .map(|(i, _)| i.clone()))
        .collect();
        self.order.extend(more);
        if self.agent && !self.layout.current().is_some_and(|id| self.live(id)) {
            self.agent = false;
            self.pass_all = false;
        }
    }
    pub fn captures(&self) -> bool {
        self.message.is_some()
            || self.agent
            || self.dialog.is_some()
            || self.page.is_some()
            || self.recovery.is_some()
    }
    pub fn live(&self, id: &Id) -> bool {
        self.order.contains(id)
            && self
                .sessions
                .get(id)
                .is_some_and(|s| !s.ended && !s.sleeping)
    }
    pub fn target(&self, id: &Id) -> Target {
        Target(
            id.clone(),
            self.sessions
                .get(id)
                .map(|s| s.generation.clone())
                .unwrap_or_default(),
        )
    }
    pub fn valid(&self, t: &Target) -> bool {
        self.live(&t.0) && self.target(&t.0) == *t
    }
    pub fn worktree(&self, id: &Id) -> String {
        let s = &self.sessions[id];
        if s.branch.is_empty() {
            tree_label(&s.cwd)
        } else {
            s.branch.clone()
        }
    }
    pub fn title(&self, id: &Id) -> &str {
        let Some(s) = self.sessions.get(id) else {
            return "—";
        };
        if !s.title.is_empty() && s.title != id.key().id {
            return &s.title;
        }
        if s.shell {
            return if self.ru { "оболочка" } else { "shell" };
        }
        s.provider
            .map_or(if self.ru { "Агент" } else { "Agent" }, Tier1Agent::slug)
    }
    pub fn acknowledge(&mut self, id: &Id) {
        self.status.clear();
        if let Some(s) = self.sessions.get_mut(id)
            && s.hosted
            && s.new
        {
            s.new = false;
            self.requests
                .push_back(Request::Acknowledge(self.target(id)));
        }
    }
    pub fn place(&mut self, id: Id, slot: SlotId, enter: bool) {
        self.activated = true;
        if self.sessions.get(&id).is_some_and(|s| s.sleeping) {
            self.dialog = Some(Dialog::wake(self.title(&id), self.target(&id), self.ru));
            return;
        }
        self.acknowledge(&id);
        self.layout.place(slot, id.clone());
        if self.live(&id) {
            self.requests.push_back(Request::Attach(self.target(&id)));
            if enter {
                self.enter()
            }
        } else {
            self.exit_card(&id)
        }
    }
    pub fn exit_card(&mut self, id: &Id) {
        let Some(s) = self.sessions.get(id) else {
            return;
        };
        self.dialog = Some(if s.sleeping {
            Dialog::wake(self.title(id), self.target(id), self.ru)
        } else {
            Dialog::exit(self.title(id), self.target(id), s.resumable, self.ru)
        })
    }
    pub fn enter(&mut self) {
        let Some(id) = self.layout.current().cloned() else {
            return;
        };
        if !self.live(&id) {
            self.exit_card(&id);
            return;
        }
        self.agent = true;
        self.layout.rail = false;
        self.take_size(&id)
    }
    pub fn take_size(&mut self, id: &Id) {
        if let Some(r) = self.sizes.get(id) {
            self.requests
                .push_back(Request::TakeSize(self.target(id), *r))
        }
    }
    pub fn write(&mut self, id: &Id, bytes: Vec<Vec<u8>>) {
        if !self.live(id) || bytes.iter().all(Vec::is_empty) {
            return;
        }
        if self.requests.len() >= 1024 {
            self.status = if self.ru {
                "Очередь ввода заполнена"
            } else {
                "Input queue is full"
            }
            .into();
            return;
        }
        let s = self.sessions.get_mut(id).unwrap();
        s.display.selection = None;
        s.display.scroll = 0;
        self.requests
            .push_back(Request::Write(self.target(id), bytes))
    }
    pub fn paste(&mut self, s: &str, forced: bool) {
        if !self.agent {
            self.status = if self.ru {
                "Чтобы вставить в агента, войдите в него: Enter"
            } else {
                "Press Enter to enter the agent before pasting"
            }
            .into();
            return;
        }
        let Some(id) = self.layout.current().cloned() else {
            return;
        };
        let Some(t) = self.sessions[&id].terminal.clone() else {
            return;
        };
        let Ok(t) = t.lock() else { return };
        match copy::paste(&t, s, forced) {
            Ok(bytes) => self.write(&id, bytes),
            Err(e) => self.status = sentence(e, self.ru),
        }
    }
    pub fn image(&mut self, target: &Target, png: &[u8], wsl: bool) -> std::io::Result<()> {
        if !self.agent
            || !self.valid(target)
            || self.layout.current() != Some(&target.0)
            || !self.sessions[&target.0].local
        {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        use base64::{Engine, engine::general_purpose::STANDARD};
        use serde_json::{Value, json};
        if png.len() > copy::MAX {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut upload = Value::Null;
        let mut chunks = png.chunks(384 * 1024).peekable();
        let mut reply = Value::Null;
        while let Some(bytes) = chunks.next() {
            reply=crate::commands::agents::runtime::request("pty.paste",json!({"id":target.0.key().id,"data":STANDARD.encode(bytes),"upload":upload,"last":chunks.peek().is_none()})).map_err(std::io::Error::other)?;
            upload = reply["upload"].clone();
        }
        let path = copy::quote(
            reply["path"]
                .as_str()
                .ok_or(std::io::ErrorKind::InvalidData)?,
            wsl,
        )?;
        self.paste(&path, true);
        Ok(())
    }
    pub fn recent(&mut self, step: isize) {
        let mut ids = self.order.clone();
        ids.retain(|i| self.live(i));
        let mut seen = std::collections::BTreeSet::new();
        ids.retain(|i| seen.insert(i.clone()));
        ids.sort_by_key(|i| {
            self.layout
                .recent
                .iter()
                .position(|m| m == i)
                .unwrap_or(usize::MAX)
        });
        if ids.is_empty() {
            return;
        }
        let pos = ids.iter().position(|i| Some(i) == self.layout.current());
        let index = pos.map_or(0, |i| {
            (i as isize + step).rem_euclid(ids.len() as isize) as usize
        });
        self.dialog = Some(Dialog::recent(ids, index, self))
    }
    pub fn pause_line(&self) -> String {
        if self.confirm_resume {
            let n = self.paused_pending;
            return match (self.ru, n) {
                (true, 0) => "Возобновить автоматизации? · Enter — да · Esc — отмена".into(),
                (false, 0) => "Resume automations? · Enter — yes · Esc — cancel".into(),
                (true, _) => format!(
                    "Возобновить автоматизации? Пропущенные на паузе запуски не выполнятся: {n} · Enter — да · Esc — отмена"
                ),
                (false, _) => format!(
                    "Resume automations? Runs skipped while paused will not start: {n} · Enter — yes · Esc — cancel"
                ),
            };
        }
        let Some(reason) = &self.paused else {
            return String::new();
        };
        let reason = match (reason.as_str(), self.ru) {
            ("pressure", true) => "высокая нагрузка",
            ("manual", true) => "вручную",
            ("manual", false) => "manual",
            ("low_memory" | "нехватка памяти", true) => "не хватает памяти",
            ("pressure", false) => "high load",
            ("low_memory" | "low memory", false) => "low memory",
            ("unclean" | "unclean_shutdown", true) => "аварийное завершение работы",
            ("unclean" | "unclean_shutdown", false) => "unexpected shutdown",
            (_, true) => "нужна проверка",
            (_, false) => "review required",
        };
        if self.ru {
            format!("Автоматизации на паузе: {reason} · К — возобновить")
        } else {
            format!("Automations paused: {reason} · R — resume")
        }
    }
    pub fn status_line(&self) -> String {
        if self.confirm_resume {
            return self.pause_line();
        }
        if !self.agent
            && !self.layout.rail
            && let Some((_, _, full)) = self
                .layout
                .current()
                .and_then(|id| self.sessions.get(id))
                .and_then(|s| s.consent.as_ref())
        {
            return full.clone();
        }
        if let Some(h) = &self.hints {
            return h.status_line(self.ru);
        }
        if let Some(link_status) = self.link_status_line() {
            return link_status.into();
        }
        if self.agent && self.pass_all {
            return if self.ru {
                "Проброс · F12 — вернуть внешний"
            } else {
                "Pass-through · F12 to unlock"
            }
            .into();
        }
        if !self.agent
            && self.status.is_empty()
            && self
                .layout
                .current()
                .and_then(|id| self.sessions.get(id))
                .is_some_and(|s| s.display.selection.is_some())
        {
            return if self.ru {
                "В — в Карман · Ц — цитировать · С — копировать · Shift+С — как на экране"
            } else {
                "D — Pocket · W — quote · C — copy · Shift+C — as displayed"
            }
            .into();
        }
        let mut segments = vec![self.status.clone()];
        if let Some(msg) = self.settings.limit().notice(self.ru) {
            segments.push(msg);
        }
        if self.used < self.settings.limit().count
            && let Some(w) = self.settings.limit().warning(self.used)
        {
            segments.push(if self.ru {
                w
            } else {
                w.replace("терминалы", "terminals")
            })
        }
        if self.paused.is_some() {
            segments.push(self.pause_line());
        }
        segments.extend(self.notices.clone());
        segments.retain(|s| !s.is_empty());
        segments.join(" · ")
    }
}

#[cfg(test)]
mod tests;

pub(super) fn sentence(error: &str, ru: bool) -> String {
    let (r, e) = match error {
        "text-too-large" => (
            "Текст слишком большой для буфера обмена.",
            "The text is too large for the clipboard.",
        ),
        "source-host-mismatch" => (
            "Изображение можно вставить только на этом компьютере.",
            "You can only paste an image on this computer.",
        ),
        "image_unavailable" => ("Изображение недоступно.", "The image is unavailable."),
        "launch_failed" => (
            "Не удалось запустить терминал.",
            "The terminal could not start.",
        ),
        "cyclic_attach" => (
            "Нельзя подключиться к родительскому терминалу.",
            "Cannot attach to an enclosing terminal.",
        ),
        "pty_missing" | "Terminal unavailable" => (
            "Терминал больше не доступен.",
            "The terminal is no longer available.",
        ),
        "Invalid URL" => (
            "Не удалось открыть ссылку: неверный адрес.",
            "The link has an invalid address.",
        ),
        "Session changed" => (
            "Сеанс изменился, выберите его заново.",
            "The session changed; select it again.",
        ),
        "command_running" => (
            "В терминале выполняется команда.",
            "A command is running in the terminal.",
        ),
        _ => (
            "Не удалось выполнить действие. Проверьте соединение и повторите попытку.",
            "The action failed; check the connection and try again.",
        ),
    };
    if ru { r } else { e }.into()
}
pub(super) fn tree_label(path: &std::path::Path) -> String {
    if path.is_absolute() {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        path.display().to_string()
    }
}
