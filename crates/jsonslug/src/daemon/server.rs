//! Loopback listener. Authentication, admission and shutdown all precede store access.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{
    Operation, Options, Request, auth, frame, locks, pool::Pool, protocol::Reply, runtime,
    state::State,
};
use crate::{Error, EvalRunner, Result};
use serde_json::json;
use std::{
    io::ErrorKind,
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
struct Shared {
    state: State,
    pool: Pool,
    stop: AtomicBool,
    runner: EvalRunner,
}
fn handle(mut s: TcpStream, h: &Shared) -> Result<()> {
    s.set_nodelay(true)?;
    auth::server(&mut s, &h.state)?;
    let end = Instant::now() + Duration::from_secs(20);
    let r: Request = frame::read(&mut s, frame::APP, end)?;
    if h.stop.load(Ordering::Acquire) {
        return Err(Error::Invalid("daemon stopping"));
    }
    let out = match r.op {
        Operation::Shutdown => {
            h.stop.store(true, Ordering::Release);
            Ok(json!({"stopping":true}))
        }
        Operation::Start | Operation::Leader => Ok(json!({"pid":std::process::id()})),
        Operation::Evict => h.pool.evict(&r.db).map(|_| json!({"evicted":true})),
        _ => h.pool.call(&r, &h.runner),
    };
    frame::write(&mut s, &Reply::from_result(out), frame::APP, end)
}
/// Run until authenticated shutdown or configured idle expiry; a losing contender returns immediately.
/// ```no_run
/// # fn example(o:jsonslug::daemon::Options)->Result<(),jsonslug::JsonslugError>{
/// jsonslug::daemon::serve(&o) }
/// ```
pub fn serve(o: &Options) -> Result<()> {
    let dir = &o.runtime_dir;
    runtime::prepare(dir)?;
    let Some(_leader) = locks::attempt(dir, "daemon.lock")? else {
        return Ok(());
    };
    State::load(dir)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| {
        if e.kind() == ErrorKind::PermissionDenied {
            Error::Unavailable
        } else {
            Error::Io(e)
        }
    })?;
    listener.set_nonblocking(true)?;
    let state = State::fresh(listener.local_addr()?.port())?;
    state.publish(dir)?;
    let h = Arc::new(Shared {
        state,
        pool: Pool::default(),
        stop: false.into(),
        runner: EvalRunner::Subprocess(o.current_exe.clone()),
    });
    let mut workers: Vec<std::thread::JoinHandle<()>> = vec![];
    let mut idle = Instant::now();
    let mut swept = idle;
    while !h.stop.load(Ordering::Acquire) {
        workers.retain(|w| !w.is_finished());
        if !workers.is_empty() {
            idle = Instant::now()
        }
        if workers.is_empty() && o.idle_exit.is_some_and(|d| idle.elapsed() >= d) {
            break;
        }
        if swept.elapsed() >= Duration::from_millis(25) {
            let _ = h.pool.sweep(false);
            swept = Instant::now()
        }
        match listener.accept() {
            Ok((s, _)) => {
                idle = Instant::now();
                if workers.len() < 64 {
                    let h = h.clone();
                    workers.push(
                        std::thread::Builder::new()
                            .name("jsonslug-rpc".into())
                            .spawn(move || {
                                let _ = handle(s, &h);
                            })?,
                    );
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5))
            }
            Err(e) => return Err(e.into()),
        }
    }
    drop(listener);
    for w in workers {
        let _ = w.join();
    }
    let result = h.pool.sweep(true);
    std::fs::remove_file(dir.join("daemon.json"))?;
    result
}
