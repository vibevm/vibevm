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
        self.en = !matches!(app.lang, UiLang::Ru);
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
        let daemon_added = self.sync_karman(&mut app.roster.pult.stage);
        self.sync_presets(&mut app.roster.pult.stage, false);
        self.reconcile_exited(app, &live, &daemon_added);
        let (choice, slot_ids) = {
            let st = &mut app.roster.pult.stage;
            st.sync(&app.roster.snapshot.rows);
            self.saved.restore(st, &live);
            if visible {
                let choice = st.consent_choice.take().filter(|(target, _, _)| {
                    st.valid(target)
                        && !st.agent
                        && !st.layout.rail
                        && st.layout.current() == Some(&target.0)
                });
                let slot_ids: Vec<_> = st
                    .layout
                    .view
                    .slots
                    .values()
                    .filter(|id| live.contains(*id))
                    .cloned()
                    .collect();
                (choice, slot_ids)
            } else {
                (None, Vec::new())
            }
        };
        let mut keep = BTreeSet::new();
        if visible {
            for id in &slot_ids {
                let key = id.key().id.clone();
                keep.insert(key.clone());
                if let Ok(v) = request(
                    "vibe.pty.bind",
                    json!({"id":key,"frame":true,"client":self.client,"light":app.theme.is_light()}),
                ) && let Some(frame) = v["frame"].as_str()
                {
                    let (provider, s_title, policy, cols) = {
                        let st = &app.roster.pult.stage;
                        let s = st.sessions.get(id).unwrap();
                        let provider = s.provider.map(|p| p.slug()).unwrap_or("shell");
                        let policy =
                            if st.settings.policy == 0 && st.settings.grants.contains(provider) {
                                1
                            } else {
                                st.settings.policy
                            };
                        (
                            provider,
                            s.title.clone(),
                            policy,
                            st.sizes.get(id).map(|r| r.width),
                        )
                    };
                    let selected = choice.as_ref().filter(|(target, _, _)| target.0 == *id);
                    let method = if selected.is_some() {
                        "pty.osc52.decide"
                    } else {
                        "pty.osc52.poll"
                    };
                    let bind_offload = v["pocket"] == true || v["pocketRoute"] == "file";
                    if let Ok(reply) = request(
                        method,
                        json!({"policy":policy,"id":key,"cols":cols,"en":self.en,"serial":selected.map(|c|c.1),"choice":selected.map(|c|c.2),"focused":selected.is_some()}),
                    ) {
                        self.apply_osc52_reply(
                            app,
                            id,
                            &key,
                            &s_title,
                            provider,
                            method,
                            bind_offload,
                            &reply,
                            super::super::clipboard::primary,
                        );
                    }
                    let st = &mut app.roster.pult.stage;
                    let s = st.sessions.get_mut(id).unwrap();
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
        let st = &app.roster.pult.stage;
        for id in self.attached.difference(&keep) {
            let _ = request("pty.detach", json!({"client":self.client,"id":id}));
        }
        self.attached = keep;
        visible || st.paused.is_some()
    }

    pub(super) fn reconcile_exited(
        &mut self,
        app: &mut WorkspaceApp,
        live: &BTreeSet<Id>,
        daemon_added: &[Fragment],
    ) {
        let lang = app.lang;
        let st = &mut app.roster.pult.stage;
        for row in &mut app.roster.snapshot.rows {
            let id = Id::agent(row);
            let agent_key = id.key().id.clone();
            let Some((queued, title)) = st
                .sessions
                .get_mut(&id)
                .filter(|s| s.hosted && !live.contains(&id))
                .map(|s| {
                    s.ended = true;
                    (s.queue.drain(..).collect::<Vec<_>>(), s.title.clone())
                })
            else {
                continue;
            };
            mark_ended(row);
            let mut rescued: Vec<_> = daemon_added
                .iter()
                .filter(|f| f.provenance.agent_id.as_deref() == Some(agent_key.as_str()))
                .map(|f| f.text.clone())
                .collect();
            if !rescued.is_empty() && !title.is_empty() && title != "—" {
                self.enrich_agent_titles(st, &agent_key, &title);
            }
            for text in queued {
                let already = rescued.contains(&text)
                    || st
                        .pocket
                        .search(None, Some(&agent_key), "")
                        .any(|f| f.text == text);
                if !already {
                    let source = Provenance {
                        agent_id: Some(agent_key.clone()),
                        terminal_title: Some(title.clone()),
                        ..Default::default()
                    };
                    let _ = self.push_to_pocket(st, Fragment::output(&text, None, source));
                }
                if !rescued.contains(&text) {
                    rescued.push(text);
                }
            }
            if !rescued.is_empty() {
                for text in rescued {
                    app.omni
                        .search
                        .content
                        .clips
                        .insert(0, super::super::search_clip::clip(None, None, text));
                }
                app.omni.search.content.clips.truncate(100);
                st.status = lang
                    .tr(
                        "Agent exited. Queue moved to Pocket",
                        "Агент завершился. Очередь перенесена в Карман",
                    )
                    .into();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_osc52_reply(
        &mut self,
        app: &mut WorkspaceApp,
        id: &Id,
        key: &str,
        s_title: &str,
        provider: &str,
        method: &str,
        bind_offload: bool,
        reply: &Value,
        write_primary: impl FnOnce(&str) -> Result<(), ()>,
    ) {
        use super::super::clipboard;
        let lang = app.lang;
        let st = &mut app.roster.pult.stage;
        if let Some(s) = st.sessions.get_mut(id) {
            s.consent = serde_json::from_value::<(String, String)>(reply["strip"].clone())
                .ok()
                .map(|(short, full)| (reply["serial"].as_u64().unwrap_or_default(), short, full));
        }
        if reply["allowedProvider"] == true && st.settings.grants.insert(provider.into()) {
            st.requests.push_back(Request::SaveSettings);
        }
        if reply["denied"] == true {
            st.settings.policy = 2;
            st.requests.push_back(Request::SaveSettings);
        }
        if reply["blocked"] == true {
            st.status = vibe_agents::runtime::osc52::blocked_notice(!self.en).into();
        }
        let personal = method != "pty.osc52.decide"
            && self
                .last_human
                .get(key)
                .is_some_and(|t| t.elapsed() <= std::time::Duration::from_secs(1));
        let label_title = clipboard::osc52_provenance_title(lang, personal, s_title);
        if reply["pocket"] == true || reply["pocketRoute"] == "file" || bind_offload {
            let added = self.sync_karman(st);
            self.enrich_latest_offload(st, key, &label_title);
            if let Some(top) = added.first().map(|f| f.text.clone()).or_else(|| {
                st.pocket
                    .search(None, None, "")
                    .next()
                    .map(|f| f.text.clone())
            }) {
                let clips = &mut app.omni.search.content.clips;
                clips.insert(0, super::super::search_clip::clip(None, None, top));
                clips.truncate(100);
            }
            st.status = lang.tr("clipboard: file", "буфер: файл").into();
        } else if let Some(text) = reply["text"].as_str() {
            let source = Provenance {
                agent_id: Some(key.to_owned()),
                terminal_title: Some(label_title),
                ..Default::default()
            };
            let text_owned = text.to_owned();
            if self.push_to_pocket(st, Fragment::output(&text_owned, None, source)) {
                let clips = &mut app.omni.search.content.clips;
                clips.insert(0, super::super::search_clip::clip(None, None, text_owned));
                clips.truncate(100);
            }
            st.status = if reply["primary"] == true && write_primary(text).is_ok() {
                clipboard::primary_label(lang).into()
            } else {
                clipboard::write_with_lang(text, lang)
                    .map(|route| route.label(lang))
                    .unwrap_or_else(|_| {
                        vibe_agents::runtime::osc52::failure_notice(!self.en).into()
                    })
            };
        }
    }

    fn enrich_latest_offload(
        &mut self,
        st: &mut super::super::agents_stage::Stage,
        key: &str,
        label_title: &str,
    ) {
        let Some(top) = st.pocket.search(None, None, "").next().cloned() else {
            return;
        };
        if top.provenance.agent_id.as_deref().is_some_and(|a| a != key)
            || (top.provenance.agent_id.as_deref() == Some(key)
                && top.provenance.terminal_title.as_deref() == Some(label_title))
        {
            return;
        }
        let mut updated = top;
        updated.provenance.agent_id = Some(key.to_owned());
        updated.provenance.terminal_title = Some(label_title.to_owned());
        if Self::karman_delete(0).is_ok() && Self::karman_push(&updated).is_ok() {
            let _ = self.sync_karman(st);
            return;
        }
        let _ = st.pocket.remove(0);
        let _ = st.pocket.capture(updated);
        self.pocket_synced = st
            .pocket
            .search(None, None, "")
            .map(|f| (f.text.clone(), f.provenance.clone()))
            .collect();
    }

    fn enrich_agent_titles(
        &mut self,
        st: &mut super::super::agents_stage::Stage,
        agent_key: &str,
        title: &str,
    ) {
        let items: Vec<_> = st.pocket.search(None, None, "").cloned().collect();
        if !items.iter().any(|f| {
            f.provenance.agent_id.as_deref() == Some(agent_key)
                && f.provenance
                    .terminal_title
                    .as_deref()
                    .is_none_or(str::is_empty)
        }) {
            return;
        }
        let mut changed = false;
        let updated: Vec<_> = items
            .into_iter()
            .map(|mut f| {
                if f.provenance.agent_id.as_deref() == Some(agent_key)
                    && f.provenance
                        .terminal_title
                        .as_deref()
                        .is_none_or(str::is_empty)
                {
                    f.provenance.terminal_title = Some(title.to_owned());
                    changed = true;
                }
                f
            })
            .collect();
        if !changed {
            return;
        }
        if Self::karman_list().is_ok() {
            while Self::karman_delete(0).unwrap_or(false) {}
            for f in updated.iter().rev() {
                let _ = Self::karman_push(f);
            }
            let _ = self.sync_karman(st);
            return;
        }
        while st.pocket.remove(0).is_some() {}
        for f in updated.iter().rev() {
            let _ = st.pocket.capture(f.clone());
        }
        self.pocket_synced = st
            .pocket
            .search(None, None, "")
            .map(|f| (f.text.clone(), f.provenance.clone()))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_agents::transfer::KarmanStore;

    fn test_host(app: &mut WorkspaceApp, dir: &std::path::Path) -> Host {
        app.roster.pult.stage.pocket =
            KarmanStore::open_persisted(dir.join("karman.json")).unwrap();
        let prefs = preferences::Preferences::open(app).unwrap();
        app.roster.pult.stage.pocket =
            KarmanStore::open_persisted(dir.join("karman.json")).unwrap();
        Host {
            quit: false,
            saved: Default::default(),
            client: "test-client".into(),
            en: !matches!(app.lang, UiLang::Ru),
            attached: Default::default(),
            prefs,
            limit_synced: true,
            pocket_open: false,
            pocket_synced: Vec::new(),
            presets_synced: BTreeMap::new(),
            last_human: BTreeMap::new(),
        }
    }

    #[test]
    fn exit_rescue_populates_karman_and_sets_localized_notice() {
        for (lang, expected_notice) in [
            (UiLang::Ru, "Агент завершился. Очередь перенесена в Карман"),
            (UiLang::En, "Agent exited. Queue moved to Pocket"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
            app.lang = lang;
            let mut host = test_host(&mut app, tmp.path());
            let id = Host::register(
                &mut app,
                &json!({"id":"a-exit","cwd":"main","name":"auth-retry"}),
            )
            .unwrap();
            app.roster
                .pult
                .stage
                .sessions
                .get_mut(&id)
                .unwrap()
                .queue
                .push("queued follow-up".into());
            let mut daemon_pocket =
                KarmanStore::open_persisted(tmp.path().join("karman.json")).unwrap();
            daemon_pocket
                .capture(Fragment::output(
                    "rescued by daemon",
                    None,
                    Provenance {
                        agent_id: Some("a-exit".into()),
                        ..Default::default()
                    },
                ))
                .unwrap();
            let daemon_added = host.sync_karman(&mut app.roster.pult.stage);
            host.reconcile_exited(&mut app, &BTreeSet::new(), &daemon_added);
            assert_eq!(app.roster.pult.stage.status, expected_notice);
            let items: Vec<_> = app
                .roster
                .pult
                .stage
                .pocket
                .search(None, Some("a-exit"), "")
                .collect();
            assert_eq!(items.len(), 2);
            assert!(items.iter().any(|f| f.text == "queued follow-up"
                && f.provenance.terminal_title.as_deref() == Some("auth-retry")));
            assert!(items.iter().any(|f| f.text == "rescued by daemon"
                && f.provenance.terminal_title.as_deref() == Some("auth-retry")));
        }
    }
}
