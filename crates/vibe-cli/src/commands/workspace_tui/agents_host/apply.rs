#![deny(unsafe_code)]
use super::*;
impl Host {
    pub fn drain(&mut self, app: &mut WorkspaceApp) -> bool {
        let mut changed = false;
        while let Some(r) = app.roster.pult.stage.requests.pop_front() {
            changed = true;
            if let Err(e) = self.apply(app, r) {
                app.roster.pult.stage.status =
                    super::super::agents_stage::sentence(&e.to_string(), !self.en);
            }
        }
        let pocket_open =
            app.roster.pult.stage.dialog.as_ref().is_some_and(|d| {
                matches!(d.title.as_str(), "Карман · Недавние" | "Pocket · Recent")
            });
        if !app.is_selector() && pocket_open && !self.pocket_open {
            let _ = self.sync_karman(&mut app.roster.pult.stage);
            changed = true;
        }
        self.pocket_open = pocket_open;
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
            Request::Delivery(t, method, mut data) => {
                let id = checked(&t)?;
                data["id"] = json!(id);
                let session = &st.sessions[&t.0];
                let provider = session.provider.map(|p| p.slug()).unwrap_or("shell");
                data["settleMs"] = json!(
                    st.settings
                        .settle
                        .get(provider)
                        .or_else(|| st.settings.settle.get("default"))
                );
                let state = session.attention.unwrap_or(AttentionState::Unknown);
                if state != AttentionState::Unknown || data["confirm"] != true {
                    data["state"] = json!(state);
                }

                let result = request(method, data)?;
                let s = st.sessions.get_mut(&t.0).unwrap();
                s.delivery_pending = result["pendingTurn"] == true;
                s.queue = result["queue"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r["text"].as_str().map(String::from))
                    .collect();
                s.delivery_notice = serde_json::from_value::<vibe_agents::delivery::Receipt>(
                    result["receipt"].clone(),
                )
                .ok()
                .and_then(|r| r.notice(!self.en))
                .unwrap_or_default()
                .into();
                st.status = s.delivery_notice.clone();
            }
            Request::Acknowledge(t) => {
                request("pty.ack", json!({"id":checked(&t)?}))?;
            }
            Request::Attach(t) => {
                request("pty.ack", json!({"id":checked(&t)?}))?;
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
                        json!({"human":true,"client":self.client,"id":id,"cols":rect.width,"rows":rect.height,"text":text}),
                    )?;
                    ensure!(result["written"] == text.len(), "Incomplete terminal write");
                }
                self.last_human.insert(id, Instant::now());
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
                ensure_running()?;
                let mut launch =
                    effects::shell(&st.settings, &self.client, cwd, cfg!(windows), || {
                        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                            .any(|p| p.is_absolute() && p.join("pwsh.exe").is_file())
                    });
                if launch["provider"] == "claude"
                    && let Some(overlay) = st.settings.claude_theme_overlay(app.theme.is_light())
                    && let Some(args) = launch["args"].as_array_mut()
                {
                    args.extend([json!("--settings"), json!(overlay.to_string())]);
                }
                let v = request("pty.open", launch)?;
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
            Request::PauseAutomation(reason) => {
                let result = request("automation.pause", json!({"reason":reason}))?;
                st.paused = result["paused"].as_str().map(String::from);
                st.paused_pending = result["pending"].as_u64().unwrap_or_default() as usize;
            }
            Request::ResumeAutomation => {
                request("automation.resume", json!({}))?;
                st.paused = None;
                st.paused_pending = 0;
            }
            Request::Pin(id, preset) => {
                let i = st
                    .pocket
                    .entries()
                    .iter()
                    .position(|e| e.id == id)
                    .ok_or_else(|| anyhow::anyhow!("Missing fragment"))?;
                self.karman_pin(st, i, &preferences::to_wire_preset(&preset))?;
                st.status = app.lang.tr("Pinned", "Закреплено").into();
            }
            Request::SaveSettings => {
                self.prefs.save(&st.settings)?;
                self.sync_power(st);
                self.limit_synced =
                    request("vibe.limit.set", json!({"count": st.settings.limit})).is_ok();
                let _ = self.sync_karman(st);
                self.sync_presets(st, false);
            }
            Request::Reveal(path) => {
                let parent = path
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("Missing directory"))?
                    .to_owned();
                if app.navigate(Screen::Files, NavIntent::SingleFiles(parent)) {
                    app.files.focus_path_on_load(path);
                }
            }
            Request::LineHistory(root, path, line) => {
                use vibe_wt::git_client::blame::{BlameOptions, blame};
                let relative = path.strip_prefix(&root)?;
                let report = blame(
                    &root,
                    relative,
                    &Default::default(),
                    &BlameOptions {
                        line_range: Some((line, line)),
                        ..Default::default()
                    },
                )
                .map_err(anyhow::Error::msg)?;
                if let Some(hit) = report.lines.first()
                    && app.navigate(Screen::Log, NavIntent::Plain)
                {
                    app.log.jump_blame(root, hit.oid.clone());
                }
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn daemon_karman_and_presets_sync_end_to_end() -> Result<()> {
        isolated("daemon_karman_and_presets_sync_end_to_end", |home| {
            let mut app = WorkspaceApp::new(Screen::Agents, None, home.join("p"), None, false);
            app.lang = UiLang::Ru;
            let mut host = Host::connect(&mut app, false)?;
            let row = request(
                "pty.open",
                json!({"provider":"shell","client":"test","cwd":home.join("p"),"name":"worker-pane"}),
            )?;
            let id = Host::register(&mut app, &row).unwrap();
            let focus = app.roster.pult.stage.layout.view.focus;
            app.roster.pult.stage.sync(&app.roster.snapshot.rows);
            app.roster.pult.stage.place(id, focus, false);
            host.drain(&mut app);

            assert!(host.push_to_pocket(
                &mut app.roster.pult.stage,
                Fragment::output(
                    "cargo check --workspace",
                    None,
                    Provenance {
                        terminal_title: Some("Личная копия".into()),
                        ..Default::default()
                    },
                ),
            ));
            assert_eq!(Host::karman_list()?.len(), 1);

            let pinned = host.karman_pin(
                &mut app.roster.pult.stage,
                0,
                &WirePreset {
                    slot: 'q',
                    id: "pin-check".into(),
                    label: "Check".into(),
                    text: "placeholder".into(),
                    kind: vibe_agents::transfer::presets::Kind::AgentPrompt,
                    scope: vibe_agents::transfer::presets::Scope::Global,
                    enter: false,
                    origin: WireOrigin::User,
                },
            )?;
            assert_eq!(
                app.roster.pult.stage.slots[&pinned.slot].text,
                "cargo check --workspace"
            );

            request(
                "karman.push",
                json!({
                    "text": "daemon rescued prompt",
                    "provenance": {"agent_id": "s1", "terminal_title": "worker-pane"},
                    "secret": false
                }),
            )?;
            app.roster.pult.stage.ru = true;
            app.roster.pult.stage.action("pocket", None);
            assert!(host.drain(&mut app));
            let rows = &app.roster.pult.stage.dialog.as_ref().unwrap().rows;
            assert!(
                rows.iter()
                    .any(|(label, _)| label.contains("daemon rescued prompt"))
            );

            assert!(host.delete_from_pocket(&mut app.roster.pult.stage, 0));
            assert_eq!(Host::karman_list()?.len(), 1);
            Ok(())
        })
    }
    #[test]
    fn paged_karman_sync_preserves_all_ids_and_persisted_bytes() -> Result<()> {
        isolated(
            "paged_karman_sync_preserves_all_ids_and_persisted_bytes",
            |home| {
                let mut app = WorkspaceApp::new(Screen::Agents, None, home.join("p"), None, false);
                let mut host = Host::connect(&mut app, false)?;
                let mut expected = Vec::new();
                for i in 0..8 {
                    let text = i.to_string().repeat(70 * 1024);
                    let pushed = request("karman.push", json!({"text":text}))?;
                    expected.push((pushed["id"].clone(), text));
                }
                let file = crate::commands::agents::state_dir()?.join("karman.json");
                let before = fs::read(&file)?;
                let first = request("karman.list", json!({}))?;
                assert_eq!(first["overflow"], true);
                assert!(
                    Host::pages(|offset| {
                        ensure!(offset == 0, "lost connection");
                        Ok(first.clone())
                    })
                    .is_err()
                );
                assert_eq!(fs::read(&file)?, before);
                let stage = &mut app.roster.pult.stage;
                assert_eq!(host.sync_karman(stage).len(), 8);
                assert_eq!(stage.pocket.entries().len(), 8);
                for (entry, (id, text)) in stage
                    .pocket
                    .entries()
                    .iter()
                    .zip(expected.into_iter().rev())
                {
                    assert_eq!(entry.id, id);
                    assert_eq!(entry.fragment.text, text);
                }
                assert_eq!(Host::karman_list()?.len(), 8);
                assert_eq!(fs::read(&file)?, before);
                Ok(())
            },
        )
    }
    pub(in super::super) fn isolated(
        name: &str,
        run: impl FnOnce(PathBuf) -> Result<()>,
    ) -> Result<()> {
        if std::env::var_os("VIBE_KARMAN_SYNC_CHILD").is_none() {
            let tmp = tempfile::tempdir()?;
            let home = tmp.path();
            let state = home.join("s");
            let settings = home.join("v");
            let project = home.join("p");
            for dir in [&state, &settings, &project] {
                fs::create_dir_all(dir)?;
            }
            let status = std::process::Command::new(std::env::current_exe()?)
                .args([name, "--nocapture"])
                .env("VIBE_KARMAN_SYNC_CHILD", home)
                .env("VIBE_AGENTS_STATE_DIR", &state)
                .env("VIBE_SETTINGS", &settings)
                .env("HOME", home)
                .env("USERPROFILE", home)
                .status()?;
            ensure!(status.success(), "isolated daemon karman sync child failed");
            return Ok(());
        }
        let home = PathBuf::from(std::env::var_os("VIBE_KARMAN_SYNC_CHILD").unwrap());
        let dir = root()?;
        let daemon_dir = dir.clone();
        let daemon = thread::spawn(move || vibe_agents::runtime::local::serve(&daemon_dir, None));
        let start = Instant::now();
        while request("service.health", json!({})).is_err() {
            if daemon.is_finished() {
                daemon.join().expect("daemon thread")?;
                anyhow::bail!("daemon exited early");
            }
            ensure!(start.elapsed() < Duration::from_secs(8), "daemon timed out");
            thread::sleep(Duration::from_millis(30));
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(home)));

        if let Ok(rows) = request("pty.roster", json!({}))
            && let Some(list) = rows.as_array()
        {
            let ids: Vec<_> = list.iter().filter_map(|r| r["id"].as_str()).collect();
            if !ids.is_empty() {
                let _ = request("pty.terminate", json!({"ids": ids, "confirmed": true}));
            }
        }
        let _ = request("service.shutdown", json!({}));
        daemon.join().expect("daemon thread")?;
        match outcome {
            Ok(res) => res,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    #[test]
    fn osc52_large_offload_and_primary_selection_localize_cleanly() -> Result<()> {
        isolated(
            "osc52_large_offload_and_primary_selection_localize_cleanly",
            |_| {
                let large = "z".repeat(65 * 1024);
                for (lang, file_status, primary_status, allowed_title, personal_title) in [
                    (
                        UiLang::Ru,
                        "буфер: файл",
                        "основной выбор",
                        "Запись в буфер без запроса (OSC 52) · разрешено · auth-retry",
                        "Личная копия · auth-retry",
                    ),
                    (
                        UiLang::En,
                        "clipboard: file",
                        "primary selection",
                        "Clipboard write without request (OSC 52) · allowed · auth-retry",
                        "Personal copy · auth-retry",
                    ),
                ] {
                    let tmp = tempfile::tempdir().unwrap();
                    let mut app =
                        WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
                    app.lang = lang;
                    let prefs = preferences::Preferences::open(&mut app).unwrap();

                    let mut host = Host {
                        quit: false,
                        saved: Default::default(),
                        client: "test-client".into(),
                        en: !matches!(lang, UiLang::Ru),
                        attached: Default::default(),
                        prefs,
                        limit_synced: true,
                        pocket_open: false,
                        pocket_synced: Vec::new(),
                        presets_synced: BTreeMap::new(),
                        last_human: BTreeMap::new(),
                    };
                    let id = Host::register(
                        &mut app,
                        &json!({"id":"a-osc","cwd":"main","name":"auth-retry"}),
                    )
                    .unwrap();
                    let offload = request("karman.push", json!({"text":large}))?;
                    let personal = Provenance {
                        agent_id: None,
                        terminal_title: Some(
                            super::super::super::clipboard::personal_copy_label(lang).into(),
                        ),
                        ..Default::default()
                    };
                    let copy = request(
                        "karman.push",
                        json!({"text":"private","provenance":personal}),
                    )?;
                    host.apply_osc52_reply(
                        &mut app,
                        &id,
                        "a-osc",
                        "auth-retry",
                        "claude",
                        "pty.osc52.poll",
                        None,
                        &json!({"pocket": true,"entry_id":offload["id"]}),
                        |_| Ok(()),
                    );
                    assert_eq!(app.roster.pult.stage.status, file_status);
                    host.enrich_agent_titles(&mut app.roster.pult.stage, "a-osc", allowed_title);
                    let entries = Host::karman_list()?;
                    assert_eq!(entries.len(), 2);
                    assert_eq!(entries[0].id, copy["id"]);
                    assert_eq!(entries[0].fragment.provenance, personal);
                    assert_eq!(entries[1].id, offload["id"]);
                    let top = &entries[1].fragment;
                    assert_eq!(top.text.len(), large.len());
                    assert_eq!(top.provenance.agent_id.as_deref(), Some("a-osc"));
                    assert_eq!(
                        top.provenance.terminal_title.as_deref(),
                        Some(allowed_title)
                    );

                    host.last_human.insert("a-osc".into(), Instant::now());
                    host.apply_osc52_reply(
                        &mut app,
                        &id,
                        "a-osc",
                        "auth-retry",
                        "claude",
                        "pty.osc52.poll",
                        None,
                        &json!({"text": "selected primary", "primary": true}),
                        |_| Ok(()),
                    );
                    assert_eq!(app.roster.pult.stage.status, primary_status);
                    let top = app
                        .roster
                        .pult
                        .stage
                        .pocket
                        .search(None, None, "")
                        .next()
                        .unwrap();
                    assert_eq!(top.text, "selected primary");
                    assert_eq!(
                        top.provenance.terminal_title.as_deref(),
                        Some(personal_title)
                    );
                    for e in Host::karman_list()? {
                        Host::karman_delete(&e.id)?;
                    }
                }
                Ok(())
            },
        )
    }
}
