#![deny(unsafe_code)]
use super::*;
impl Host {
    pub(in super::super) fn register(app: &mut WorkspaceApp, v: &Value) -> Option<Id> {
        let key = v["id"].as_str()?;
        let provider = Tier1Agent::ALL
            .into_iter()
            .find(|a| v["provider"] == a.slug());
        let cwd = v["cwd"].as_str()?.to_owned();
        let row = if v["kind"] == "agent" {
            app.roster
                .snapshot
                .rows
                .iter()
                .find(|r| r.owner.id.0 == key && r.owner.workspace.host.0 == "local")?
                .clone()
        } else {
            let mut engine = StatusEngine::default();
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
            row
        };
        let id = Id::agent(&row);
        let st = &mut app.roster.pult.stage;
        let s = st.sessions.entry(id.clone()).or_insert_with(|| Session {
            hosted: true,
            local: true,
            shell: v["kind"] != "agent",
            generation: row.owner.launch_token.clone(),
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
        s.hosted = true;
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
        app.roster.refresh();
        let live: BTreeSet<_> = rows.iter().filter_map(|v| Self::register(app, v)).collect();
        let st = &mut app.roster.pult.stage;
        for row in &mut app.roster.snapshot.rows {
            let id = Id::agent(row);
            if let Some(s) = st.sessions.get_mut(&id)
                && s.hosted
                && !live.contains(&id)
            {
                if !s.queue.is_empty() {
                    use vibe_agents::transfer::{Fragment, Provenance};
                    for text in s.queue.drain(..) {
                        let source = Provenance {
                            agent_id: Some(id.key().id.clone()),
                            terminal_title: Some(s.title.clone()),
                            ..Default::default()
                        };
                        let _ = st.pocket.capture(Fragment::output(&text, None, source));
                        app.omni
                            .search
                            .content
                            .clips
                            .insert(0, super::super::search_clip::clip(None, None, text));
                    }
                    app.omni.search.content.clips.truncate(100);
                    st.status = if self.en {
                        "Agent exited. Queue moved to Pocket"
                    } else {
                        "Агент завершился. Очередь перенесена в Карман"
                    }
                    .into();
                }
                s.ended = true;
                mark_ended(row);
            }
        }
        st.sync(&app.roster.snapshot.rows);
        self.saved.restore(st, &live);
        let mut keep = BTreeSet::new();
        if visible {
            let choice = st.consent_choice.take().filter(|(target, _, _)| {
                st.valid(target)
                    && !st.agent
                    && !st.layout.rail
                    && st.layout.current() == Some(&target.0)
            });
            for id in st.layout.view.slots.values().filter(|id| live.contains(id)) {
                let key = &id.key().id;
                keep.insert(key.clone());
                if let Ok(v) = request(
                    "vibe.pty.bind",
                    json!({"id":key,"frame":true,"client":self.client,"light":app.theme.is_light()}),
                ) && let Some(frame) = v["frame"].as_str()
                {
                    let s = st.sessions.get_mut(id).unwrap();
                    let selected = choice.as_ref().filter(|(target, _, _)| target.0 == *id);
                    let method = if selected.is_some() {
                        "pty.osc52.decide"
                    } else {
                        "pty.osc52.poll"
                    };
                    let provider = s.provider.map(|p| p.slug()).unwrap_or("shell");
                    let policy = if st.settings.policy == 0 && st.settings.grants.contains(provider)
                    {
                        1
                    } else {
                        st.settings.policy
                    };
                    if let Ok(reply) = request(
                        method,
                        json!({"policy":policy,"id":key,"cols":st.sizes.get(id).map(|r|r.width),"en":self.en,"serial":selected.map(|c|c.1),"choice":selected.map(|c|c.2),"focused":selected.is_some()}),
                    ) {
                        s.consent =
                            serde_json::from_value::<(String, String)>(reply["strip"].clone())
                                .ok()
                                .map(|(short, full)| {
                                    (reply["serial"].as_u64().unwrap_or_default(), short, full)
                                });
                        if reply["allowedProvider"] == true
                            && st.settings.grants.insert(provider.into())
                        {
                            st.requests.push_back(Request::SaveSettings);
                        }
                        if reply["denied"] == true {
                            st.settings.policy = 2;
                            st.requests.push_back(Request::SaveSettings);
                        }
                        if reply["blocked"] == true {
                            st.status =
                                vibe_agents::runtime::osc52::blocked_notice(!self.en).into();
                        }
                        if let Some(text) = reply["text"].as_str() {
                            use super::super::clipboard;
                            use vibe_agents::transfer::{Fragment, Provenance};
                            let source = Provenance {
                                agent_id: Some(key.clone()),
                                terminal_title: Some(s.title.clone()),
                                ..Default::default()
                            };
                            if st.pocket.capture(Fragment::output(text, None, source)) == Ok(true) {
                                let clips = &mut app.omni.search.content.clips;
                                clips.insert(
                                    0,
                                    super::super::search_clip::clip(None, None, text.into()),
                                );
                                clips.truncate(100);
                            }
                            st.status = if reply["primary"] == true
                                && clipboard::primary(text).is_ok()
                            {
                                "PRIMARY".into()
                            } else {
                                clipboard::write(text)
                                    .map(|route| route.label(app.lang))
                                    .unwrap_or_else(|_| {
                                        vibe_agents::runtime::osc52::failure_notice(!self.en).into()
                                    })
                            };
                        }
                    }
                    if s.last_delivery_state.is_some()
                        && s.last_delivery_state != s.attention
                        && (!s.queue.is_empty() || s.delivery_pending)
                    {
                        st.requests.push_back(Request::Delivery(
                            Target(id.clone(), s.generation.clone()),
                            "delivery.observe",
                            json!({"state":s.attention}),
                        ));
                    }
                    s.last_delivery_state = s.attention;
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
}
