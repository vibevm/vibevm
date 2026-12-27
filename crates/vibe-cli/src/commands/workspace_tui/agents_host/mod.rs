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
    collections::{BTreeMap, BTreeSet},
    io::Write,
    sync::{Arc, Mutex},
    time::Instant,
};
use vibe_agents::{
    AttentionState, PaneOwner, StatusEngine, Tier1Agent, WorkspaceRef,
    runtime::lifecycle::*,
    sets::SetMember as Id,
    state_api::store::{Error, Profile},
    transfer::{
        Fragment, KarmanEntry, Provenance,
        presets::{Origin as WireOrigin, Preset as WirePreset},
    },
};
pub(super) mod effects;
mod preferences;
#[cfg(test)]
pub(super) use preferences::Preferences;
mod reopen;
pub(super) struct Host {
    pub quit: bool,
    saved: reopen::Saved,
    client: String,
    en: bool,
    attached: BTreeSet<String>,

    prefs: preferences::Preferences,
    limit_synced: bool,
    pocket_open: bool,
    pocket_synced: Vec<String>,
    presets_synced: BTreeMap<(WireOrigin, char), WirePreset>,
    last_human: BTreeMap<String, Instant>,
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
    fn sync_power(&self, st: &super::agents_stage::Stage) {
        let _ = request(
            "power.reconcile",
            json!({"mode":st.settings.awake,"display":st.settings.screen,"en":self.en}),
        );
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
        let mut host = Self {
            quit: false,
            saved: Default::default(),
            client: format!("local-{}", std::process::id()),
            en,
            attached: Default::default(),
            prefs,
            limit_synced,
            pocket_open: false,
            pocket_synced: Vec::new(),
            presets_synced: BTreeMap::new(),
            last_human: BTreeMap::new(),
        };
        if !app.is_selector() {
            host.sync_power(&app.roster.pult.stage);
            let _ = host.sync_karman(&mut app.roster.pult.stage);
            host.sync_presets(&mut app.roster.pult.stage, true);
        }
        Ok(host)
    }
    pub(super) fn karman_list() -> Result<Vec<KarmanEntry>> {
        Self::pages(|offset| request("karman.list", json!({"offset":offset})))
    }
    fn pages(mut fetch: impl FnMut(usize) -> Result<Value>) -> Result<Vec<KarmanEntry>> {
        let mut out = Vec::new();
        let mut ids = BTreeSet::new();
        let mut total = None;
        for _ in 0..64 {
            let offset = out.len();
            let v = fetch(offset)?;
            let count = serde_json::from_value::<usize>(v["total"].clone())?;
            ensure!(
                *total.get_or_insert(count) == count,
                "pocket changed during sync"
            );
            let rows = v["items"]
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("missing pocket items"))?;
            for row in rows {
                let id = serde_json::from_value::<String>(row["id"].clone())?;
                ensure!(
                    !id.is_empty() && ids.insert(id.clone()) && row["index"] == out.len(),
                    "invalid pocket page"
                );
                let text = row["text"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("missing pocket text"))?;
                let source = serde_json::from_value(row["provenance"].clone())?;
                out.push(KarmanEntry {
                    id,
                    fragment: Fragment::output(text, None, source),
                });
            }
            ensure!(
                v["next_offset"] == out.len() && out.len() <= count,
                "invalid offset"
            );
            if v["overflow"] == false && out.len() == count {
                return Ok(out);
            }
            ensure!(
                v["overflow"] == true && out.len() > offset && out.len() < count,
                "incomplete pocket"
            );
        }
        anyhow::bail!("too many pocket pages")
    }
    pub(super) fn karman_push(f: &Fragment) -> Result<bool> {
        let v = request(
            "karman.push",
            json!({"text": f.text, "provenance": f.provenance, "secret": f.secret}),
        )?;
        Ok(v["saved"] == true)
    }
    pub(super) fn karman_delete(id: &str) -> Result<bool> {
        let v = request("karman.delete", json!({"id": id}))?;
        Ok(v["removed"] == true)
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn karman_pin(
        &mut self,
        st: &mut super::agents_stage::Stage,
        index: usize,
        preset: &WirePreset,
    ) -> Result<WirePreset> {
        let entry = st
            .pocket
            .entries()
            .get(index)
            .ok_or_else(|| anyhow::anyhow!("missing entry"))?;
        let v = request("karman.pin", json!({"id": entry.id, "preset": preset}))?;
        let saved: WirePreset = serde_json::from_value(v)?;
        self.presets_synced
            .insert((saved.origin, saved.slot), saved.clone());
        st.slots
            .insert(saved.slot, preferences::from_wire_preset(saved.clone()));
        Ok(saved)
    }
    pub(super) fn push_to_pocket(
        &mut self,
        st: &mut super::agents_stage::Stage,
        f: Fragment,
    ) -> bool {
        if f.secret {
            return false;
        }
        let saved = Self::karman_push(&f).unwrap_or(false);
        if saved {
            self.sync_karman(st);
        }
        saved
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn delete_from_pocket(
        &mut self,
        st: &mut super::agents_stage::Stage,
        index: usize,
    ) -> bool {
        let Some(e) = st.pocket.entries().get(index) else {
            return false;
        };
        let removed = Self::karman_delete(&e.id).unwrap_or(false);
        if removed {
            self.sync_karman(st);
        }
        removed
    }
    pub(super) fn sync_karman(&mut self, st: &mut super::agents_stage::Stage) -> Vec<Fragment> {
        let Ok(remote) = Self::karman_list() else {
            return Vec::new();
        };
        let daemon_added = remote
            .iter()
            .filter(|e| !self.pocket_synced.contains(&e.id))
            .map(|e| e.fragment.clone())
            .collect();
        let changed = !remote
            .iter()
            .map(|e| (&e.id, &e.fragment.text, &e.fragment.provenance))
            .eq(st
                .pocket
                .entries()
                .iter()
                .map(|e| (&e.id, &e.fragment.text, &e.fragment.provenance)));
        self.pocket_synced = remote.iter().map(|e| e.id.clone()).collect();
        if changed {
            st.pocket = vibe_agents::transfer::KarmanStore::projection(remote);
        }
        if changed
            && st.dialog.as_ref().is_some_and(|d| {
                matches!(d.title.as_str(), "Карман · Недавние" | "Pocket · Recent")
            })
        {
            let status = st.status.clone();
            st.action("pocket", None);
            if st.status.is_empty() {
                st.status = status;
            }
        }
        daemon_added
    }
    pub(super) fn sync_presets(&mut self, st: &mut super::agents_stage::Stage, bootstrap: bool) {
        let Ok(list_val) = request("presets.list", json!({})) else {
            return;
        };
        let Ok(remote_list) = serde_json::from_value::<Vec<WirePreset>>(list_val) else {
            return;
        };
        let mut remote_map: BTreeMap<_, _> = remote_list
            .into_iter()
            .map(|p| ((p.origin, p.slot), p))
            .collect();
        if bootstrap {
            for p in st.slots.values() {
                let wire = preferences::to_wire_preset(p);
                let key = (wire.origin, wire.slot);
                if !remote_map.contains_key(&key)
                    && let Ok(v) = request("presets.upsert", json!({"preset": wire}))
                    && let Ok(saved) = serde_json::from_value::<WirePreset>(v)
                {
                    remote_map.insert((saved.origin, saved.slot), saved);
                }
            }
        } else {
            for p in st.slots.values() {
                let wire = preferences::to_wire_preset(p);
                let key = (wire.origin, wire.slot);
                if self.presets_synced.get(&key) != Some(&wire)
                    && remote_map.get(&key) != Some(&wire)
                    && let Ok(v) = request("presets.upsert", json!({"preset": wire}))
                    && let Ok(saved) = serde_json::from_value::<WirePreset>(v)
                {
                    remote_map.insert((saved.origin, saved.slot), saved);
                }
            }
            let mut prev_winners: BTreeMap<char, WireOrigin> = BTreeMap::new();
            for &(origin, slot) in self.presets_synced.keys() {
                prev_winners
                    .entry(slot)
                    .and_modify(|cur| *cur = (*cur).max(origin))
                    .or_insert(origin);
            }
            for (slot, origin) in prev_winners {
                if !st.slots.contains_key(&slot)
                    && request("presets.delete", json!({"origin": origin, "slot": slot})).is_ok()
                {
                    remote_map.remove(&(origin, slot));
                }
            }
            for (&(origin, slot), prev) in &self.presets_synced {
                if !remote_map.contains_key(&(origin, slot))
                    && st
                        .slots
                        .get(&slot)
                        .is_some_and(|cur| &preferences::to_wire_preset(cur) == prev)
                {
                    st.slots.remove(&slot);
                }
            }
        }
        for (&(origin, slot), wire) in &remote_map {
            let should_apply = match st.slots.get(&slot) {
                None => true,
                Some(existing) => {
                    let cur = preferences::to_wire_preset(existing);
                    origin >= cur.origin && &cur != wire
                }
            };
            if should_apply {
                st.slots
                    .insert(slot, preferences::from_wire_preset(wire.clone()));
            }
        }
        self.presets_synced = remote_map;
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
}
mod apply;
mod sync;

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
