//! Resident loopback listener. No Telegram write reaches dispatch before authorization.
use super::{
    GateDecision, WriteConfirmGate, frame,
    guard::{ApprovalLedger, WriteBinding},
    protocol::*,
    rpc,
};
use crate::spot::{
    accounts::AccountManager,
    transport::{TelegramError, TelegramTransport},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::BufReader,
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn denied() -> TelegramError {
    TelegramError::WriteConfirmationDenied("Telegram operation not approved".into())
}
struct Shared {
    state: DaemonStateFile,
    transport: Arc<dyn TelegramTransport>,
    accounts: AccountManager,
    gate: Arc<dyn WriteConfirmGate>,
    ledger: ApprovalLedger,
    session_count: Box<dyn Fn() -> usize + Send + Sync>,
    start: Instant,
    stop: AtomicBool,
    reads: AtomicU64,
    approved: AtomicU64,
    denied: AtomicU64,
}
pub struct DaemonServer {
    shared: Arc<Shared>,
    listener: TcpListener,
    _lock: File,
}
impl DaemonServer {
    pub fn bind(
        settings: &Path,
        transport: Arc<dyn TelegramTransport>,
        mode: ConfirmMode,
        gate: Arc<dyn WriteConfirmGate>,
    ) -> Result<Self, TelegramError> {
        let listener =
            TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|_| frame::error())?;
        listener.set_nonblocking(true).map_err(|_| frame::error())?;
        fs::create_dir_all(settings).map_err(|_| frame::error())?;
        let root = settings.canonicalize().map_err(|_| frame::error())?;
        let dir = root.join("tg/private");
        fs::create_dir_all(&dir).map_err(|_| frame::error())?;
        if dir.canonicalize().map_err(|_| frame::error())? != dir {
            return Err(frame::error());
        }
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("daemon.lock"))
            .map_err(|_| frame::error())?;
        lock.try_lock().map_err(|_| frame::error())?;
        let state = DaemonStateFile {
            schema: SCHEMA,
            pid: std::process::id(),
            port: listener.local_addr().map_err(|_| frame::error())?.port(),
            token: frame::random::<32>()?,
            settings_dir: root.clone(),
            started_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| frame::error())?
                .as_secs() as i64,
            confirm_mode: mode,
            version: env!("CARGO_PKG_VERSION").into(),
        };
        let accounts = AccountManager::for_transport(&root, transport.as_ref());
        let path = dir.join("daemon.json");
        let bytes = serde_json::to_vec(&state).map_err(|_| frame::error())?;
        #[cfg(windows)]
        vibe_safefs::windows_private_file::write_atomic(&path, &bytes)
            .map_err(|_| frame::error())?;
        #[cfg(not(windows))]
        crate::spot::accounts::write_private_atomic(&path, &bytes).map_err(|_| frame::error())?;
        Ok(Self {
            listener,
            _lock: lock,
            shared: Arc::new(Shared {
                state,
                transport,
                accounts,
                gate,
                ledger: Default::default(),
                session_count: Box::new(|| 0),
                start: Instant::now(),
                stop: false.into(),
                reads: 0.into(),
                approved: 0.into(),
                denied: 0.into(),
            }),
        })
    }
    pub fn with_session_count(mut self, count: impl Fn() -> usize + Send + Sync + 'static) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.session_count = Box::new(count)
        }
        self
    }
    pub fn serve(self) -> Result<(), TelegramError> {
        let mut tasks: Vec<thread::JoinHandle<()>> = Vec::new();
        while !self.shared.stop.load(Relaxed) {
            tasks.retain(|t| !t.is_finished());
            match self.listener.accept() {
                Ok((socket, _)) if tasks.len() < 8 => {
                    let shared = self.shared.clone();
                    tasks.push(
                        thread::Builder::new()
                            .spawn(move || {
                                let _ = shared.handle(socket);
                            })
                            .map_err(|_| frame::error())?,
                    );
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(_) => return Err(frame::error()),
            }
        }
        for t in tasks {
            let _ = t.join();
        }
        Ok(())
    }
}
impl Drop for DaemonServer {
    fn drop(&mut self) {
        let _ = fs::remove_file(
            self.shared
                .state
                .settings_dir
                .join("tg/private/daemon.json"),
        );
    }
}
impl Shared {
    fn handle(&self, mut socket: TcpStream) -> Result<(), TelegramError> {
        let timeout = Some(Duration::from_secs(5));
        socket
            .set_read_timeout(timeout)
            .map_err(|_| frame::error())?;
        socket
            .set_write_timeout(timeout)
            .map_err(|_| frame::error())?;
        let mut reader = BufReader::new(socket.try_clone().map_err(|_| frame::error())?);
        let nonce: String = frame::read(&mut reader, 128)?;
        if nonce.len() != 64 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(frame::error());
        }
        let challenge = frame::random::<32>()?;
        let transcript = format!("{nonce}:{challenge}");
        frame::write(
            &mut socket,
            &(
                &challenge,
                frame::proof(&self.state.token, &format!("server:{transcript}")),
            ),
        )?;
        // Authenticate the client on a small frame before accepting a package-sized request.
        let proof: Vec<u8> = frame::read(&mut reader, 512)?;
        frame::verify(&self.state.token, &format!("client:{transcript}"), &proof)?;
        let auth: AuthEnvelope = frame::read(&mut reader, MAX_FRAME_BYTES)?;
        let tag = frame::proof(&auth.token, "daemon authentication");
        frame::verify(&self.state.token, "daemon authentication", &tag)?;
        if auth.schema != SCHEMA || self.stop.load(Relaxed) {
            return Err(frame::error());
        }
        let stream = std::sync::Mutex::new(socket.try_clone().map_err(|_| frame::error())?);
        let _events = auth.report_progress.then(|| {
            crate::spot::progress::scope(Arc::new(move |message| {
                if let Ok(mut w) = stream.lock() {
                    let _ = frame::write(
                        &mut *w,
                        &DaemonResponse::Progress {
                            message,
                            verbose: message.verbose(),
                        },
                    );
                }
            }))
        });
        let response = self
            .route(auth)
            .unwrap_or_else(|e| DaemonResponse::Error(e.into()));
        frame::write(&mut socket, &response)
    }
    fn route(&self, auth: AuthEnvelope) -> Result<DaemonResponse, TelegramError> {
        use DaemonRequest as R;
        let r = auth.request;
        let value = match &r {
            R::Status => serde_json::to_value(DaemonStatus {
                pid: self.state.pid,
                port: self.state.port,
                uptime_secs: self.start.elapsed().as_secs(),
                active_sessions: (self.session_count)(),
                reads_served: self.reads.load(Relaxed),
                writes_approved: self.approved.load(Relaxed),
                writes_denied: self.denied.load(Relaxed),
                confirm_mode: self.state.confirm_mode,
                version: self.state.version.clone(),
            })
            .map_err(|_| frame::error())?,
            R::Shutdown => {
                self.stop.store(true, Relaxed);
                Value::Null
            }
            R::BindAccountSession(s, id) => {
                let (actual, _, _) = self.accounts.session_policy(s).map_err(|_| denied())?;
                if actual != *id {
                    return Err(denied());
                }
                self.transport.bind_account_session(s, &actual)?;
                Value::Null
            }
            _ if rpc::write_target(&r).is_some() => {
                let decision = self.authorize(&r, auth.scope_id.as_deref(), auth.approval);
                match decision {
                    Err(e) => {
                        self.denied.fetch_add(1, Relaxed);
                        return Err(e);
                    }
                    Ok(Some(response)) => return Ok(response),
                    Ok(None) => {
                        self.approved.fetch_add(1, Relaxed);
                        rpc::dispatch(self.transport.as_ref(), r)?
                    }
                }
            }
            _ => {
                let value = rpc::dispatch(self.transport.as_ref(), r)?;
                self.reads.fetch_add(1, Relaxed);
                value
            }
        };
        Ok(DaemonResponse::Ok(value))
    }
    fn authorize(
        &self,
        r: &DaemonRequest,
        scope: Option<&str>,
        approval: Option<ChallengeApproval>,
    ) -> Result<Option<DaemonResponse>, TelegramError> {
        let (session, peer, kind) = rpc::write_target(r).ok_or_else(denied)?;
        let (account, alias, pin) = self
            .accounts
            .session_policy(session)
            .map_err(|_| denied())?;
        let binding = WriteBinding {
            account: account.clone(),
            session_digest: Sha256::digest(session.0.as_bytes()).into(),
            request_digest: Sha256::digest(serde_json::to_vec(r).map_err(|_| frame::error())?)
                .into(),
            requires_pin: pin,
        };
        let batch = matches!(r, DaemonRequest::RequestWriteScope { .. });
        if let Some(scope) = scope
            && !kind.destructive()
            && !batch
        {
            self.ledger.use_scope(scope, &binding, peer, kind)?;
            return Ok(None);
        }
        let detail = match r {
            DaemonRequest::RequestWriteScope {
                max_writes,
                ttl_secs,
                ..
            } => format!("Up to {max_writes} non-destructive writes for {ttl_secs} seconds"),
            _ => format!("One {kind:?} operation"),
        };
        let peer_label = peer
            .map(|p| format!("peer {:x}", Sha256::digest(p.0.as_bytes()))[..21].to_owned())
            .unwrap_or_else(|| "account or new chat".into());
        let summary = WriteOpSummary {
            kind,
            account_id: Some(account),
            account_alias: Some(alias),
            peer_label,
            detail,
        };
        if let Some(a) = approval {
            self.ledger
                .consume(&a.challenge_id, &binding, a.pin.as_deref(), |id, p| {
                    self.accounts.verify_write_pin(id, p).unwrap_or(false)
                })?
        } else {
            match self.gate.confirm_write(&summary, pin) {
                GateDecision::Denied(_) => return Err(denied()),
                GateDecision::Approved if !pin => {
                    // GUI interaction can outlast a policy change or local logout.
                    let (current, _, now_requires_pin) = self
                        .accounts
                        .session_policy(session)
                        .map_err(|_| denied())?;
                    if current != binding.account || now_requires_pin {
                        return Err(denied());
                    }
                }
                _ => {
                    return Ok(Some(DaemonResponse::NeedsTtyConfirmation {
                        challenge_id: self.ledger.challenge(binding)?,
                        summary,
                        requires_pin: pin,
                    }));
                }
            }
        }
        if let DaemonRequest::RequestWriteScope {
            peer,
            allow_create,
            max_writes,
            ttl_secs,
            ..
        } = r
        {
            let id = self.ledger.grant_scope(
                &binding,
                peer.clone(),
                *allow_create,
                *max_writes,
                Duration::from_secs(*ttl_secs),
            )?;
            return Ok(Some(DaemonResponse::Ok(Value::String(id))));
        }
        Ok(None)
    }
}
