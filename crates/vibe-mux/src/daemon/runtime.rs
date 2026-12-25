#![deny(unsafe_code)]
//! Local host loop. Program selection remains with the caller, not the wire peer.
use super::{
    Session,
    admission::{Intent, Limit},
    endpoint::Endpoint,
    service::Daemon,
    transport::line,
};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
const BAD: io::ErrorKind = io::ErrorKind::InvalidInput;
pub type Factory = dyn Fn(&str, u16, u16) -> io::Result<Box<dyn Session>> + Sync + Send;
fn dispatch(d: &mut Daemon, m: &Value, spawn: &Factory) -> io::Result<Value> {
    let p = &m["payload"];
    let kind = m["type"].as_str().ok_or(BAD)?;
    match kind {
        "auto_resume_enabled" => return Ok(json!({"cleared":d.admission.resume()})),
        "limits" => {
            let l = d.admission.limit;
            return Ok(
                json!({"limit":l.count,"source":l.source,"editable":l.editable,"paused":d.admission.paused()}),
            );
        }
        _ => (),
    }
    let id = p["session"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        })
        .ok_or(BAD)?;
    let dimension = |key: &str| {
        p[key]
            .as_u64()
            .filter(|n| (2..=4096).contains(n))
            .map(|n| n as u16)
            .ok_or(BAD)
    };
    if kind == "open_or_attach" {
        if let (Some(parent), Some(pane)) = (p["parent_id"].as_str(), p["pane"].as_str()) {
            d.check_attach(id, parent, pane).map_err(io::Error::other)?;
        }
        let c = dimension("cols")?;
        let r = dimension("rows")?;
        let intent = match p["intent"].as_str() {
            None | Some("interactive") => Intent::Interactive,
            Some("manual-reopen") => Intent::UserResume,
            Some("vibe-restore-auto") => Intent::AutomaticRestore,
            Some("automation") => Intent::Automation,
            _ => return Err(BAD.into()),
        };
        if p["deadline_ms"] == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        return match d.attach_or_spawn(id, intent, true, || spawn(id, c, r)) {
            Ok(created) => Ok(json!({"created":created})),
            Err(e) => Err(io::Error::other(format!("{e:?}"))),
        };
    }
    if kind == "close" {
        d.close(id, p["confirmed"] == true)
            .map_err(io::Error::other)?;
        return Ok(Value::Null);
    }
    let session = d.session(id).ok_or(io::ErrorKind::NotFound)?;
    match kind {
        "write" => Ok(json!({"written":session.write(p["text"].as_str().ok_or(BAD)?.as_bytes())?})),
        "resize" => {
            session.resize(dimension("cols")?, dimension("rows")?)?;
            Ok(Value::Null)
        }
        "snapshot" => {
            let screen = session.screen();
            let t = screen.lock().map_err(|_| io::ErrorKind::Other)?;
            Ok(json!({"text":t.grid().clean_copy(),"alternate":t.alternate(),"title":t.title()}))
        }
        _ => Err(BAD.into()),
    }
}
/// The embedding executable invokes this entry point in a detached process.
pub fn serve(root: &Path, spawn: Arc<Factory>) -> io::Result<()> {
    let endpoint = Endpoint::bind(root)?;
    endpoint.nonblocking()?;
    let mut daemon = Daemon::new(Instant::now(), Limit::environment()?);
    daemon.service_identity = endpoint.service_identity.clone();
    let host = Arc::new(Mutex::new(daemon));
    let mut lost = 0;
    let mut check = Instant::now();
    loop {
        {
            let mut d = host.lock().map_err(|_| io::ErrorKind::Other)?;
            d.reap();
            if d.idle(Instant::now()) {
                return Ok(());
            }
        }
        if check.elapsed() >= Duration::from_secs(30) {
            check = Instant::now();
            lost = if endpoint.owned() { 0 } else { lost + 1 }
        }
        if lost >= 2 {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        let (id, role, _, mut reader) = match endpoint.accept(|_| false) {
            Ok(pair) => pair,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::InvalidData
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::PermissionDenied
                        | io::ErrorKind::BrokenPipe
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::Other
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        };
        if role != "control" {
            continue;
        }
        let Ok(mut d) = host.lock() else {
            return Err(io::ErrorKind::Other.into());
        };
        if !d.connect(id.clone()) {
            continue;
        }
        drop(d);
        let state = host.clone();
        let factory = spawn.clone();
        let key = id.clone();
        if thread::Builder::new()
            .spawn(move || {
                if reader.get_ref().set_read_timeout(None).is_ok() {
                    while let Ok(msg) = line(&mut reader, 65536) {
                        let Some(request) = msg["id"].as_str() else {
                            break;
                        };
                        let result = match state.lock() {
                            Ok(mut d) => dispatch(&mut d, &msg, &*factory),
                            Err(_) => break,
                        };
                        if request.starts_with("notify_") {
                            continue;
                        }
                        let response = match result {
                            Ok(payload) => json!({"id":request,"ok":true,"payload":payload}),
                            Err(e) => json!({"id":request,"ok":false,"error":e.to_string()}),
                        };
                        if writeln!(reader.get_mut(), "{response}").is_err() {
                            break;
                        }
                    }
                }
                if let Ok(mut d) = state.lock() {
                    d.disconnect(&key);
                }
            })
            .is_err()
        {
            host.lock()
                .map_err(|_| io::ErrorKind::Other)?
                .disconnect(&id);
        }
    }
}
