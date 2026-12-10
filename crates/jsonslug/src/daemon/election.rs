//! Only a launcher holding spawn.lock may decide to spawn. Only a leader publishes state.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Operation, Options, Request, client, discovery, locks, runtime, spawn, state::State};
use crate::{Error, Result};
use std::{
    net::TcpStream,
    path::Path,
    time::{Duration, Instant},
};
fn probe(dir: &Path) -> Result<Option<TcpStream>> {
    match State::load(dir)? {
        Some(s) => client::connect(&s),
        None => Ok(None),
    }
}
pub(super) fn acquire(o: &Options, r: &Request) -> Result<TcpStream> {
    let dir = &o.runtime_dir;
    runtime::prepare(dir)?;
    if let Some(s) = probe(dir)? {
        return Ok(s);
    }
    if matches!(
        r.op,
        Operation::Leader | Operation::Shutdown | Operation::Evict
    ) {
        return Err(Error::Invalid("daemon is not running"));
    }
    let end = Instant::now() + Duration::from_secs(8);
    let pause = || {
        if Instant::now() >= end {
            Err(Error::Invalid("leader startup timed out"))
        } else {
            std::thread::sleep(Duration::from_millis(15));
            Ok(())
        }
    };
    let _launch = loop {
        if let Some(f) = locks::attempt(dir, "spawn.lock")? {
            break f;
        }
        pause()?;
        if let Some(s) = probe(dir)? {
            return Ok(s);
        }
    };
    if let Some(s) = probe(dir)? {
        return Ok(s);
    }
    let binary = discovery::find(o).ok_or(Error::Unavailable)?;
    let mut child = spawn::launch(&binary, o)?;
    loop {
        if let Some(s) = probe(dir)? {
            std::thread::Builder::new()
                .name("jsonslug-reap".into())
                .spawn(move || child.wait())?;
            return Ok(s);
        }
        if let Some(status) = child.try_wait()? {
            if status.code() == Some(77) {
                return Err(Error::Unavailable);
            }
            if !status.success() {
                return Err(Error::Invalid("daemon startup failed"));
            }
        }
        pause()?
    }
}
