#![deny(unsafe_code)]
//! The engine calls Host synchronously inside its transaction. Keep PTY ownership on
//! the bridge thread; pass only requests and replies through a scoped channel.
use super::*;
use crate::orchestration::{self as orch, Error, Host, Launch};
use std::sync::mpsc::{Sender, channel};

enum Operation {
    Launch(String, String, Value, Sender<orch::Result<Launch>>),
    Stop(String, String, Sender<bool>),
    Observe(String, Sender<Option<Value>>),
}
struct Proxy(Sender<Operation>);
impl Host for Proxy {
    fn launch(&self, id: &str, brief: &str, p: &Value) -> orch::Result<Launch> {
        let (tx, rx) = channel();
        self.0
            .send(Operation::Launch(id.into(), brief.into(), p.clone(), tx))
            .map_err(|_| Error::Invalid("offline"))?;
        rx.recv().map_err(|_| Error::Invalid("offline"))?
    }
    fn stop(&self, id: &str, incarnation: &str) -> Vec<bool> {
        let (tx, rx) = channel();
        let _ = self
            .0
            .send(Operation::Stop(id.into(), incarnation.into(), tx));
        vec![rx.recv().unwrap_or(false)]
    }
    fn observe(&self, id: &str) -> Option<Value> {
        let (tx, rx) = channel();
        self.0.send(Operation::Observe(id.into(), tx)).ok()?;
        rx.recv().ok()?
    }
}
impl Bridge {
    fn spawn_worker(
        &mut self,
        dispatch: &str,
        brief: &str,
        p: &Value,
        calling_dir: Option<&str>,
    ) -> orch::Result<Launch> {
        let invalid = Error::Invalid("invalid_argument");
        let agent = p["agent"]
            .as_str()
            .and_then(crate::Tier1Agent::from_app)
            .ok_or(invalid)?;
        if p["host"].as_str().is_some_and(|s| s != "local")
            || p.get("model").is_some()
            || p.get("effort").is_some()
            || p.get("repo").is_some()
        {
            return Err(Error::Invalid("unsupported_placement"));
        }
        let prior = p["previous_dispatch"]
            .as_str()
            .and_then(|d| {
                self.live
                    .values()
                    .map(|e| &e.row)
                    .chain(self.finished.values())
                    .find(|row| row["dispatch"] == d)
            })
            .and_then(|row| row["cwd"].as_str())
            .map(String::from);
        let cwd = prior
            .as_deref()
            .or(calling_dir)
            .or_else(|| p["cwd"].as_str())
            .ok_or(Error::Invalid("invalid_directory"))?;
        if self.host.admission.paused().is_some() {
            return Err(Error::Invalid("automation_paused"));
        }
        let (cwd, parent) = if prior.is_some() {
            (Path::new(cwd).to_owned(), None)
        } else {
            placement(Path::new(cwd), p, dispatch, calling_dir.is_some())?
        };
        let prepared = crate::trust::worker(agent.slug(), &cwd);
        let prompt = if prior.is_some() {
            format!("Dispatch {dispatch}: Check your unread follow-up mail before continuing.")
        } else {
            format!("Dispatch {dispatch}: {brief}")
        };
        let row = self
            .launch_prepared(
                &json!({"provider":agent.slug(),"cwd":cwd,"prompt":[prompt],"automated":true}),
                prepared,
            )
            .map_err(Error::Invalid)?;
        let session = row["id"].as_str().ok_or(Error::Invalid("launch_failed"))?;
        let entry = self
            .live
            .get_mut(session)
            .ok_or(Error::Invalid("launch_failed"))?;
        entry.row["parent_worktree"] = json!(parent);
        entry.row["quiet"] = json!(true);
        entry.row["dispatch"] = json!(dispatch);
        Ok(Launch {
            session: session.into(),
            incarnation: orch::hash(&entry.token),
            flags: None,
        })
    }
    fn worker(&self, dispatch: &str) -> Option<String> {
        self.live
            .iter()
            .find(|(_, e)| e.row["dispatch"] == dispatch)
            .map(|(id, _)| id.clone())
    }
    pub(super) fn worker_request(&mut self, r: &Request) -> Result<Value, Code> {
        let mut work = self.work.take().ok_or("offline")?;
        let cwd = self
            .live
            .values()
            .find(|e| r.matches_launch(&e.token))
            .and_then(|e| e.row["cwd"].as_str())
            .map(String::from);
        let mut rpc = std::mem::take(&mut self.rpc);
        let (tx, rx) = channel();
        let previous = std::mem::replace(&mut work.engine.host, Box::new(Proxy(tx)));
        let mut launched = vec![];
        let (mut work, result) = std::thread::scope(|scope| {
            let auth = &rpc;
            let job = scope.spawn(move || {
                let result = work.dispatch(auth, r, &AtomicBool::new(false), |_, _| {});
                work.engine.host = previous;
                (work, result)
            });
            for op in rx {
                match op {
                    Operation::Launch(id, brief, p, reply) => {
                        let result = self.spawn_worker(&id, &brief, &p, cwd.as_deref());
                        if let Ok(l) = &result {
                            launched.push(l.session.clone())
                        }
                        let _ = reply.send(result);
                    }
                    Operation::Stop(id, inc, reply) => {
                        let stopped = self.worker(&id).is_some_and(|session| {
                            orch::hash(&self.live[&session].token) == inc
                                && self.host.close(&session, true).is_ok()
                                && self.host.session(&session).is_none()
                        });
                        let _ = reply.send(stopped);
                    }
                    Operation::Observe(id, reply) => {
                        let observation=self.worker(&id).and_then(|session|self.rpc_pty("vibe.pty.bind",&json!({"id":session})).ok()).map(|v|json!({"agent_alive":true,"terminal":v["screen"],"observed_ms":orch::now()}));
                        let _ = reply.send(observation);
                    }
                }
            }
            job.join().expect("work dispatcher panicked")
        });
        for id in launched {
            let token = &self.live[&id].token;
            if result.is_err() || rpc.tokens.launched(token).is_err() {
                let _ = self.host.close(&id, true);
            } else {
                work.bind(token, &id, false)
            }
        }
        self.rpc = rpc;
        self.work = Some(work);
        self.reap_with_tick(false);
        result
    }
}

