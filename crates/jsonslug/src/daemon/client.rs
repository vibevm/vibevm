//! A call never retries after crossing the application dispatch boundary.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Mode, Options, Request, auth, direct, election, frame, protocol::Reply, state::State};
use crate::{Error, Result};
use std::{
    io::ErrorKind,
    net::{Ipv4Addr, TcpStream},
    time::{Duration, Instant},
};
pub(super) fn connect(state: &State) -> Result<Option<TcpStream>> {
    let addr = (Ipv4Addr::LOCALHOST, state.port).into();
    let mut socket = match TcpStream::connect_timeout(&addr, Duration::from_secs(1)) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => return Ok(None),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => return Err(Error::Unavailable),
        Err(e) => return Err(e.into()),
    };
    socket.set_nodelay(true)?;
    auth::client(&mut socket, state)?;
    Ok(Some(socket))
}
/// Execute one call, returning an ambiguous outcome instead of replaying a dispatched write.
/// ```no_run
/// use jsonslug::daemon::*;
/// # fn example(o:Options)->Result<(),jsonslug::JsonslugError>{
/// let status=execute(&o,&Request::new("/private/db".into(),Operation::Status))?; Ok(()) }
/// ```
pub fn execute(o: &Options, r: &Request) -> Result<serde_json::Value> {
    if o.mode == Mode::Direct {
        return direct::execute(o, r);
    }
    let mut sock = match election::acquire(o, r) {
        Ok(s) => s,
        Err(Error::Unavailable) if o.mode == Mode::Auto && !r.control() => {
            return direct::execute(o, r);
        }
        Err(e) => return Err(e),
    };
    dispatch(&mut sock, r)
}
/// Evict from a live leader without starting one or creating runtime state.
pub fn evict_if_running(o: &Options, db: &std::path::Path) -> Result<bool> {
    let Some(state) = super::state::read_existing(&o.runtime_dir)? else {
        return Ok(false);
    };
    let Some(mut sock) = connect(&state)? else {
        return Ok(false);
    };
    dispatch(
        &mut sock,
        &Request::new(db.to_path_buf(), super::Operation::Evict),
    )?;
    Ok(true)
}
fn dispatch(sock: &mut TcpStream, r: &Request) -> Result<serde_json::Value> {
    let b = frame::encode(r, frame::APP)?;
    let end = Instant::now() + Duration::from_secs(20);
    let reply: Reply = frame::send(sock, &b, end)
        .and_then(|_| frame::read(sock, frame::APP, end))
        .map_err(|e| {
            if r.mutation() {
                Error::OutcomeUnknown
            } else {
                e
            }
        })?;
    reply.result()
}
