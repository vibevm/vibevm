#![deny(unsafe_code)]
use super::{
    EditorPosition, NavIntent, Screen, UiLang, WorkspaceApp,
    agents_stage::{
        Request, Session, Target, links,
        recovery::{Decision, Recovery},
    },
    files_bridge,
};
use crate::commands::agents::runtime::{ensure_running, request, root};
use anyhow::{Result, ensure};
use ratatui_core::terminal::Terminal;
use ratatui_crossterm::{
    CrosstermBackend,
    crossterm::event::{self, Event, KeyEventKind},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::Write,
    sync::{Arc, Mutex},
};
use vibe_agents::{
    AttentionState, PaneOwner, StatusEngine, Tier1Agent, WorkspaceRef,
    runtime::lifecycle::*,
    sets::SetMember as Id,
    state_api::store::{Error, Profile},
};
mod preferences;
mod reopen;
pub(super) struct Host {
    pub quit: bool,
    saved: reopen::Saved,
    client: String,
    en: bool,
    attached: BTreeSet<String>,

    prefs: preferences::Preferences,
    limit_synced: bool,
}
impl Host {
    pub fn start<W: Write>(
        terminal: &mut Terminal<CrosstermBackend<W>>,
        app: &mut WorkspaceApp,
    ) -> Result<Option<Self>> {
        let en = !matches!(app.lang, UiLang::Ru);
        if !app.is_selector() && request("service.health", json!({})).is_err() {
            match Profile::open(&root()?, "local") {
                Ok(_) => (),
                Err(Error::Recovery(plan)) => {
                    let mut r = Recovery::new(plan);
                    let mut inspection: Option<Vec<String>> = None;
                    loop {
                        terminal.draw(|frame| {
                            let a = frame.area();
                            let buf = frame.buffer_mut();
                            let title = if en {
                                "Profile recovery"
                            } else {
                                "Восстановление профиля"
                            };
                            buf.set_stringn(0, 0, title, a.width as usize, app.theme.text());
                            let rows = inspection.as_ref().unwrap_or(&r.localized(!en)).clone();
                            for (i, line) in rows
                                .iter()
                                .take(a.height.saturating_sub(2) as usize)
                                .enumerate()
                            {
                                buf.set_stringn(
                                    0,
                                    i as u16 + 1,
                                    super::agents_bridge::display_text(&format!("{} {line}", if i == r.index { ">" } else { " " }),app.theme.tier()==crate::commands::tree::tui::theme::Tier::T0,app.lang),
                                    a.width as usize,
                                    app.theme.text(),
                                );
                            }
                            if !a.is_empty(){let hint=if inspection.is_some(){app.lang.tr(" Esc Back"," Esc Назад")}else{app.lang.tr(" Up/Down Select   Enter Confirm   C Copy command   Esc Exit"," Вверх/Вниз Выбор   Enter Подтвердить   C Копировать команду   Esc Выйти")};buf.set_stringn(0,a.bottom()-1,format!("{hint:<width$}",width=a.width as usize),a.width as usize,app.theme.status_bar());}
                        })?;
                        let Event::Key(k) = event::read()? else {
                            continue;
                        };
                        if k.kind != KeyEventKind::Press {
                            continue;
                        }
                        if inspection.is_some() {
                            if k.code == event::KeyCode::Esc {
                                return Ok(None);
                            }
                            continue;
                        }
                        match r.key(k.code) {
                            Decision::Stay => (),
                            Decision::Exit => return Ok(None),
                            Decision::Copy(text) => {
                                let _ =
                                    arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
                            }
                            Decision::Open {
                                snapshot,
                                read_only,
                            } => {
                                if !read_only {
                                    break;
                                }
                                let mut lines = vec![if en {
                                    "Read only · Esc".into()
                                } else {
                                    "Только чтение · Esc".into()
                                }];
                                lines.extend(snapshot.sections.keys().cloned());
                                inspection = Some(lines);
                            }
                        }
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        app.roster.pult.stage.settings_resume = RESUMABLE
            .iter()
            .map(|a| a.display_name().to_owned())
            .collect();
        Self::connect(app, en).map(Some)
    }
    pub(super) fn connect(app: &mut WorkspaceApp, en: bool) -> Result<Self> {
        let prefs = preferences::Preferences::open(app)?;
        app.roster.pult.stage.settings.normalize();
        let limit_synced = !app.is_selector()
            && request(
                "vibe.limit.set",
                json!({"count":app.roster.pult.stage.settings.limit}),
            )
            .is_ok();
        Ok(Self {
            quit: false,
            saved: Default::default(),
            client: format!("local-{}", std::process::id()),
            en,
            attached: Default::default(),
            prefs,
            limit_synced,
        })
    }
    pub fn detach(&mut self) {
        for id in std::mem::take(&mut self.attached) {
            let _ = request("pty.detach", json!({"id":id,"client":self.client}));
        }
    }
    pub fn summary(&self) {
        if let Ok(rows) = request("pty.roster", json!({}))
            && let Some(list) = rows.as_array()
            && let Some(line) = plain_exit(
                list.iter().filter(|v| v["kind"] == "agent").count(),
                self.en,
            )
        {
            println!("{line}");
        }
    }
    fn register(app: &mut WorkspaceApp, v: &Value) -> Option<Id> {
        let key = v["id"].as_str()?;
        let mut engine = StatusEngine::default();
        let provider = Tier1Agent::ALL
            .into_iter()
            .find(|a| v["provider"] == a.slug());
        let cwd = v["cwd"].as_str()?.to_owned();
        engine.register(
            PaneOwner {
                id: key.into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: cwd.clone(),
                },
                provider,
                pid: None,
                session_id: None,
                launch_token: key.into(),
                structured: false,
                local: true,
            },
            v["startedAt"]
                .as_u64()
                .filter(|s| *s > 0)
                .and_then(|s| s.checked_mul(1000))
                .unwrap_or_else(|| {
                    std::time::UNIX_EPOCH
                        .elapsed()
                        .unwrap_or_default()
                        .as_millis() as u64
                }),
        );
        let mut row = engine.snapshot().rows.pop()?;
        row.resume_kept = false;
        row.attention_state = AttentionState::Working;
        let id = Id::agent(&row);
        let st = &mut app.roster.pult.stage;
        let s = st.sessions.entry(id.clone()).or_insert_with(|| Session {
            hosted: true,
            local: true,
            shell: v["kind"] == "shell",
            generation: key.into(),
            provider,
            root: cwd.clone().into(),
            cwd: cwd.into(),
            interrupt: if v["provider"] == "claude" {
                vec![27]
            } else {
                vec![3]
            },
            ..Default::default()
        });
        if !s.hosted {
            return None;
        }
        s.title = v["name"]
            .as_str()
            .filter(|n| !n.is_empty() && *n != key)
            .or_else(|| v["provider"].as_str())
            .unwrap_or("—")
            .into();
        if s.shell && s.title == "shell" {
            s.title = if cfg!(windows) { "cmd" } else { "sh" }.into();
        }
        s.sleeping = v["sleeping"] == true;
        s.new = !s.sleeping && v["badge"].is_string();
        if !app.roster.snapshot.rows.iter().any(|r| Id::agent(r) == id) {
            app.roster.snapshot.rows.push(row);
        }
        Some(id)
    }
    pub fn refresh(&mut self, app: &mut WorkspaceApp) -> bool {
        if app.is_selector() {
            return false;
        }
        let visible = app.active == Screen::Agents && !app.roster.inbox_active;
        let st = &mut app.roster.pult.stage;
        st.notices = self.prefs.messages();
        if !self.limit_synced
            && request("vibe.limit.set", json!({"count": st.settings.limit})).is_ok()
        {
            self.limit_synced = true;
        }
        let Ok(status) = request("service.health", json!({})) else {
            self.limit_synced = false;
            return false;
        };
        use vibe_agents::daemon::admission::{LIMIT_ENV, Limit};
        if let Some(n) = status["ceiling"].as_u64() {
            let source = match status["source"].as_str() {
                Some("default-invalid") => "default-invalid",
                Some(LIMIT_ENV) => LIMIT_ENV,
                _ => "settings",
            };
            st.settings.effective = Some(Limit {
                count: n as usize,
                source,
                editable: source != LIMIT_ENV,
            });
            if source != LIMIT_ENV {
                st.settings.limit = n as usize;
            }
        }
        if status["declined"] == true {
            st.notices.push(
                if self.en {
                    "Previous daemon version · sessions are safe · update after they finish"
                } else {
                    vibe_agents::daemon::service::DECLINED
                }
                .into(),
            );
        }
        st.used = status["count"].as_u64().unwrap_or(0) as usize;
        st.paused = status["paused"].as_str().map(String::from);
        if let Some(msg) = status["notice"].as_str() {
            st.notices.push(msg.into());
        }
        let settings = &st.settings;
        if !cfg!(windows)
            && let Ok(v) = request(
                "power.reconcile",
                json!({"mode":settings.awake,"display":settings.screen,"en":self.en}),
            )
            && let Some(b) = v["badge"].as_str()
        {
            st.notices.push(b.into());
        }
        let Ok(Value::Array(rows)) = request("pty.roster", json!({"roster":visible,"en":self.en}))
        else {
            return false;
        };
        let live: BTreeSet<_> = rows.iter().filter_map(|v| Self::register(app, v)).collect();
        let st = &mut app.roster.pult.stage;
        for row in &mut app.roster.snapshot.rows {
            let id = Id::agent(row);
            if let Some(s) = st.sessions.get_mut(&id)
                && s.hosted
                && !live.contains(&id)
            {
                s.ended = true;
                mark_ended(row);
            }
        }
        st.sync(&app.roster.snapshot.rows);
        self.saved.restore(st, &live);
        let mut keep = BTreeSet::new();
        if visible {
            for id in st.layout.view.slots.values().filter(|id| live.contains(id)) {
                let key = &id.key().id;
                keep.insert(key.clone());
                if let Ok(v) = request(
                    "vibe.pty.bind",
                    json!({"id":key,"frame":true,"client":self.client,"light":app.theme.is_light()}),
                ) && let Some(frame) = v["frame"].as_str()
                {
                    let s = st.sessions.get_mut(id).unwrap();
                    s.running = v["process"].as_str().map(String::from);
                    s.display.images =
                        serde_json::from_value::<(u16, i32, u32, u32)>(v["image"].clone())
                            .ok()
                            .into_iter()
                            .collect();
                    s.display.cropped = v["cropped"] == true;
                    let mut term = vibe_agents::term::Terminal::new(
                        v["cols"].as_u64().unwrap_or(80) as usize,
                        v["rows"].as_u64().unwrap_or(24) as usize,
                        st.settings.scrollback,
                    );
                    term.set_light_theme(app.theme.is_light());
                    term.replay(frame.as_bytes());
                    if let Ok(rows) = serde_json::from_value(v["history"].clone()) {
                        term.restore_history(rows, st.settings.scrollback);
                    }
                    if let Ok(flags) = serde_json::from_value::<Vec<bool>>(v["wrapped"].clone()) {
                        term.restore_wraps(&flags);
                    }
                    s.display.scroll = s.display.scroll.min(term.grid().history.len());
                    s.terminal = Some(Arc::new(Mutex::new(term)));
                }
            }
        }
        for id in self.attached.difference(&keep) {
            let _ = request("pty.detach", json!({"client":self.client,"id":id}));
        }
        self.attached = keep;
        visible || st.paused.is_some()
    }
    pub fn drain(&mut self, app: &mut WorkspaceApp) -> bool {
        let mut changed = false;
        while let Some(r) = app.roster.pult.stage.requests.pop_front() {
            changed = true;
            if let Err(e) = self.apply(app, r) {
                app.roster.pult.stage.status =
                    super::agents_stage::sentence(&e.to_string(), !self.en);
            }
        }
        self.saved.save(&app.roster.pult.stage);
        changed
    }
    fn apply(&mut self, app: &mut WorkspaceApp, r: Request) -> Result<()> {
        let st = &mut app.roster.pult.stage;
        let checked = |t: &Target| -> Result<String> {
            ensure!(
                st.valid(t) && st.sessions[&t.0].hosted,
                "Terminal unavailable"
            );
            Ok(t.0.key().id.clone())
        };
        match r {
            Request::Acknowledge(t) => {
                request("pty.ack", json!({"id":checked(&t)?}))?;
            }
            Request::Attach(t) => {
                checked(&t)?;
                st.sizes.remove(&t.0);
                self.refresh(app);
            }
            Request::Refresh => {
                self.refresh(app);
            }
            Request::Write(t, chunks) => {
                let id = checked(&t)?;
                let rect = st.sizes.get(&t.0).copied().unwrap_or(st.layout.area);
                for chunk in chunks {
                    let text = String::from_utf8(chunk)?;
                    let result = request(
                        "pty.send",
                        json!({"client":self.client,"id":id,"cols":rect.width,"rows":rect.height,"text":text}),
                    )?;
                    ensure!(result["written"] == text.len(), "Incomplete terminal write");
                }
            }
            Request::TakeSize(t, rect) => {
                let id = checked(&t)?;
                request(
                    "pty.geometry",
                    json!({"client":self.client,"id":id,"action":"take","cols":rect.width,"rows":rect.height}),
                )?;
                self.attached.insert(id);
            }
            Request::Stop(t) => {
                let id = checked(&t)?;
                let s = &st.sessions[&t.0];
                let idle = s.shell && st.settings.guard && s.running.is_none();
                request(
                    "pty.terminate",
                    json!({"ids":[id],"confirmed":true,"only_when_idle":idle}),
                )?;
                self.refresh(app);
            }
            Request::Rename(t, name) => {
                request("vibe.pty.label", json!({"id":checked(&t)?,"name":name}))?;
            }
            Request::Shell(t, slot) => {
                ensure!(st.target(&t.0) == t, "Session changed");
                let cwd = st
                    .sessions
                    .get(&t.0)
                    .map(|s| &s.cwd)
                    .filter(|p| p.is_dir())
                    .unwrap_or(&app.root);
                let shell = match st.settings.shell.as_str() {
                    "" | "default" => "shell",
                    other => other,
                };
                ensure_running()?;
                let v = request(
                    "pty.open",
                    json!({"provider":shell,"client":self.client,"cwd":cwd}),
                )?;
                ensure!(v["refused"] != true, "{}", v["message"]);
                if let Some(id) = Self::register(app, &v) {
                    let st = &mut app.roster.pult.stage;
                    st.sync(&app.roster.snapshot.rows);
                    st.place(id, slot, false);
                }
            }
            Request::Batch(targets, restart) => {
                let ids = targets.iter().map(checked).collect::<Result<Vec<_>>>()?;
                st.status = reopen::batch(ids, restart, self.en)?;
                self.refresh(app);
            }
            Request::Quit(targets) => {
                let ids: Vec<_> = targets.iter().map(checked).collect::<Result<_>>()?;
                if !ids.is_empty() {
                    request("pty.terminate", json!({"ids":ids,"confirmed":true}))?;
                }
                self.quit = true;
            }
            Request::ResumeAutomation => {
                request("automation.resume", json!({}))?;
                st.paused = None;
            }
            Request::SaveSettings => {
                self.prefs.save(&st.settings)?;
                self.limit_synced =
                    request("vibe.limit.set", json!({"count": st.settings.limit})).is_ok();
            }
            Request::Navigate(links::Target::Editor {
                path,
                line,
                column,
                return_slot,
            }) => {
                open_link(app, path, line, column, return_slot);
            }
            Request::Navigate(links::Target::Browser(url)) => {
                ensure!(
                    url.starts_with("https://")
                        || url.starts_with("http://")
                        || links::valid_mail(&url),
                    "Invalid URL"
                );
                let opener = if cfg!(windows) {
                    "explorer.exe"
                } else if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                std::process::Command::new(opener).arg(url).spawn()?;
            }
            Request::Wake(t) => {
                ensure!(
                    st.target(&t.0) == t
                        && st
                            .sessions
                            .get(&t.0)
                            .is_some_and(|s| s.hosted && s.sleeping),
                    "Terminal unavailable"
                );
                request("pty.wake", json!({"id":t.0.key().id}))?;
                st.sessions.get_mut(&t.0).unwrap().sleeping = false;
                st.place(t.0, st.layout.view.focus, true);
            }
            Request::Restart(t, resume) => {
                ensure!(
                    !resume
                        && st.target(&t.0) == t
                        && st.sessions.get(&t.0).is_some_and(|s| s.hosted && s.local),
                    "Session changed"
                );
                let slot = st.layout.view.focus;
                let row = request(
                    "pty.restart",
                    json!({"id":t.0.key().id,"confirmed":true,"client":self.client}),
                )?;
                ensure!(row["id"].is_string(), "launch_failed");
                if let Some(id) = Self::register(app, &row) {
                    let st = &mut app.roster.pult.stage;
                    st.sync(&app.roster.snapshot.rows);
                    st.place(id, slot, false);
                }
            }
            Request::Sleep(_) => {
                anyhow::bail!("Verified resume locator unavailable")
            }
            Request::OpenImage(t, x, y) => {
                request("pty.image", json!({"id":checked(&t)?,"x":x,"y":y}))?;
            }
            Request::Recovery(_) => anyhow::bail!("Profile already open"),
        }
        Ok(())
    }
}

pub(super) fn open_link(
    app: &mut WorkspaceApp,
    path: std::path::PathBuf,
    line: usize,
    column: usize,
    slot: u32,
) {
    let frame = app.capture_current_return_frame(super::return_stack::NavReturnReason::Pane(slot));
    app.roster.pult.stage.agent = false;
    app.roster.pult.stage.status.clear();
    if app.navigate(Screen::Files, NavIntent::SingleFiles(path.clone())) {
        let line = line.saturating_sub(1);
        let _ = app.open_at(
            files_bridge::Origin::Files,
            path,
            Some(EditorPosition {
                line,
                col: column.saturating_sub(1),
                scroll_top: line.saturating_sub(5),
                ..Default::default()
            }),
        );
        if app.file_edit_open() {
            if app
                .return_stack
                .peek()
                .is_some_and(|f| f.reason == super::return_stack::NavReturnReason::OpenInFiles)
            {
                app.pop_return_frame();
            }
            app.push_return_frame(frame);
        }
    }
}

#[test]
fn reopened_roster_uses_launch_time_without_a_client_clock() {
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    for (id, started) in [("recent", Some(now - 10)), ("legacy", None)] {
        let row = json!({"id":id,"cwd":"main","provider":"sh","startedAt":started});
        Host::register(&mut app, &row).unwrap();
        let ms = app.roster.snapshot.rows.last().unwrap().state_started_ms;
        assert!((now * 1000).saturating_sub(ms) < 60_000);
        if let Some(started) = started {
            assert_eq!(ms, started * 1000);
        }
    }
}
fn mark_ended(row: &mut vibe_agents::AgentStatusRecord) {
    row.ended = true;
    row.attention_state = vibe_agents::status::derive_attention(row);
}
#[test]
fn stopped_row() {
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    let id = Host::register(&mut app, &json!({"id":"a","cwd":"main","name":"Build"})).unwrap();
    let row = &mut app.roster.snapshot.rows[0];
    mark_ended(row);
    assert_eq!(row.attention_state, AttentionState::Exited);
    assert!(!row.resume_kept);
    let st = &mut app.roster.pult.stage;
    st.sync(&app.roster.snapshot.rows);
    st.exit_card(&id);
    let d = st.dialog.as_ref().unwrap();
    assert_eq!(d.title, "Build");
    assert_eq!(d.rows.len(), 1);
}
