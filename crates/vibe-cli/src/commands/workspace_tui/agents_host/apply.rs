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