fn placement(
    root: &Path,
    p: &Value,
    dispatch: &str,
    managed: bool,
) -> orch::Result<(std::path::PathBuf, Option<std::path::PathBuf>)> {
    let bad = Error::Invalid("unsupported_placement");
    let root = root.canonicalize()?;
    match p["worktree"].as_str().unwrap_or("current") {
        "current" => Ok((root, None)),
        kind @ ("new-child" | "new-top-level") => {
            let name = format!("vibe-{dispatch}");
            let path = root.parent().ok_or(bad)?.join(&name);
            use crate::launch_seam::*;
            let spec = LaunchSpec {
                program: "git".into(),
                args: vec![
                    "worktree".into(),
                    "add".into(),
                    "-b".into(),
                    name,
                    path.to_str()
                        .ok_or(Error::Invalid("invalid_directory"))?
                        .into(),
                    "HEAD".into(),
                ],
                cwd: root.clone(),
                env: Default::default(),
                policy: EnvPolicy::AllowList(
                    [
                        "PATH",
                        "HOME",
                        "SystemRoot",
                        "USERPROFILE",
                        "TMPDIR",
                        "TEMP",
                    ]
                    .map(String::from)
                    .into(),
                ),
                launch_token: format!("placement-{dispatch}"),
                host_target: crate::HostId("local".into()),
                prompt: PromptChannel::None,
                stdio: StdioMode::Null,
            };
            let mut child = LocalProcessExecutor
                .spawn(spec)
                .map_err(|_| Error::Invalid("worktree_creation_failed"))?;
            if child.wait()?.code != Some(0) {
                return Err(Error::Invalid("worktree_creation_failed"));
            }
            Ok((path, (kind == "new-child").then_some(root)))
        }
        selector => {
            let path = Path::new(selector.strip_prefix("path:").ok_or(bad)?);
            if !path.is_absolute() || !path.is_dir() {
                return Err(Error::Invalid("invalid_directory"));
            }
            let path = path.canonicalize()?;
            if managed && !path.starts_with(root) {
                return Err(Error::Invalid("forbidden"));
            }
            Ok((path, None))
        }
    }
}

/// The serving process verifies its own incarnation again at shutdown.
pub(super) fn identity() -> Option<Value> {
    static ID: std::sync::OnceLock<Option<Value>> = std::sync::OnceLock::new();
    ID.get_or_init(|| proc_identity().or_else(portable_identity))
        .clone()
}
// The serving process compares this opaque incarnation token at shutdown.
fn portable_identity() -> Option<Value> {
    let boot = nonce().ok()?;
    let ticks = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos() as u64;
    Some(json!({"pid":std::process::id(), "boot_id":boot, "start_ticks":ticks}))
}
fn proc_identity() -> Option<Value> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let ticks = stat
        .rsplit_once(") ")?
        .1
        .split_whitespace()
        .nth(19)?
        .parse::<u64>()
        .ok()?;
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    if boot.trim().is_empty() {
        return None;
    }
    Some(json!({"pid":std::process::id(),"boot_id":boot.trim(),"start_ticks":ticks}))
}
#[test]
fn restart_identity_tracks_the_serving_process() {
    assert_ne!(
        portable_identity().unwrap()["boot_id"],
        portable_identity().unwrap()["boot_id"]
    );
    let id = identity().unwrap();
    assert_eq!(id["pid"], std::process::id());
    assert!(id["start_ticks"].is_u64());
    assert_eq!(Some(id), identity());
}
#[test]
fn placement_creates_both_workspace_kinds() {
    use crate::launch_seam::*;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    for args in [
        vec!["init"],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "base",
        ],
    ] {
        let mut child = LocalProcessExecutor
            .spawn(LaunchSpec {
                program: "git".into(),
                args: args.into_iter().map(String::from).collect(),
                cwd: root.clone(),
                env: Default::default(),
                policy: EnvPolicy::AllowList(vec!["PATH".into()]),
                prompt: PromptChannel::None,
                host_target: crate::HostId("local".into()),
                stdio: StdioMode::Null,
                launch_token: "test".into(),
            })
            .unwrap();
        assert_eq!(child.wait().unwrap().code, Some(0));
    }
    for kind in ["new-child", "new-top-level"] {
        let (path, parent) = placement(&root, &json!({"worktree":kind}), kind, false).unwrap();
        assert!(path.join(".git").is_file());
        assert_eq!(parent.is_some(), kind == "new-child");
    }
}
