#![deny(unsafe_code)]
use super::*;
mod history;
impl Bridge {
    pub(super) fn rpc_pty(&mut self, method: &str, p: &Value) -> Result<Value, Code> {
        if method == "pty.send_exit_chord" {
            let mut input = p.clone();
            input
                .as_object_mut()
                .ok_or("invalid_argument")?
                .insert("text".into(), json!("\u{1d}"));
            return self.rpc_pty("pty.send", &input);
        }
        let id = p["id"].as_str().ok_or("invalid_argument")?;
        if method == "vibe.pty.bind" {
            guard(&self.host, id, p)?;
        }
        if method == "pty.restart" {
            if p["confirmed"] != true {
                return Err("needs_confirmation");
            }
            if self.live.contains_key(id) {
                self.host.close(id, true).map_err(|_| "stop_failed")?;
                self.reap();
            }
            let mut spec = self.finished.get(id).cloned().ok_or("pty_missing")?;
            spec["client"] = p["client"].clone();
            let mut row = self.launch(&spec)?;
            if let (Some(d), Some(new)) = (spec["dispatch"].as_str(), row["id"].as_str()) {
                let entry = self.live.get_mut(new).ok_or("pty_missing")?;
                if self.work.as_ref().is_none_or(|api| {
                    api.engine
                        .rekey(d, id, new, &crate::orchestration::hash(&entry.token))
                        .is_err()
                }) {
                    let _ = self.host.close(new, true);
                    return Err("dispatch_inactive");
                }
                entry.row["dispatch"] = json!(d);
                row = entry.row.clone();
            }
            if row["id"].is_string() {
                self.finished.remove(id);
            }
            return Ok(row);
        }
        if method == "terminal.park" {
            // Never stop a session on the strength of a stale automatic idle decision.
            if let Some(since) = p.get("idleSince") {
                let queue = self.deliver_rpc("delivery.queue.list", p)?;
                let (snapshot, _) = self
                    .service
                    .as_ref()
                    .ok_or("status_busy")?
                    .snapshot()
                    .map_err(|_| "status_busy")?;
                let current = snapshot.rows.iter().any(|r| {
                    r.owner.id.0 == id
                        && r.owner.local
                        && !r.ended
                        && !r.restored_unconfirmed
                        && r.base_state == crate::BaseState::Done
                        && r.received_ms == *since
                        && r.resume_retired != Some(true)
                        && r.owner
                            .session_id
                            .as_ref()
                            .is_some_and(|s| p["verifiedLocator"] == s.0)
                });
                if !current
                    || queue["pendingTurn"] != false
                    || !queue["queue"].as_array().is_some_and(Vec::is_empty)
                {
                    return Err("not_resumable");
                }
            }
            return self.park(id, p);
        }
        if method == "pty.wake" {
            return self.wake(id);
        }
        if let Some(saved) = self.sleeping.get(id) {
            return saved.read(method, p);
        }
        let e = self.live.get_mut(id).ok_or("pty_missing")?;
        let (s, meta) = self.host.session_with_meta(id).ok_or("pty_missing")?;
        if method == "pty.search" {
            let mut search = vibe_mux::search::PaneSearch::default();
            let screen = s.screen();
            let term = screen.lock().map_err(|_| "vibe_daemon_offline")?;
            search
                .update(
                    term.grid(),
                    p["query"].as_str().ok_or("invalid_argument")?,
                    p["caseSensitive"] == true,
                    p["regex"] == true,
                )
                .map_err(|_| "invalid_argument")?;
            drop(term);
            return Ok(json!({"matches":search.matches,"overflow":search.overflow}));
        }
        if method == "pty.links" {
            use vibe_mux::links::{Target, scanner};
            let screen = s.screen();
            let term = screen.lock().map_err(|_| "vibe_daemon_offline")?;
            let links = scanner::scan(term.grid(), &Default::default());
            drop(term);
            let mut results = Vec::new();
            let mut budget = 512_000usize;
            for link in links.into_iter().filter(|l| l.active()) {
                let target = match link.target {
                    Target::File(f) => json!({"path":f.path,"line":f.line,"column":f.column}),
                    Target::Web(url) => json!({"url":url}),
                    Target::Mail(mail) => json!({"mail":mail}),
                };
                let row = json!({"start":link.start,"end":link.end,"target":target});
                let Some(left) = budget.checked_sub(row.to_string().len() + 1) else {
                    return Ok(json!({"links":results,"overflow":true}));
                };
                budget = left;
                results.push(row);
            }
            return Ok(json!({"links":results,"overflow":false}));
        }
        if method == "pty.ack" {
            if e.row["kind"] == "agent"
                && let Some(service) = &self.service
            {
                service
                    .update(|engine, now| {
                        crate::attention::mark_agent_opened(engine, &id.into(), now)
                    })
                    .map_err(|_| "status_busy")?;
            }
            e.announced = true;
            meta.unacknowledged = false;
            return Ok(json!({"acknowledged":true}));
        }
        if method == "pty.paste" {
            return e.pastes.upload(p).map_err(|_| "image_unavailable");
        }
        if method == "pty.image" {
            let (x, y): (u16, i32) =
                serde_json::from_value(json!([p["x"], p["y"]])).map_err(|_| "invalid_argument")?;
            s.screen()
                .lock()
                .map_err(|_| "vibe_daemon_offline")?
                .open_image(x, y)
                .map_err(|_| "image_unavailable")?;
            return Ok(json!({"opened":true}));
        }
        if method == "vibe.pty.label" {
            let name = p["name"]
                .as_str()
                .filter(|n| {
                    !n.trim().is_empty() && n.len() <= 256 && !n.chars().any(char::is_control)
                })
                .ok_or("invalid_name")?;
            e.row["name"] = json!(name);
            return Ok(e.row.clone());
        }
        if method == "vibe.pty.bind" || method == "pty.snapshot" {
            let interactive = method == "vibe.pty.bind" && p["frame"] == true;
            let process = if interactive && e.row["kind"] == "shell" {
                s.foreground().unwrap_or_else(|_| Some("?".into()))
            } else {
                None
            };
            let screen = s.screen();
            let mut t = screen.lock().map_err(|_| "vibe_daemon_offline")?;
            if interactive
                && p["client"].is_string()
                && let Some(light) = p["light"].as_bool()
            {
                t.set_light_theme(light);
            }
            if interactive && t.synchronized(Instant::now()) {
                return Ok(json!({"synchronized":true}));
            }
            let g = t.grid();
            let lines = e.line_count.saturating_add(t.line_count());
            if interactive {
                let client = p["client"].as_str().ok_or("invalid_argument")?;
                e.announced = true;
                meta.unacknowledged = false;
                let frame = t.frame();
                let used = serde_json::to_vec(&frame).map_or(usize::MAX, |v| v.len());
                let history = t.recent_history(1_000_000usize.saturating_sub(used));
                let mut out = json!({"bellSerial":e.row["bellSerial"],"lineCount":lines,"image":t.image(),"frame":frame,"history":history,"wrapped":g.rows.iter().map(|r|r.wrapped).collect::<Vec<_>>(),"cols":g.cols,"rows":g.rows.len(),"process":process,"cropped":e.size.banner(client,false).is_some()});
                if let Some(id) = e.signals.take_pocket_offloaded() {
                    out["entry_id"] = json!(id);
                    out["pocket"] = json!(true);
                    out["pocketRoute"] = json!("file");
                }
                return Ok(out);
            }
            let size = if method == "pty.snapshot" {
                dimensions(p)?
            } else {
                Size(g.cols as u16, g.rows.len() as u16)
            };
            return Ok(
                json!({"lineCount":lines,"target":e.row,"screen":crop(g,size),"cols":g.cols,"rows":g.rows.len()}),
            );
        }
        let client = p["client"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .ok_or("invalid_argument")?;
        if method == "pty.send" && !p["text"].is_string() {
            return Err("invalid_argument");
        }
        let mut next = e.size.clone();
        let resize = if method == "pty.detach" {
            next.detach(client)
        } else {
            let action = if method == "pty.send" {
                Action::Key
            } else {
                match p["action"].as_str() {
                    Some("place") => Action::Place,
                    Some("enter") => Action::Enter,
                    Some("take") => Action::Take,
                    _ => Action::Layout,
                }
            };
            next.update(client, Surface::Interactive, action, dimensions(p)?)
        };
        if let Some(Size(w, h)) = resize {
            s.resize(w, h).map_err(|_| "resize_failed")?
        }
        e.size = next;
        if method == "pty.send" || p["action"] == "place" {
            e.announced = true;
            meta.unacknowledged = false;
        }
        if e.row["kind"] == "agent"
            && p["action"] == "enter"
            && let Some(service) = &self.service
        {
            service
                .update(|engine, now| crate::attention::mark_agent_opened(engine, &id.into(), now))
                .map_err(|_| "status_busy")?;
        }
        if method == "pty.send" {
            let bytes = p["text"].as_str().ok_or("invalid_argument")?.as_bytes();
            let written = s.write(bytes).map_err(|_| "write_failed")?;
            let interrupt = written > 0
                && (bytes == [3]
                    || bytes == b"\x1b[19~"
                    || p["interrupt"] == true
                    || bytes == [27] && e.row["provider"] == "claude");
            if interrupt {
                if e.row["kind"] == "agent"
                    && let Some(service) = &self.service
                {
                    let _ =
                        service.update(|engine, now| engine.record_cancel_intent(&id.into(), now));
                }
                let id_owned = id.to_owned();
                self.arm_turn_stop(&id_owned);
            }
            return Ok(json!({"written":written}));
        }
        Ok(json!({"banner":e.size.banner(client,p["en"]==true)}))
    }
    pub(super) fn launch(&mut self, p: &Value) -> Result<Value, Code> {
        self.launch_prepared(p, Default::default())
    }
    pub(super) fn launch_prepared(
        &mut self,
        p: &Value,
        prepared: crate::trust::Prepared,
    ) -> Result<Value, Code> {
        let split = if let Some(parent) = p["split_from"].as_str() {
            let orientation = p["orientation"].as_str().unwrap_or("horizontal");
            if !matches!(orientation, "horizontal" | "vertical") {
                return Err("invalid_argument");
            }
            let row = &self.live.get(parent).ok_or("pty_missing")?.row;
            Some((
                parent,
                orientation,
                row["tab_id"].as_str().unwrap_or(parent).to_owned(),
            ))
        } else {
            None
        };
        let provider = p["provider"].as_str().ok_or("invalid_argument")?;
        let cwd = Path::new(p["cwd"].as_str().ok_or("invalid_argument")?);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err("invalid_directory");
        }
        let shell = !crate::Tier1Agent::ALL.iter().any(|a| a.slug() == provider);
        let executable = if shell && provider != "shell" {
            Some(shell_path(provider).ok_or("unknown_provider")?)
        } else {
            None
        };
        let id = nonce().map_err(|_| "entropy_unavailable")?;
        let id = if shell { id } else { format!("local:{id}") };
        let token = nonce().map_err(|_| "entropy_unavailable")?;
        let intent = if p["automated"] == true {
            Intent::Automation
        } else {
            Intent::Interactive
        };
        let title = p["name"].as_str().unwrap_or(provider);
        if title.len() > 256 || title.chars().any(char::is_control) {
            return Err("invalid_name");
        }
        let mut args = prepared.args;
        if shell && let Some(values) = p.get("args") {
            let extra: Vec<String> =
                serde_json::from_value(values.clone()).map_err(|_| "invalid_argument")?;
            if extra.iter().any(|arg| arg.contains('\0')) {
                return Err("invalid_argument");
            }
            args.extend(extra);
        }
        let mut env = if shell {
            history::validated(p, provider, cwd)?
        } else {
            BTreeMap::new()
        };
        if let Some(agent) = crate::Tier1Agent::from_app(provider)
            && !shell
        {
            for key in ["args", "prompt"] {
                if let Some(values) = p.get(key) {
                    args.extend(
                        serde_json::from_value::<Vec<String>>(values.clone())
                            .map_err(|_| "invalid_argument")?,
                    );
                }
            }
            use crate::catalog::settings;
            let prefs = settings::for_workspace(cwd);
            let mut configured =
                settings::environment(agent, &prefs).map_err(|_| "invalid_argument")?;
            if let Some(values) = p.get("env") {
                env = serde_json::from_value::<BTreeMap<String, String>>(values.clone())
                    .map_err(|_| "invalid_argument")?;
                if env.iter().any(|(k, v)| {
                    configured.get(k) != Some(v)
                        && !(provider == "codex" && k == "CODEX_APP_SERVER_SOCKET")
                        && !matches!(
                            k.as_str(),
                            "DISABLE_AUTOUPDATER"
                                | "OPENCODE_DISABLE_AUTOUPDATE"
                                | "AGY_CLI_DISABLE_AUTO_UPDATE"
                                | "PI_SKIP_VERSION_CHECK"
                        )
                }) {
                    return Err("invalid_argument");
                }
            }
            env.remove("CODEX_APP_SERVER_SOCKET");
            env.append(&mut configured);
            settings::isolate(agent, &prefs, &mut env);
            if provider == "claude"
                && let Some(state) = &self.w5
                && let Some(path) = state.claude_home()?
            {
                env.insert(
                    "CLAUDE_CONFIG_DIR".into(),
                    path.to_str().ok_or("invalid_home")?.into(),
                );
            }
            if settings::hooks(&prefs, agent) && p["consented"] == true {
                let ep = self
                    .service
                    .as_ref()
                    .and_then(|s| s.endpoint())
                    .ok_or("hooks_unavailable")?;
                let overlay = crate::hooks::installer::launch_hook_overlay(agent, ep, &token);
                if p["installed"] != true {
                    args.splice(0..0, overlay.args);
                }
                env.extend(overlay.env);
            }
        }
        let identity = if !shell && let Some(dir) = self.receipts.as_ref() {
            let mut file = tempfile::Builder::new()
                .prefix("session-")
                .tempfile_in(dir)
                .map_err(|_| "storage")?;
            let state = self
                .work
                .as_ref()
                .and_then(|w| w.trust.ledger.parent())
                .unwrap_or_else(|| {
                    if dir.ends_with("runtime") {
                        dir.parent().unwrap_or(dir)
                    } else {
                        dir
                    }
                });
            serde_json::to_writer(
                &mut file,
                &json!({"session":id,"token":token,"state_dir":state}),
            )
            .map_err(|_| "storage")?;
            env.insert(
                "VIBE_SESSION_TOOL_FILE".into(),
                file.path().to_str().ok_or("invalid_directory")?.into(),
            );
            Some(file)
        } else {
            None
        };
        env.extend(prepared.env);
        self.rpc.tokens.launched(&token)?;
        let service = self.host.service_identity.clone();
        let signals = signals::Signals::default();
        if let Err(err) = self.host.attach_or_spawn(&id, intent, !shell, || {
            if !shell && let Some(live) = &self.service {
                let owner = crate::PaneOwner {
                    id: id.as_str().into(),
                    workspace: crate::WorkspaceRef {
                        host: "local".into(),
                        worktree_id: cwd.display().to_string(),
                    },
                    provider: crate::Tier1Agent::from_app(provider),
                    pid: None,
                    session_id: None,
                    launch_token: token.clone(),
                    structured: p["structured"] == true,
                    local: true,
                };
                if !live.update(|e, now| e.register(owner, now))? {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                return super::launch_planned_agent(
                    provider,
                    cwd,
                    &token,
                    args,
                    PaneContext {
                        service: &service,
                        pane: &id,
                    },
                    env,
                    signals.exit.clone(),
                );
            }
            if shell && !env.is_empty() {
                return super::launch_planned_agent(
                    executable.as_deref().unwrap_or(provider),
                    cwd,
                    &token,
                    args,
                    PaneContext {
                        service: &service,
                        pane: &id,
                    },
                    env,
                    signals.exit.clone(),
                );
            }
            (self.launch_session)(
                executable.as_deref().unwrap_or(provider),
                cwd,
                &token,
                args,
                PaneContext {
                    service: &service,
                    pane: &id,
                },
            )
        }) {
            self.rpc.tokens.revoke(&token);
            if !shell && let Some(live) = &self.service {
                let _ = live.update(|e, now| e.exit(&id.as_str().into(), Default::default(), now));
            }
            return match err {
                LaunchError::Refused(Refusal::Deferred(msg)) => {
                    Ok(json!({"deferred":true,"message":msg}))
                }
                LaunchError::Refused(Refusal::Full(msg)) => {
                    Ok(json!({"refused":true,"message":msg}))
                }
                _ => Err("launch_failed"),
            };
        }
        set_meta(&mut self.host, &id, shell, p);
        let started_at = std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_secs();
        if let Some(w) = &mut self.work {
            w.bind(&token, &id, false);
        }
        let mut row = json!({"id":id,"tab_id":id,"startedAt":started_at,"provider":provider,"name":title,"cwd":cwd,"structured":p["structured"]==true,"external":p["client"].is_null(),"kind":if shell{"shell"}else{"agent"},"kindRu":if shell{"оболочка"}else{"агент"}});
        if let Some((parent, orientation, tab)) = split {
            row["split_from"] = json!(parent);
            row["orientation"] = json!(orientation);
            row["tab_id"] = json!(tab);
            row["pane_id"] = json!(id);
            row["quiet"] = json!(true);
        }
        if let Some(file) = identity {
            self.identities.insert(id.clone(), file);
        }
        if let Some(file) = prepared.snapshot {
            self.snapshots.insert(id.clone(), file);
        }
        self.live.insert(
            id,
            Entry {
                mail: Default::default(),
                signals,
                row: row.clone(),
                line_count: 0,
                token,
                size: Ownership::default(),
                automated: p["automated"] == true,
                pastes: Default::default(),
                announced: !p["client"].is_null(),
            },
        );
        Ok(row)
    }
}
pub(super) fn guard(host: &Daemon, id: &str, p: &Value) -> Result<(), Code> {
    if let (Some(parent), Some(pane)) = (p["parent_id"].as_str(), p["pane"].as_str()) {
        host.check_attach(id, parent, pane)?;
    }
    Ok(())
}
pub(super) fn set_meta(host: &mut Daemon, id: &str, shell: bool, p: &Value) {
    use crate::daemon::SessionOrigin;
    if let Some(meta) = host.meta_mut(id) {
        meta.kind = if shell { "shell" } else { "agent" }.into();
        meta.unacknowledged = p["client"].is_null();
        meta.origin = if meta.unacknowledged {
            SessionOrigin::Cli
        } else {
            SessionOrigin::Tui
        };
    }
}
pub(super) fn exited(n: usize, en: bool) -> String {
    let tail = if en {
        if n == 1 {
            "agent already exited"
        } else {
            "agents already exited"
        }
    } else {
        match (n % 10, n % 100) {
            (_, 11..=14) => "агентов уже завершились",
            (1, _) => "агент уже завершился",
            (2..=4, _) => "агента уже завершились",
            _ => "агентов уже завершились",
        }
    };
    format!("{n} {tail}")
}
mod path;
use path::shell_path;
pub(super) fn executable(name: &str, cwd: &Path) -> io::Result<std::path::PathBuf> {
    use crate::{Tier1Agent, catalog::preflight::Search, launch_seam::LocalProcessExecutor};
    if let Some(agent) = Tier1Agent::from_app(name)
        && agent.slug() == name
    {
        let search = Search::local();
        if search.disabled.contains(&agent) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let check = search.check(&LocalProcessExecutor, cwd, agent);
        if !check.launchable() {
            return Err(io::ErrorKind::NotFound.into());
        }
        return check
            .executable
            .ok_or_else(|| io::ErrorKind::NotFound.into());
    }
    let file = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(&file))
        .find(|p| p.is_file())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}
pub(super) fn plan_terminal(s: &mut crate::launch_seam::LaunchSpec) -> io::Result<()> {
    crate::launch_seam::terminal::TerminalPlan::host()?.apply(s);
    if s.program == "systemd-run" {
        s.program = executable(&s.program, &s.cwd)?
            .to_string_lossy()
            .into_owned();
    }
    Ok(())
}
